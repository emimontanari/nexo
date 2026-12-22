//! Organigrama: the reporting-line tree derived from `employees.manager_id`.
//!
//! The server function fetches every employee once, assembles the forest in
//! memory (cycle-safe) and hands it to the client, which renders it with
//! per-branch expand/collapse and a department filter. Non-admins only see
//! their own department's slice of the organization.

use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use uuid::Uuid;

use crate::people::{PeopleTab, PeopleTabs};

/// One node of the org chart: an employee plus their direct reports.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OrgNode {
    pub id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub position: String,
    pub department: Option<String>,
    pub department_id: Option<Uuid>,
    pub children: Vec<OrgNode>,
}

/// The chart for the signed-in user: the reporting forest plus the
/// departments list (for the area filter).
#[server]
pub async fn org_chart() -> Result<(Vec<OrgNode>, Vec<crate::employees::Department>), ServerFnError>
{
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check(Permission::OrgChart)?;
    let pool = pool().await?;
    crate::orgchart::ssr::org_chart(&pool, &user).await
}

/// The filter `<select>` value as a department id; an empty or unparsable
/// value means "no filter".
fn parse_filter(value: &str) -> Option<Uuid> {
    Uuid::parse_str(value.trim()).ok()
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
    use super::OrgNode;
    use crate::auth::AuthUser;
    use crate::employees::{Department, Employee};
    use leptos::prelude::*;
    use sqlx::PgPool;
    use std::collections::{HashMap, HashSet};
    use uuid::Uuid;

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

    /// Which employees the viewer may see.
    enum Scope {
        /// The whole organization (admin).
        Full,
        /// One department's slice (non-admin linked to an employee).
        Department(Uuid),
        /// Nothing (non-admin without a linked employee or department).
        Empty,
    }

    /// The pool-level chart builder: resolves what `user` may see, fetches
    /// the employees of the user's tenant once and assembles the reporting
    /// forest. Nothing outside `user.tenant_id` is ever read.
    pub async fn org_chart(
        pool: &PgPool,
        user: &AuthUser,
    ) -> Result<(Vec<OrgNode>, Vec<Department>), ServerFnError> {
        let scope = scope_for(pool, user).await?;
        let rows = fetch_employees(pool, user.tenant_id).await?;
        let scoped: Vec<&Employee> = match scope {
            Scope::Full => rows.iter().collect(),
            Scope::Department(department) => rows
                .iter()
                .filter(|employee| employee.department_id == Some(department))
                .collect(),
            Scope::Empty => Vec::new(),
        };
        let tree = build_forest(&scoped);
        let departments =
            crate::employees::ssr::list_departments_in_tenant(pool, user.tenant_id).await?;
        Ok((tree, departments))
    }

    /// Admins see everything; anyone else sees their linked employee's
    /// department, or nothing when unlinked or department-less.
    async fn scope_for(pool: &PgPool, user: &AuthUser) -> Result<Scope, ServerFnError> {
        if crate::permissions::ssr::over_company(user, crate::permissions::Permission::OrgChart) {
            return Ok(Scope::Full);
        }
        match user.employee_id {
            Some(employee_id) => {
                let employee =
                    crate::employees::ssr::get_in_tenant(pool, user.tenant_id, employee_id).await?;
                Ok(match employee.and_then(|employee| employee.department_id) {
                    Some(department) => Scope::Department(department),
                    None => Scope::Empty,
                })
            }
            None => Ok(Scope::Empty),
        }
    }

    /// The tenant's active employees at once, ordered by name; the tree
    /// keeps this order. Deactivated legajos are left out: their reports
    /// become roots (their manager is missing from the set).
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

    /// Assembles the forest from the already-scoped rows.
    ///
    /// A root is an employee whose manager is missing from the set: no
    /// manager at all, or a manager outside the scoped slice (a department
    /// head whose own manager lives in another area). Children keep the
    /// fetch order (last_name, first_name).
    ///
    /// Cycle safety: writes reject manager loops, but a direct SQL write
    /// could still produce one, so every emitted node goes into `visited`
    /// before its subtree is built and a node already visited is never
    /// emitted again — the build always terminates and a cycle member
    /// appears exactly once, at its first position. Rows no root reaches
    /// (a pure cycle has no root) become extra roots in fetch order.
    fn build_forest(rows: &[&Employee]) -> Vec<OrgNode> {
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
                forest.push(build_node(employee, &children_of, &mut visited));
            }
        }

        for employee in rows.iter().copied() {
            if visited.insert(employee.id) {
                forest.push(build_node(employee, &children_of, &mut visited));
            }
        }
        forest
    }

    /// One node plus its (cycle-safe) subtree.
    fn build_node(
        employee: &Employee,
        children_of: &HashMap<Uuid, Vec<&Employee>>,
        visited: &mut HashSet<Uuid>,
    ) -> OrgNode {
        let mut children = Vec::new();
        if let Some(reports) = children_of.get(&employee.id) {
            for report in reports.iter().copied() {
                // Skip a report already emitted elsewhere (cycle guard).
                if visited.insert(report.id) {
                    children.push(build_node(report, children_of, visited));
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
            children,
        }
    }
}

// ---------------------------------------------------------------------------
// Pages
// ---------------------------------------------------------------------------

/// Organigrama page: the reporting tree for the signed-in user.
#[component]
pub fn OrgChartPage() -> impl IntoView {
    view! {
        <div class="max-w-3xl mx-auto">
            <h1 class="text-2xl font-bold">"Organigrama"</h1>
            <p class="mt-1 text-sm text-slate-500">
                "Líneas de reporte del equipo. Tocá la flecha para expandir o colapsar cada rama."
            </p>
            <div class="mb-4">
                <PeopleTabs active=PeopleTab::OrgChart/>
            </div>
            <Await future=org_chart() let:data>
                {match data.clone() {
                    Ok((tree, departments)) => view! {
                        <OrgChartView tree departments/>
                    }
                    .into_any(),
                    Err(err) => view! {
                        <p class="rounded-lg bg-red-50 px-4 py-3 text-sm text-red-700">
                            {err.to_string()}
                        </p>
                    }
                    .into_any(),
                }}
            </Await>
        </div>
    }
}

/// Chart body once data resolved: area filter + expandable forest.
#[component]
fn OrgChartView(
    tree: Vec<OrgNode>,
    departments: Vec<crate::employees::Department>,
) -> impl IntoView {
    // Top-level branches start expanded: the collapsed set starts empty.
    let collapsed = RwSignal::new(HashSet::<Uuid>::new());
    let filter = RwSignal::new(String::new());
    let tree_empty = tree.is_empty();
    let tree_for_list = tree.clone();

    view! {
        <label class="mb-4 flex items-center gap-2 text-sm text-slate-600">
            <span>"Área"</span>
            <select
                bind:value=filter
                class="rounded-lg border border-slate-300 px-3 py-2 text-sm focus:outline-none focus:ring-2 focus:ring-blue-500"
            >
                <option value="">"Todas"</option>
                {departments.iter().map(|d| view! {
                    <option value=d.id.to_string()>{d.name.clone()}</option>
                }).collect_view()}
            </select>
        </label>

        <ul class="space-y-2">
            <For
                each=move || {
                    let department = parse_filter(&filter.get());
                    tree_for_list
                        .iter()
                        .filter(|node| node_visible(node, department))
                        .cloned()
                        .collect::<Vec<_>>()
                }
                key=|node| node.id
                let:node
            >
                <OrgBranch node=node collapsed/>
            </For>
        </ul>

        {move || {
            let department = parse_filter(&filter.get());
            let any_visible = tree.iter().any(|node| node_visible(node, department));
            if any_visible {
                ().into_any()
            } else {
                let message = if tree_empty {
                    "No hay personas para mostrar en el organigrama."
                } else {
                    "Nadie pertenece al área seleccionada."
                };
                view! {
                    <p class="mt-3 rounded-lg bg-amber-50 px-4 py-3 text-sm text-amber-700">
                        {message}
                    </p>
                }
                .into_any()
            }
        }}
    }
}

/// One employee card plus their collapsible direct reports.
#[component]
fn OrgBranch(node: OrgNode, collapsed: RwSignal<HashSet<Uuid>>) -> impl IntoView {
    // Extract everything the card needs up front: the remaining `node` is
    // consumed by the children block, and reactive closures below must own
    // their captures outright (Show-style Fn children cannot move out).
    let has_children = !node.children.is_empty();
    let id = node.id;
    let name = format!("{} {}", node.first_name, node.last_name);
    let position = node.position.clone();
    let department = node.department.clone();
    let children = node.children.clone();

    view! {
        <li>
            <div class="flex items-center gap-3 rounded-xl border border-slate-200 bg-white px-4 py-3">
                {has_children.then(move || view! {
                    <button
                        on:click=move |_| collapsed.update(|set| {
                            if !set.insert(id) {
                                set.remove(&id);
                            }
                        })
                        class="h-6 w-6 shrink-0 rounded text-slate-500 hover:bg-slate-100"
                        aria-label="Expandir o colapsar"
                    >
                        {move || if collapsed.get().contains(&id) { "▸" } else { "▾" }}
                    </button>
                })}
                <div class="min-w-0">
                    <div class="truncate font-medium">{name}</div>
                    <div class="truncate text-sm text-slate-500">{position}</div>
                </div>
                {department.map(|department| view! {
                    <span class="ml-auto shrink-0 rounded-full bg-blue-50 px-2.5 py-0.5 text-xs font-medium text-blue-700">
                        {department}
                    </span>
                })}
            </div>
            {has_children.then(move || view! {
                <ul
                    class=move || if collapsed.get().contains(&id) {
                        "hidden"
                    } else {
                        "mt-2 space-y-2 pl-5"
                    }
                >
                    <For each=move || children.clone() key=|child| child.id let:child>
                        // Erase the recursive view's type: an `impl IntoView`
                        // return would embed itself (E0720 recursive opaque).
                        {view! { <OrgBranch node=child collapsed/> }.into_any()}
                    </For>
                </ul>
            })}
        </li>
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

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
            children,
        }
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

        let (tree, _) = ssr::org_chart(&pool, &admin()).await.unwrap();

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
        let (tree, _) = ssr::org_chart(&pool, &admin()).await.unwrap();

        let mut ids = Vec::new();
        collect_ids(&tree, &mut ids);
        assert_eq!(ids.iter().filter(|id| **id == x).count(), 1);
        assert_eq!(ids.iter().filter(|id| **id == y).count(), 1);
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn department_scope_for_non_admin(pool: sqlx::PgPool) {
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

        let (tree, _) = ssr::org_chart(&pool, &user).await.unwrap();

        // Only the Ventas slice, with the head as the root of the scoped
        // forest (her own manager lives outside the department).
        let mut ids = Vec::new();
        collect_ids(&tree, &mut ids);
        assert_eq!(ids, vec![head, rios, soto]);
        assert!(!ids.contains(&ceo));
        assert!(!ids.contains(&dev));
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
        let (tree, departments) = ssr::org_chart(&pool, &admin()).await.unwrap();
        let mut ids = Vec::new();
        collect_ids(&tree, &mut ids);
        assert_eq!(ids, vec![head, seller]);
        let department_ids: Vec<Uuid> = departments.iter().map(|d| d.id).collect();
        assert_eq!(department_ids, vec![ventas]);
        assert!(!department_ids.contains(&b_department));

        // Non-admin of A scoped to its department: still no B nodes.
        let user = linked_user(&pool, "vendedor@nexo.dev", seller, Role::Employee).await;
        let (tree, departments) = ssr::org_chart(&pool, &user).await.unwrap();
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

        // Admin and department scopes alike: the inactive lead is gone and
        // their report becomes a root of the forest.
        for user in [admin(), viewer] {
            let (tree, _) = ssr::org_chart(&pool, &user).await.unwrap();
            let roots: Vec<Uuid> = tree.iter().map(|node| node.id).collect();
            assert_eq!(roots, vec![ceo, rios], "{:?}", user.role);
            let mut ids = Vec::new();
            collect_ids(&tree, &mut ids);
            assert!(!ids.contains(&lead));
        }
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
