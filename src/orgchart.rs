//! Organigrama (T4 of `odd/tasks/personas.md`, issue #96; S3, S5 and
//! S10): the reporting lines of the company, derived from
//! `employees.manager_id`, drawn as cards on a canvas.
//!
//! Whoever holds `organigrama.ver` sees every active person of their own
//! company (S5: «Toda la empresa, en directorio y organigrama»), also an
//! account without a legajo (S18). The server function fetches the
//! company's active people once and assembles the forest in memory
//! (cycle-safe); each node carries only what its card shows ([`OrgNode`]).
//! The canvas is laid out by a pure function ([`layout`]), so the server
//! renders the same page the browser shows; the branches open at first are
//! the top of the company and the chain down to the reader, and the área
//! filter (`?area=<id>`) keeps the área's people and their chain of
//! managers from other áreas as «Otra área» cards (S10).

use chrono::NaiveDate;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub mod canvas;
pub mod layout;
pub mod tree;
pub mod view;

pub use canvas::OrgChartPage;

/// One node of the org chart: what its card shows, plus its direct
/// reports.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrgNode {
    pub id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub position: String,
    pub department: Option<String>,
    pub department_id: Option<Uuid>,
    /// Directory data (R1-001 of the T4 review): only for a reader who
    /// holds `usuarios.ver_directorio`; otherwise not in the answer at all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    /// For the seniority chip ([`layout::seniority_chip`]).
    pub hire_date: NaiveDate,
    /// How many active people report to them directly (oneself never).
    pub reports: u32,
    pub children: Vec<OrgNode>,
}

impl OrgNode {
    /// "Nombre Apellido".
    pub fn full_name(&self) -> String {
        format!("{} {}", self.first_name, self.last_name)
    }
}

/// The chart for the signed-in user.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChartData {
    /// The reporting forest of the company's active people.
    pub tree: Vec<OrgNode>,
    /// The áreas of the company (the filter).
    pub departments: Vec<crate::employees::Department>,
    /// The company's day (the seniority chips).
    pub today: NaiveDate,
    /// The reader's legajo, if they have one (their card says «Vos»).
    pub me: Option<Uuid>,
}

/// The chart for the signed-in user: the company's forest, its áreas, the
/// company's day and the reader's legajo.
#[server]
pub async fn org_chart() -> Result<ChartData, ServerFnError> {
    use crate::auth::access::ssr::request_instant;
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (user, grants) = require(Permission::OrgChart).await?;
    let pool = pool().await?;
    let now = request_instant().await;
    crate::leaves::failures::masked(
        "org_chart",
        user.tenant_id,
        crate::orgchart::ssr::org_chart_at(&pool, &user, &grants, now).await,
    )
}

/// The id a URL parameter carries, if it is one (an empty or unparsable
/// value is none).
fn parse_id(value: &str) -> Option<Uuid> {
    Uuid::parse_str(value.trim()).ok()
}

/// The área filter's value (`?area=`) as a department id; an empty or
/// unparsable value means "no filter".
fn parse_filter(value: &str) -> Option<Uuid> {
    parse_id(value)
}

/// The person the URL asks for (`?persona=`), if the value is an id.
fn parse_person_id(value: &str) -> Option<Uuid> {
    parse_id(value)
}

/// Whether `node` is shown under the active department filter: a member of
/// the filtered area, or an ancestor of one (so every match keeps its
/// reporting context). `None` means no filter: everything is visible.
fn node_visible(node: &OrgNode, filter: Option<Uuid>) -> bool {
    match filter {
        None => true,
        Some(department) => {
            node.department_id == Some(department)
                || node
                    .children
                    .iter()
                    .any(|child| node_visible(child, filter))
        }
    }
}

// ---------------------------------------------------------------------------
// Server-only implementation
// ---------------------------------------------------------------------------

#[cfg(feature = "ssr")]
pub mod ssr {
    use super::{ChartData, OrgNode};
    use crate::auth::AuthUser;
    use crate::employees::Employee;
    use crate::permissions::ssr::Grants;
    use crate::permissions::Permission;
    use chrono::{DateTime, Utc};
    use leptos::prelude::*;
    use sqlx::PgPool;
    use std::collections::{HashMap, HashSet};
    use uuid::Uuid;

    /// Whether the nodes carry each person's e-mail (R1-001 and R2-007 of
    /// the reviews of T4 and T5): a colleague's e-mail is directory data,
    /// so only a reader who holds `usuarios.ver_directorio` gets it.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum EmailAccess {
        Shown,
        Hidden,
    }

    impl EmailAccess {
        /// What the holder of `grants` gets.
        pub fn of(grants: &Grants) -> Self {
            if grants.holds(Permission::Directory) {
                EmailAccess::Shown
            } else {
                EmailAccess::Hidden
            }
        }
    }

    // Same join shape as employees::ssr::EMPLOYEE_SELECT, duplicated on
    // purpose so this unit stays disjoint from src/employees.rs.
    const EMPLOYEE_SELECT: &str = "\
        SELECT e.id, e.first_name, e.last_name, e.email, e.position, \
               e.department_id, d.name AS department, \
               e.manager_id, (m.first_name || ' ' || m.last_name) AS manager_name, \
               e.location, e.phone, e.hire_date, e.birth_date, e.status \
        FROM employees e \
        LEFT JOIN departments d ON d.id = e.department_id AND d.tenant_id = e.tenant_id \
        LEFT JOIN employees m ON m.id = e.manager_id AND m.tenant_id = e.tenant_id";

    /// The chart of `user`'s company at instant `now`: every active person
    /// of the company (the reach of `organigrama.ver` is the company for
    /// every holder, S5), its áreas, the company's day and the reader's
    /// legajo. Nothing outside `user.tenant_id` is ever read.
    pub async fn org_chart_at(
        pool: &PgPool,
        user: &AuthUser,
        grants: &Grants,
        now: DateTime<Utc>,
    ) -> Result<ChartData, ServerFnError> {
        let rows = fetch_employees(pool, user.tenant_id).await?;
        let all: Vec<&Employee> = rows.iter().collect();
        // A colleague's e-mail is directory data.
        let emails = EmailAccess::of(grants);
        let tree = build_forest(&all, emails);
        let departments =
            crate::employees::ssr::list_departments_in_tenant(pool, user.tenant_id).await?;
        let today = crate::leaves::clock::today_at(pool, user.tenant_id, now).await?;
        Ok(ChartData {
            tree,
            departments,
            today,
            me: user.employee_id,
        })
    }

    /// The tenant's active employees at once, ordered by name; the tree
    /// keeps this order. Deactivated legajos are left out: their reports
    /// become roots (their manager is missing from the set) and they count
    /// as nobody's report.
    async fn fetch_employees(
        pool: &PgPool,
        tenant_id: Uuid,
    ) -> Result<Vec<Employee>, ServerFnError> {
        let rows = sqlx::query_as::<_, Employee>(&format!(
            "{EMPLOYEE_SELECT} WHERE e.tenant_id = $1 AND e.status = 'active' \
             ORDER BY e.last_name, e.first_name"
        ))
        .bind(tenant_id)
        .fetch_all(pool)
        .await?;
        Ok(rows)
    }

    /// Assembles the forest from the active rows.
    ///
    /// A root is an employee whose manager is missing from the set: no
    /// manager at all, or an inactive one. Children keep the fetch order
    /// (last_name, first_name).
    ///
    /// Cycle safety: writes reject manager loops, but a direct SQL write
    /// could still produce one, so every emitted node goes into `visited`
    /// before its subtree is built and a node already visited is never
    /// emitted again — the build always terminates and a cycle member
    /// appears exactly once, at its first position. Rows no root reaches
    /// (a pure cycle has no root) become extra roots in fetch order.
    fn build_forest(rows: &[&Employee], emails: EmailAccess) -> Vec<OrgNode> {
        let ids: HashSet<Uuid> = rows.iter().map(|employee| employee.id).collect();
        let mut children_of: HashMap<Uuid, Vec<&Employee>> = HashMap::new();
        let mut roots: Vec<&Employee> = Vec::new();
        for employee in rows.iter().copied() {
            match employee.manager_id {
                Some(manager) if ids.contains(&manager) => {
                    children_of.entry(manager).or_default().push(employee);
                }
                _ => roots.push(employee),
            }
        }

        // Every node already emitted: guards against cycles (no infinite
        // recursion) and duplicates (each employee appears exactly once).
        let mut visited = HashSet::new();
        let mut forest: Vec<OrgNode> = Vec::new();
        for employee in roots {
            if visited.insert(employee.id) {
                forest.push(build_node(employee, &children_of, &mut visited, emails));
            }
        }

        for employee in rows.iter().copied() {
            if visited.insert(employee.id) {
                forest.push(build_node(employee, &children_of, &mut visited, emails));
            }
        }
        forest
    }

    /// One node plus its (cycle-safe) subtree.
    fn build_node(
        employee: &Employee,
        children_of: &HashMap<Uuid, Vec<&Employee>>,
        visited: &mut HashSet<Uuid>,
        emails: EmailAccess,
    ) -> OrgNode {
        let mut children = Vec::new();
        let mut reports = 0;
        if let Some(direct) = children_of.get(&employee.id) {
            for report in direct.iter().copied() {
                if report.id != employee.id {
                    reports += 1;
                }
                // Skip a report already emitted elsewhere (cycle guard).
                if visited.insert(report.id) {
                    children.push(build_node(report, children_of, visited, emails));
                }
            }
        }
        OrgNode {
            id: employee.id,
            first_name: employee.first_name.clone(),
            last_name: employee.last_name.clone(),
            position: employee.position.clone(),
            department: employee.department.clone(),
            department_id: employee.department_id,
            email: (emails == EmailAccess::Shown).then(|| employee.email.clone()),
            hire_date: employee.hire_date,
            reports,
            children,
        }
    }
}

#[cfg(test)]
mod layout_tests;
#[cfg(test)]
mod view_tests;

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::{node_visible, ssr, OrgNode};
    use crate::auth::{AuthUser, Role};
    use crate::employees::ssr as legajo;
    use crate::employees::EmployeeInput;
    use crate::tenant::DEMO_ORG_ID;
    use uuid::Uuid;

    /// A minimal employee form input.
    fn input(
        first_name: &str,
        last_name: &str,
        email: &str,
        manager_id: Option<Uuid>,
        department_id: Option<Uuid>,
    ) -> EmployeeInput {
        EmployeeInput {
            first_name: first_name.into(),
            last_name: last_name.into(),
            email: email.into(),
            position: "Analista".into(),
            department_id: department_id.map(|id| id.to_string()),
            manager_id: manager_id.map(|id| id.to_string()),
            location: None,
            phone: None,
            hire_date: "2024-03-01".into(),
            birth_date: None,
        }
    }

    /// An admin viewer with no linked employee.
    fn admin() -> AuthUser {
        AuthUser {
            id: Uuid::new_v4(),
            tenant_id: DEMO_ORG_ID,
            email: "admin@nexo.dev".into(),
            role: Role::Admin,
            employee_id: None,
            employee_full_name: None,
        }
    }

    /// Seeds a platform user linked to `employee_id` and returns the
    /// `AuthUser` the session resolver would produce for it.
    async fn linked_user(
        pool: &sqlx::PgPool,
        email: &str,
        employee_id: Uuid,
        role: Role,
    ) -> AuthUser {
        let hash = crate::auth::ssr::hash_password("secreta-123").unwrap();
        let (id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO users (tenant_id, email, password_hash, role, employee_id) \
             VALUES ($1, $2, $3, $4, $5) RETURNING id",
        )
        .bind(DEMO_ORG_ID)
        .bind(email)
        .bind(&hash)
        .bind(role.as_str())
        .bind(employee_id)
        .fetch_one(pool)
        .await
        .unwrap();
        AuthUser {
            id,
            tenant_id: DEMO_ORG_ID,
            email: email.to_string(),
            role,
            employee_id: Some(employee_id),
            employee_full_name: None,
        }
    }

    /// A second tenant ("org B"): organization, department, admin user and
    /// an employee in that department (reporting to a B manager). Returns
    /// (department, manager, employee).
    async fn create_org_b(pool: &sqlx::PgPool) -> (Uuid, Uuid, Uuid) {
        let (tenant_id,): (Uuid,) = sqlx::query_as(
            "INSERT INTO organizations (name, slug) VALUES ('Org B', 'org-b') RETURNING id",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        let (department,): (Uuid,) = sqlx::query_as(
            "INSERT INTO departments (tenant_id, name) VALUES ($1, 'Ventas') RETURNING id",
        )
        .bind(tenant_id)
        .fetch_one(pool)
        .await
        .unwrap();
        let insert = "INSERT INTO employees \
             (tenant_id, first_name, last_name, email, position, department_id, \
              manager_id, hire_date) \
             VALUES ($1, $2, 'Bravo', $3, 'Vendedor', $4, $5, '2023-01-02') RETURNING id";
        let (manager,): (Uuid,) = sqlx::query_as(insert)
            .bind(tenant_id)
            .bind("Berta")
            .bind("berta@orgb.dev")
            .bind(department)
            .bind(None::<Uuid>)
            .fetch_one(pool)
            .await
            .unwrap();
        let (employee,): (Uuid,) = sqlx::query_as(insert)
            .bind(tenant_id)
            .bind("Bruno")
            .bind("bruno@orgb.dev")
            .bind(department)
            .bind(Some(manager))
            .fetch_one(pool)
            .await
            .unwrap();
        let hash = crate::auth::ssr::hash_password("secreta-123").unwrap();
        sqlx::query(
            "INSERT INTO users (tenant_id, email, password_hash, role, employee_id) \
             VALUES ($1, 'admin@orgb.dev', $2, 'admin', $3)",
        )
        .bind(tenant_id)
        .bind(&hash)
        .bind(manager)
        .execute(pool)
        .await
        .unwrap();
        (department, manager, employee)
    }

    /// Collects every id in the forest, depth-first.
    fn collect_ids(nodes: &[OrgNode], ids: &mut Vec<Uuid>) {
        for node in nodes {
            ids.push(node.id);
            collect_ids(&node.children, ids);
        }
    }

    /// A node with dummy identity fields (for the pure filter test).
    fn org_node(department_id: Option<Uuid>, children: Vec<OrgNode>) -> OrgNode {
        OrgNode {
            id: Uuid::new_v4(),
            first_name: "Nombre".into(),
            last_name: "Apellido".into(),
            position: "Puesto".into(),
            department: department_id.map(|_| "Área".into()),
            department_id,
            email: Some("nombre@nexo.dev".into()),
            hire_date: chrono::NaiveDate::from_ymd_opt(2024, 3, 1).unwrap(),
            reports: children.len() as u32,
            children,
        }
    }

    /// 22/12/2026 at noon in Buenos Aires.
    fn now() -> chrono::DateTime<chrono::Utc> {
        "2026-12-22T15:00:00Z".parse().unwrap()
    }

    /// The forest `user` reads.
    async fn tree_of(pool: &sqlx::PgPool, user: &AuthUser) -> Vec<OrgNode> {
        chart_at(pool, user, now()).await.tree
    }

    /// The chart `user` reads at `at`, with their grants.
    async fn chart_at(
        pool: &sqlx::PgPool,
        user: &AuthUser,
        at: chrono::DateTime<chrono::Utc>,
    ) -> super::ChartData {
        let grants = crate::permissions::ssr::resolve(pool, user).await.unwrap();
        ssr::org_chart_at(pool, user, &grants, at).await.unwrap()
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn tree_builds_from_manager_lines(pool: sqlx::PgPool) {
        let ceo = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &input("María", "Fuentes", "ceo@nexo.dev", None, None),
        )
        .await
        .unwrap();
        let lead = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &input("Diego", "López", "lead@nexo.dev", Some(ceo), None),
        )
        .await
        .unwrap();
        let rios = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &input("Ana", "Rios", "rios@nexo.dev", Some(lead), None),
        )
        .await
        .unwrap();
        let soto = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &input("Beto", "Soto", "soto@nexo.dev", Some(lead), None),
        )
        .await
        .unwrap();

        let tree = tree_of(&pool, &admin()).await;

        assert_eq!(tree.len(), 1, "the CEO is the single root");
        assert_eq!(tree[0].id, ceo);
        let lead_node = &tree[0].children[0];
        assert_eq!(lead_node.id, lead);
        // Reports keep fetch order: last_name, first_name (Rios < Soto).
        assert_eq!(lead_node.children.len(), 2);
        assert_eq!(lead_node.children[0].id, rios);
        assert_eq!(lead_node.children[1].id, soto);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn cycle_members_appear_once_and_build_terminates(pool: sqlx::PgPool) {
        let x = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &input("X", "Xavier", "x@nexo.dev", None, None),
        )
        .await
        .unwrap();
        let y = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &input("Y", "Yanina", "y@nexo.dev", None, None),
        )
        .await
        .unwrap();

        // Corrupt the reporting lines directly, bypassing the app-level
        // cycle guard: x reports to y and y reports to x.
        for (employee, manager) in [(x, y), (y, x)] {
            sqlx::query("UPDATE employees SET manager_id = $1 WHERE id = $2")
                .bind(manager)
                .bind(employee)
                .execute(&pool)
                .await
                .unwrap();
        }

        // Returning at all proves the builder terminates; each member of
        // the cycle must appear exactly once, at its first position.
        let tree = tree_of(&pool, &admin()).await;

        let mut ids = Vec::new();
        collect_ids(&tree, &mut ids);
        assert_eq!(ids.iter().filter(|id| **id == x).count(), 1);
        assert_eq!(ids.iter().filter(|id| **id == y).count(), 1);
    }

    /// S5 (T4 of `odd/tasks/personas.md`): whoever holds the organigrama
    /// sees the whole company, not their área. Before T4 the collaborator
    /// of Ventas saw only [head, rios, soto].
    #[sqlx::test(migrations = "./migrations")]
    async fn every_holder_sees_the_whole_company(pool: sqlx::PgPool) {
        let (ventas,): (Uuid,) = sqlx::query_as(
            "INSERT INTO departments (tenant_id, name) VALUES ($1, 'Ventas') RETURNING id",
        )
        .bind(DEMO_ORG_ID)
        .fetch_one(&pool)
        .await
        .unwrap();
        let (sistemas,): (Uuid,) = sqlx::query_as(
            "INSERT INTO departments (tenant_id, name) VALUES ($1, 'Sistemas') RETURNING id",
        )
        .bind(DEMO_ORG_ID)
        .fetch_one(&pool)
        .await
        .unwrap();

        // A CEO outside Ventas, a Ventas head reporting to the CEO, two
        // Ventas sellers under the head, and an unrelated Sistemas dev.
        let ceo = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &input("María", "Fuentes", "ceo@nexo.dev", None, None),
        )
        .await
        .unwrap();
        let head = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &input("Laura", "Vera", "vera@nexo.dev", Some(ceo), Some(ventas)),
        )
        .await
        .unwrap();
        let rios = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &input("Ana", "Rios", "rios@nexo.dev", Some(head), Some(ventas)),
        )
        .await
        .unwrap();
        let soto = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &input("Beto", "Soto", "soto@nexo.dev", Some(head), Some(ventas)),
        )
        .await
        .unwrap();
        let dev = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &input("Caro", "Puente", "dev@nexo.dev", Some(ceo), Some(sistemas)),
        )
        .await
        .unwrap();

        let user = linked_user(&pool, "vendedor@nexo.dev", rios, Role::Employee).await;
        let leader = linked_user(&pool, "jefa@nexo.dev", head, Role::Employee).await;
        let no_legajo = AuthUser {
            employee_id: None,
            ..user.clone()
        };

        // The same company-wide forest for a collaborator of Ventas, its
        // leader, an admin and an account without a legajo (S18); children
        // in fetch order (Puente < Vera; Rios < Soto).
        for viewer in [user.clone(), leader, admin(), no_legajo] {
            let chart = chart_at(&pool, &viewer, now()).await;
            let mut ids = Vec::new();
            collect_ids(&chart.tree, &mut ids);
            assert_eq!(ids, vec![ceo, dev, head, rios, soto], "{}", viewer.email);
            assert_eq!(chart.me, viewer.employee_id);
            assert_eq!(chart.departments.len(), 2);
        }
        let _ = (ventas, sistemas);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn org_chart_never_includes_other_tenant_nodes(pool: sqlx::PgPool) {
        let (b_department, b_manager, b_employee) = create_org_b(&pool).await;
        let (ventas,): (Uuid,) = sqlx::query_as(
            "INSERT INTO departments (tenant_id, name) VALUES ($1, 'Ventas') RETURNING id",
        )
        .bind(DEMO_ORG_ID)
        .fetch_one(&pool)
        .await
        .unwrap();
        let head = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &input("Laura", "Vera", "vera@nexo.dev", None, Some(ventas)),
        )
        .await
        .unwrap();
        let seller = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &input("Ana", "Rios", "rios@nexo.dev", Some(head), Some(ventas)),
        )
        .await
        .unwrap();

        // Admin of A: the whole of A, nothing of B (nodes or departments).
        let chart = chart_at(&pool, &admin(), now()).await;
        let (tree, departments) = (chart.tree, chart.departments);
        let mut ids = Vec::new();
        collect_ids(&tree, &mut ids);
        assert_eq!(ids, vec![head, seller]);
        let department_ids: Vec<Uuid> = departments.iter().map(|d| d.id).collect();
        assert_eq!(department_ids, vec![ventas]);
        assert!(!department_ids.contains(&b_department));

        // A collaborator of A (the whole of A since T4): still no B nodes.
        let user = linked_user(&pool, "vendedor@nexo.dev", seller, Role::Employee).await;
        let chart = chart_at(&pool, &user, now()).await;
        let (tree, departments) = (chart.tree, chart.departments);
        let mut ids = Vec::new();
        collect_ids(&tree, &mut ids);
        assert_eq!(ids, vec![head, seller]);
        assert!(!ids.contains(&b_manager) && !ids.contains(&b_employee));
        assert_eq!(departments.len(), 1);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn inactive_employees_are_left_out_of_the_chart(pool: sqlx::PgPool) {
        let (ventas,): (Uuid,) = sqlx::query_as(
            "INSERT INTO departments (tenant_id, name) VALUES ($1, 'Ventas') RETURNING id",
        )
        .bind(DEMO_ORG_ID)
        .fetch_one(&pool)
        .await
        .unwrap();
        let save = |first, last, email, manager| {
            let input = input(first, last, email, manager, Some(ventas));
            let pool = &pool;
            async move { legajo::save(pool, DEMO_ORG_ID, None, &input).await.unwrap() }
        };
        let ceo = save("María", "Fuentes", "ceo@nexo.dev", None).await;
        let lead = save("Diego", "López", "lead@nexo.dev", Some(ceo)).await;
        let rios = save("Ana", "Rios", "rios@nexo.dev", Some(lead)).await;
        legajo::set_status(&pool, DEMO_ORG_ID, lead, "inactive")
            .await
            .unwrap();
        let viewer = linked_user(&pool, "rios@nexo.dev", rios, Role::Employee).await;

        // Admin and collaborator alike: the inactive lead is gone, their
        // report becomes a root of the forest, and the lead counts as
        // nobody's report.
        for user in [admin(), viewer] {
            let tree = tree_of(&pool, &user).await;
            let roots: Vec<Uuid> = tree.iter().map(|node| node.id).collect();
            assert_eq!(roots, vec![ceo, rios], "{:?}", user.role);
            let mut ids = Vec::new();
            collect_ids(&tree, &mut ids);
            assert!(!ids.contains(&lead));
            assert_eq!(tree[0].reports, 0, "the inactive lead is not counted");
        }
    }

    /// A node carries what its card shows and nothing else: no phone,
    /// birth date, sede, status nor account (T4 of `odd/tasks/personas.md`).
    #[sqlx::test(migrations = "./migrations")]
    async fn a_node_carries_its_card_and_counts_active_reports(pool: sqlx::PgPool) {
        let mut boss_input = input("María", "Fuentes", "ceo@nexo.dev", None, None);
        boss_input.phone = Some("+54 9 11 5555-0101".into());
        boss_input.birth_date = Some("1980-07-14".into());
        boss_input.location = Some("Sede Centro".into());
        let boss = legajo::save(&pool, DEMO_ORG_ID, None, &boss_input)
            .await
            .unwrap();
        let mut reports = Vec::new();
        for (first, email) in [
            ("Ana", "ana@nexo.dev"),
            ("Beto", "beto@nexo.dev"),
            ("Caro", "caro@nexo.dev"),
        ] {
            reports.push(
                legajo::save(
                    &pool,
                    DEMO_ORG_ID,
                    None,
                    &input(first, "Rios", email, Some(boss), None),
                )
                .await
                .unwrap(),
            );
        }
        legajo::set_status(&pool, DEMO_ORG_ID, reports[2], "inactive")
            .await
            .unwrap();
        let tree = tree_of(&pool, &admin()).await;
        assert_eq!(tree.len(), 1);
        let node = &tree[0];
        assert_eq!(node.reports, 2, "only the active reports");
        assert_eq!(node.children.len(), 2);
        assert_eq!(node.email.as_deref(), Some("ceo@nexo.dev"));
        assert_eq!(
            node.hire_date,
            chrono::NaiveDate::from_ymd_opt(2024, 3, 1).unwrap()
        );
        assert_eq!(node.children[0].reports, 0);

        let text = leptos::serde_json::to_string(&tree).unwrap();
        let value: leptos::serde_json::Value = leptos::serde_json::from_str(&text).unwrap();
        let mut keys: Vec<&str> = value[0]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "children",
                "department",
                "department_id",
                "email",
                "first_name",
                "hire_date",
                "id",
                "last_name",
                "position",
                "reports"
            ]
        );
        for absent in [
            "5555",
            "1980",
            "07-14",
            "Sede Centro",
            "phone",
            "birth",
            "status",
            "active",
            "location",
        ] {
            assert!(!text.contains(absent), "{absent}: {text}");
        }
    }

    /// A colleague's e-mail is directory data (R1-001 of the T4 review):
    /// the node carries it only for a holder of `usuarios.ver_directorio`;
    /// otherwise the field is not in the answer at all.
    #[sqlx::test(migrations = "./migrations")]
    async fn the_email_travels_only_with_the_directory(pool: sqlx::PgPool) {
        let ceo = legajo::save(
            &pool,
            DEMO_ORG_ID,
            None,
            &input("María", "Fuentes", "ceo@nexo.dev", None, None),
        )
        .await
        .unwrap();
        let viewer = linked_user(&pool, "ceo-cuenta@nexo.dev", ceo, Role::Employee).await;
        let tree = tree_of(&pool, &viewer).await;
        assert_eq!(tree[0].email.as_deref(), Some("ceo@nexo.dev"));
        sqlx::query(
            "DELETE FROM role_permissions WHERE tenant_id = $1 \
             AND role = 'collaborator' AND permission = 'usuarios.ver_directorio'",
        )
        .bind(DEMO_ORG_ID)
        .execute(&pool)
        .await
        .unwrap();
        let tree = tree_of(&pool, &viewer).await;
        assert_eq!(tree[0].email, None);
        let text = leptos::serde_json::to_string(&tree).unwrap();
        assert!(
            !text.contains("email") && !text.contains("ceo@nexo.dev"),
            "{text}"
        );
        assert!(text.contains("hire_date"), "the seniority stays: {text}");
        // Administrador holds every permission.
        let tree = tree_of(&pool, &admin()).await;
        assert_eq!(tree[0].email.as_deref(), Some("ceo@nexo.dev"));
    }

    /// The day the seniority chips count to is the company's.
    #[sqlx::test(migrations = "./migrations")]
    async fn the_chart_brings_the_companys_day(pool: sqlx::PgPool) {
        let late: chrono::DateTime<chrono::Utc> = "2026-12-23T02:00:00Z".parse().unwrap();
        let chart = chart_at(&pool, &admin(), late).await;
        assert_eq!(
            chart.today,
            chrono::NaiveDate::from_ymd_opt(2026, 12, 22).unwrap()
        );
        assert_eq!(chart.me, None);
    }

    #[test]
    fn filter_visibility_keeps_ancestors_of_matches() {
        let ventas = Uuid::new_v4();
        let sistemas = Uuid::new_v4();

        let leaf = org_node(Some(sistemas), Vec::new());
        let side = org_node(Some(ventas), Vec::new());
        let mid = org_node(Some(ventas), vec![leaf.clone(), side.clone()]);
        let root = org_node(Some(ventas), vec![mid.clone()]);

        // No filter: everything shows.
        assert!(node_visible(&root, None));
        // Sistemas filter: the leaf matches and its ancestors stay visible;
        // the unrelated side branch does not.
        assert!(node_visible(&root, Some(sistemas)));
        assert!(node_visible(&mid, Some(sistemas)));
        assert!(node_visible(&leaf, Some(sistemas)));
        assert!(!node_visible(&side, Some(sistemas)));
    }
}
