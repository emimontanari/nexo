//! Characterization of the migrated guards (T9 of
//! `odd/tasks/usuarios-roles-ajustes.md`): the inventory rows of `super`
//! whose guard asks the resolver. For them the comparison of
//! `super::equivalence_tests` ("resolver vs today's guard") would compare
//! the resolver with itself, so each row moved here and pins, situation by
//! situation, what the real server function (or the screen's own check)
//! answers with the default grants: the six situations of the equivalence
//! (seven users) plus an account without a legajo (S18).
//!
//! The answer of a call is reduced to the guard's verdict: refused with
//! the permission error, refused for lacking a legajo, or let through (it
//! may still fail afterwards for its own reasons: a made-up id, an empty
//! form). Calls that would write pass made-up ids or empty forms, so the
//! world stays as built.
//!
//! Every row of the inventory is either compared there or characterized
//! here ([`every_inventory_row_is_compared_or_characterized`]).

use std::future::Future;
use std::pin::Pin;

use chrono::{TimeZone, Utc};
use leptos::prelude::ServerFnError;
use uuid::Uuid;

use super::catalogue::{Held, Permission as P};
use super::roles::DENIED;
use super::tests::{account, in_session, Situation, World};
use crate::auth::AuthUser;
use crate::comms::PostView;
use crate::shell::ShellKind;

/// The guard's verdict on one call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    /// Let through (or offered, for a screen's check).
    Passed,
    /// Refused with the permission error (or not offered).
    Denied,
    /// Refused because the account has no legajo.
    NoLegajo,
}

/// The legajo refusal of the features of one's own.
const NO_LEGAJO: &str = "Tu usuario no tiene un legajo asociado.";

/// The verdict of a server function's answer.
pub(super) fn verdict<T>(result: Result<T, ServerFnError>) -> Verdict {
    match result {
        Ok(_) => Verdict::Passed,
        Err(err) => match crate::attendance::clock::refusal_text(&err).as_str() {
            DENIED => Verdict::Denied,
            NO_LEGAJO => Verdict::NoLegajo,
            _ => Verdict::Passed,
        },
    }
}

/// Whether a screen offers it.
pub(super) fn offered(yes: bool) -> Verdict {
    if yes {
        Verdict::Passed
    } else {
        Verdict::Denied
    }
}

/// Who calls: a situation of the equivalence or the account without a
/// legajo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Who {
    In(Situation),
    NoLegajo,
}

/// What a call gets to work with.
#[derive(Clone)]
pub(super) struct Ctx {
    pub pool: sqlx::PgPool,
    pub user: AuthUser,
    /// What the shell brings for the user (`panel_session`).
    pub held: Held,
}

pub(super) type Call = Box<dyn Fn(Ctx) -> Pin<Box<dyn Future<Output = Verdict>>>>;

/// A call over `c` (a [`Ctx`]) answering a [`Verdict`].
macro_rules! call {
    (|$c:ident| $body:expr) => {
        Box::new(move |$c: Ctx| {
            Box::pin(async move {
                #[allow(unused_variables)]
                let $c = $c;
                $body
            }) as Pin<Box<dyn Future<Output = Verdict>>>
        }) as Call
    };
}

/// What a row answers with the default grants.
#[derive(Clone, Copy, Debug)]
pub(super) enum Expect {
    /// Administrador only (any company): everyone else is refused, with or
    /// without a legajo.
    AdminOnly,
    /// Everyone with a legajo (Colaborador); the account without one gets
    /// what it got before (S18): the verdict given.
    Collaborator(Verdict),
}

impl Expect {
    fn of(self, who: Who) -> Verdict {
        match self {
            Expect::AdminOnly => offered(matches!(
                who,
                Who::In(Situation::Admin) | Who::In(Situation::OtherAdmin)
            )),
            Expect::Collaborator(no_legajo) => match who {
                Who::In(_) => Verdict::Passed,
                Who::NoLegajo => no_legajo,
            },
        }
    }
}

/// One characterized row of the inventory.
pub(super) struct Row {
    pub site: &'static str,
    pub permission: P,
    pub expect: Expect,
    pub call: Call,
}

fn row(site: &'static str, permission: P, expect: Expect, call: Call) -> Row {
    Row {
        site,
        permission,
        expect,
        call,
    }
}

/// A made-up id: nothing of any company.
fn nobody() -> String {
    Uuid::new_v4().to_string()
}

/// Step 1 of the plan (L22): the console's guards, Administrador only.
#[rustfmt::skip]
fn console_rows() -> Vec<Row> {
    use crate::employees::users::{list_users, ssr::export_at, UsersInput};
    use crate::employees::{
        deactivate_employee, employee_form, future_leave_to_cancel, list_employees,
        reactivate_employee, save_employee, EmployeeInput, SentField,
    };
    use crate::settings::catalog::{delete_catalog_entry, list_catalog, save_catalog_entry, EntryInput, Kind};
    use crate::settings::{load_settings, save_settings, SettingsInput};
    use crate::turnos::server as shifts;
    use crate::vacaciones::admin::policies::server as policies;
    use crate::vacaciones::admin::server as types;
    use crate::vacaciones::admin::sheets::{server as sheets, types::SheetKind};
    use Expect::AdminOnly as A;

    let now = Utc.with_ymd_and_hms(2026, 3, 4, 15, 0, 0).unwrap();
    let mut rows = vec![
        // Usuarios
        row("employees.rs:82 list_employees", P::UsersView, A, call!(|c| verdict(list_employees().await))),
        row("employees.rs:223+401 employee_form", P::UsersEdit, A, call!(|c| verdict(employee_form(None).await))),
        row("employees.rs:243 save_employee", P::UsersEdit, A, call!(|c| verdict(
            save_employee(None, EmployeeInput::default(), SentField::default(), SentField::default()).await))),
        row("employees.rs:265+817 deactivate_employee", P::UsersDeactivate, A, call!(|c| verdict(deactivate_employee(nobody()).await))),
        row("employees.rs:283+882 reactivate_employee", P::UsersDeactivate, A, call!(|c| verdict(reactivate_employee(nobody()).await))),
        row("employees.rs:301+719 future_leave_to_cancel", P::UsersDeactivate, A, call!(|c| verdict(future_leave_to_cancel(nobody()).await))),
        row("employees/users.rs:444+685 list_users", P::UsersView, A, call!(|c| verdict(list_users(UsersInput::default(), None).await))),
        row("employees/users.rs:459 user_filters", P::UsersView, A, call!(|c| verdict(crate::employees::users::user_filters().await))),
        row("employees/users.rs:826+685 users CSV (role == Admin)", P::UsersExport, A, call!(|c| verdict(
            export_at(&c.pool, &c.user, &UsersInput::default(), now).await))),
        // Ajustes
        row("settings.rs:233 load_settings", P::SettingsGeneral, A, call!(|c| verdict(load_settings().await))),
        row("settings.rs:249 save_settings", P::SettingsGeneral, A, call!(|c| verdict(save_settings(SettingsInput::default()).await))),
        row("vacaciones/admin/policies/server.rs:147 save_time_zone", P::SettingsGeneral, A, call!(|c| verdict(
            policies::save_time_zone("Nada/Nada".into()).await))),
        row("settings/catalog.rs:270 list_catalog", P::SettingsCatalog, A, call!(|c| verdict(list_catalog(Kind::Area).await))),
        row("settings/catalog.rs:290 save_catalog_entry", P::SettingsCatalog, A, call!(|c| verdict(
            save_catalog_entry(Kind::Area, None, EntryInput::default()).await))),
        row("settings/catalog.rs:305 delete_catalog_entry", P::SettingsCatalog, A, call!(|c| verdict(
            delete_catalog_entry(Kind::Area, Uuid::new_v4()).await))),
        // Vacaciones: the console
        row("vacaciones/types_panel.rs:51 Administrar (role == Admin)", P::LeaveTypes, A, call!(|c| offered(
            crate::vacaciones::types_panel::manages(&c.held)))),
        row("vacaciones/admin/sheets/server.rs:17 preview_sheet", P::LeaveImport, A, call!(|c| verdict(
            sheets::preview_sheet(SheetKind::Balances, String::new()).await))),
        row("vacaciones/admin/sheets/server.rs:35 import_sheet", P::LeaveImport, A, call!(|c| verdict(
            sheets::import_sheet(SheetKind::Balances, String::new(), true).await))),
        row("vacaciones/admin/sheets/server.rs:50 sheet_imports", P::LeaveImport, A, call!(|c| verdict(sheets::sheet_imports().await))),
        // Reconocimientos
        row("culture.rs:184 pending_redemptions", P::RedemptionsDecide, A, call!(|c| verdict(crate::culture::pending_redemptions().await))),
        row("culture.rs:195 decide_redemption", P::RedemptionsDecide, A, call!(|c| verdict(
            crate::culture::decide_redemption(nobody(), "true".into()).await))),
        row("culture.rs:571 decide_redemption_for", P::RedemptionsDecide, A, call!(|c| verdict(
            crate::culture::ssr::decide_redemption_for(&c.pool, &c.user, Uuid::new_v4(), true).await))),
        row("culture.rs:810 redemption queue (role == Admin)", P::RedemptionsDecide, A, call!(|c| offered(
            c.held.has(P::RedemptionsDecide)))),
        // Comunicación
        row("comms.rs:335 create_post (news)", P::NewsPublish, A, call!(|c| verdict(
            crate::comms::ssr::create_post_for(&c.pool, &c.user, "news", "Hola", Some("Título".into()), None, false).await))),
        row("comms.rs:537 news composer (role == Admin)", P::NewsPublish, A, call!(|c| offered(c.held.has(P::NewsPublish)))),
        // Consola and navigation
        row("shell/admin.rs:47 console gate", P::Console, A, call!(|c| match crate::shell::check_admin_access().await {
            Ok(crate::shell::AdminAccess::Admin(_)) => Verdict::Passed,
            _ => Verdict::Denied,
        })),
        row("showcase.rs:42 components_access", P::Console, A, call!(|c| verdict(crate::showcase::components_access().await))),
        row("shell/nav.rs:304 switcher", P::Console, A, call!(|c| offered(ShellKind::Collab.switcher(&c.held).is_some()))),
        row("shell/topbar.rs:130 is_admin (role == Admin)", P::Console, A, call!(|c| offered(c.held.has(P::Console)))),
    ];
    for (site, label) in [
        ("shell/nav.rs ADMIN_NAV Usuarios", "Usuarios"),
        ("shell/nav.rs ADMIN_NAV Vacaciones y permisos", "Vacaciones y permisos"),
        ("shell/nav.rs ADMIN_NAV Turnos", "Turnos"),
        ("shell/nav.rs ADMIN_NAV Ajustes", "Ajustes"),
    ] {
        rows.push(row(site, P::Console, A, call!(|c| offered(
            ShellKind::Admin.items_for(c.user.role, &c.held).iter().any(|item| item.label == label)))));
    }
    // The admin-only server functions of the console, one row each.
    let id = nobody;
    let functions: Vec<(&'static str, P, Call)> = vec![
        ("vacaciones/admin/server.rs:17 admin_leave_types", P::LeaveTypes, call!(|c| verdict(types::admin_leave_types().await))),
        ("vacaciones/admin/server.rs:31 create_leave_type", P::LeaveTypes, call!(|c| verdict(types::create_leave_type(Default::default()).await))),
        ("vacaciones/admin/server.rs:45 update_leave_type", P::LeaveTypes, call!(|c| verdict(types::update_leave_type(id(), Default::default()).await))),
        ("vacaciones/admin/server.rs:59 archive_leave_type", P::LeaveTypes, call!(|c| verdict(types::archive_leave_type(id()).await))),
        ("vacaciones/admin/server.rs:73 unarchive_leave_type", P::LeaveTypes, call!(|c| verdict(types::unarchive_leave_type(id()).await))),
        ("vacaciones/admin/server.rs:87 delete_leave_type", P::LeaveTypes, call!(|c| verdict(types::delete_leave_type(id()).await))),
        ("vacaciones/admin/server.rs:102 set_leave_type_visible", P::LeaveTypes, call!(|c| verdict(types::set_leave_type_visible(id(), true).await))),
        ("vacaciones/admin/server.rs:117 move_leave_type", P::LeaveTypes, call!(|c| verdict(types::move_leave_type(id(), true).await))),
        ("vacaciones/admin/policies/server.rs:17 admin_leave_policy", P::LeavePolicies, call!(|c| verdict(policies::admin_leave_policy().await))),
        ("vacaciones/admin/policies/server.rs:34 save_balance_policy", P::LeavePolicies, call!(|c| verdict(
            policies::save_balance_policy("x".into(), "x".into()).await))),
        ("vacaciones/admin/policies/server.rs:48 save_request_rules", P::LeavePolicies, call!(|c| verdict(
            policies::save_request_rules(Default::default()).await))),
        ("vacaciones/admin/policies/server.rs:62 save_area_quotas", P::LeavePolicies, call!(|c| verdict(
            policies::save_area_quotas(vec![Default::default()]).await))),
        ("vacaciones/admin/policies/server.rs:76 save_blocked_date", P::LeavePolicies, call!(|c| verdict(
            policies::save_blocked_date(Default::default()).await))),
        ("vacaciones/admin/policies/server.rs:90 delete_blocked_date", P::LeavePolicies, call!(|c| verdict(policies::delete_blocked_date(id()).await))),
        ("vacaciones/admin/policies/server.rs:104 save_holiday", P::LeavePolicies, call!(|c| verdict(policies::save_holiday(Default::default()).await))),
        ("vacaciones/admin/policies/server.rs:118 delete_holiday", P::LeavePolicies, call!(|c| verdict(policies::delete_holiday(id()).await))),
        ("vacaciones/admin/policies/server.rs:133 load_national_holidays", P::LeavePolicies, call!(|c| verdict(
            policies::load_national_holidays(1800).await))),
        ("vacaciones/admin/policies/server.rs:164 save_approver_rule", P::LeaveApprovers, call!(|c| verdict(
            policies::save_approver_rule(Default::default()).await))),
        ("vacaciones/admin/policies/server.rs:178 delete_approver_rule", P::LeaveApprovers, call!(|c| verdict(policies::delete_approver_rule(id()).await))),
        ("vacaciones/admin/policies/server.rs:194 save_approver_substitute", P::LeaveApprovers, call!(|c| verdict(
            policies::save_approver_substitute(Default::default()).await))),
        ("vacaciones/admin/policies/server.rs:208 delete_approver_substitute", P::LeaveApprovers, call!(|c| verdict(
            policies::delete_approver_substitute(id()).await))),
        ("vacaciones/admin/policies/server.rs:223+hours.rs:452 save_hours_bank", P::HoursBank, call!(|c| verdict(
            policies::save_hours_bank(false).await))),
        ("vacaciones/admin/policies/server.rs:242+hours.rs:403 add_hours_extra", P::HoursBank, call!(|c| verdict(
            policies::add_hours_extra(id(), "x".into(), String::new()).await))),
        ("turnos/server.rs:42 create_shift_template", P::ShiftCatalogEdit, call!(|c| verdict(shifts::create_shift_template(Default::default()).await))),
        ("turnos/server.rs:56 update_shift_template", P::ShiftCatalogEdit, call!(|c| verdict(
            shifts::update_shift_template(id(), Default::default()).await))),
        ("turnos/server.rs:71 delete_shift_template", P::ShiftCatalogEdit, call!(|c| verdict(shifts::delete_shift_template(id()).await))),
        ("turnos/server.rs:85 restore_shift_template", P::ShiftCatalogEdit, call!(|c| verdict(shifts::restore_shift_template(id()).await))),
        ("turnos/server.rs:118 create_shift_pattern", P::ShiftCatalogEdit, call!(|c| verdict(shifts::create_shift_pattern(Default::default()).await))),
        ("turnos/server.rs:133 update_shift_pattern", P::ShiftCatalogEdit, call!(|c| verdict(
            shifts::update_shift_pattern(id(), Default::default()).await))),
        ("turnos/server.rs:149 delete_shift_pattern", P::ShiftCatalogEdit, call!(|c| verdict(shifts::delete_shift_pattern(id()).await))),
        ("turnos/server.rs:163 restore_shift_pattern", P::ShiftCatalogEdit, call!(|c| verdict(shifts::restore_shift_pattern(id()).await))),
    ];
    for (site, permission, call) in functions {
        rows.push(row(site, permission, A, call));
    }
    rows
}

/// The roles screen's own functions (T8, after the inventory): the
/// console's permission.
#[rustfmt::skip]
fn roles_rows() -> Vec<Row> {
    use super::catalogue::SystemRole;
    use super::roles;
    use Expect::AdminOnly as A;

    vec![
        row("permissions/roles.rs roles_overview", P::Console, A, call!(|c| verdict(roles::roles_overview().await))),
        row("permissions/roles.rs role_people", P::Console, A, call!(|c| verdict(roles::role_people(SystemRole::Admin).await))),
        row("permissions/roles.rs admin_candidates", P::Console, A, call!(|c| verdict(roles::admin_candidates(String::new()).await))),
        row("permissions/roles.rs role_permissions", P::Console, A, call!(|c| verdict(roles::role_permissions(SystemRole::Leader).await))),
        // Administrador's permissions are fixed: nothing is saved.
        row("permissions/roles.rs save_role_permissions", P::Console, A, call!(|c| verdict(
            roles::save_role_permissions(SystemRole::Admin, Vec::new()).await))),
        row("permissions/roles.rs role_members", P::Console, A, call!(|c| verdict(roles::role_members().await))),
        row("permissions/roles.rs add_administrator", P::Console, A, call!(|c| verdict(roles::add_administrator(Uuid::new_v4()).await))),
        row("permissions/roles.rs remove_administrator", P::Console, A, call!(|c| verdict(
            roles::remove_administrator(Uuid::new_v4()).await))),
    ]
}

/// What the rows of step 2 read besides the world: a post and a news item
/// of each company addressed to an área nobody who calls belongs to.
pub(super) struct Posts {
    /// Per company: (post, news).
    pub of: std::collections::BTreeMap<Uuid, (Uuid, Uuid)>,
}

impl Posts {
    pub(super) async fn build(pool: &sqlx::PgPool, w: &World) -> Posts {
        let mut of = std::collections::BTreeMap::new();
        for (tenant, author) in [(w.a, w.admin_legajo), (w.b, w.b_admin_legajo)] {
            let area = super::tests::area(pool, tenant, "Depósito").await;
            let mut ids = Vec::new();
            for kind in ["post", "news"] {
                let id: Uuid = sqlx::query_scalar(
                    "INSERT INTO posts (tenant_id, author_id, kind, title, body, department_id) \
                     VALUES ($1, $2, $3, 'Título', 'Hola', $4) RETURNING id",
                )
                .bind(tenant)
                .bind(author)
                .bind(kind)
                .bind(area)
                .fetch_one(pool)
                .await
                .unwrap();
                ids.push(id);
            }
            of.insert(tenant, (ids[0], ids[1]));
        }
        Posts { of }
    }
}

/// The área of legajo `id`.
async fn area_of(pool: &sqlx::PgPool, id: Option<Uuid>) -> Option<Uuid> {
    let id = id?;
    sqlx::query_scalar("SELECT department_id FROM employees WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Whether the navigation of `c` leads to the page of `label` and the page
/// offers what `permission` allows (each page shows the part of each of
/// its permissions the user holds).
fn nav(c: &Ctx, label: &str, permission: P) -> Verdict {
    let entry = crate::shell::items_for(c.user.role, &c.held)
        .iter()
        .any(|item| item.label == label);
    offered(entry && c.held.has(permission))
}

/// Step 2 of the plan (L22): Colaborador's own and company-wide reads and
/// own actions, with the account without a legajo (S18).
#[rustfmt::skip]
pub(super) fn collaborator_rows(posts: &Posts) -> Vec<Row> {
    use crate::attendance::clock as clock;
    use crate::comms::{add_comment, community_departments, create_post, news_feed, toggle_reaction, wall_feed};
    use crate::control_horario::requests as corrections;
    use crate::culture as culture;
    use crate::employees::{list_departments, my_employee};
    use crate::leaves::{cancel_leave_request, create_leave_request, my_leave_requests};
    use crate::vacaciones::absences::{area_absences, area_overlaps};
    use crate::vacaciones::data::{leave_balances_in_period, my_leave_balances};
    use Verdict::{Denied as Deny, NoLegajo as NoL, Passed as Pass};
    use Expect::{AdminOnly as A, Collaborator as C};

    let of = posts.of.clone();
    let of2 = posts.of.clone();
    let beyond = move |c: &Ctx, kind: &str, seen: &[PostView]| {
        let (post, news) = of[&c.user.tenant_id];
        let id = if kind == "news" { news } else { post };
        offered(seen.iter().any(|p| p.id == id))
    };
    let beyond_news = beyond.clone();
    let mut rows = vec![
        // Usuarios and Organigrama
        row("employees.rs:93 my_employee", P::OwnProfile, C(Pass), call!(|c| verdict(my_employee().await))),
        row("employees.rs:104 list_departments", P::OrgChart, C(Pass), call!(|c| verdict(list_departments().await))),
        row("orgchart.rs:32 org_chart", P::OrgChart, C(Pass), call!(|c| verdict(crate::orgchart::org_chart().await))),
        row("orgchart.rs:120 org_chart beyond one's área", P::OrgChart, A, call!(|c| {
            let mine = area_of(&c.pool, c.user.employee_id).await;
            match crate::orgchart::org_chart().await {
                Ok((forest, _)) => {
                    let mut stack: Vec<&crate::orgchart::OrgNode> = forest.iter().collect();
                    let mut beyond = false;
                    while let Some(node) = stack.pop() {
                        beyond |= node.department_id != mine;
                        stack.extend(node.children.iter());
                    }
                    offered(beyond)
                }
                Err(_) => Verdict::Denied,
            }
        })),
        // Vacaciones: one's own
        row("leaves.rs:197 my_leave_requests", P::LeaveRequestOwn, C(NoL), call!(|c| verdict(my_leave_requests().await))),
        row("leaves.rs:214 create_leave_request", P::LeaveRequestOwn, C(NoL), call!(|c| verdict(
            create_leave_request(Default::default()).await))),
        row("leaves.rs:267 cancel_leave_request", P::LeaveRequestOwn, C(Pass), call!(|c| verdict(cancel_leave_request(nobody()).await))),
        row("vacaciones/data.rs:114 my_leave_balances", P::LeaveRequestOwn, C(NoL), call!(|c| verdict(my_leave_balances().await))),
        row("vacaciones/data.rs:137 leave_balances_in_period (own)", P::LeaveRequestOwn, C(NoL), call!(|c| verdict(
            leave_balances_in_period(String::new(), "2026".into()).await))),
        row("vacaciones/quota.rs:48 area_quota (own)", P::LeaveRequestOwn, C(Pass), call!(|c| verdict(
            crate::vacaciones::quota::area_quota("2026-05-04".into(), "2026-05-05".into(), String::new()).await))),
        row("vacaciones/absences.rs:223 area_absences", P::LeaveArea, C(Pass), call!(|c| verdict(area_absences(String::new()).await))),
        row("vacaciones/absences.rs:245 area_overlaps", P::LeaveArea, C(Pass), call!(|c| verdict(
            area_overlaps("2026-05-04".into(), "2026-05-05".into(), String::new()).await))),
        // Asistencia: Reloj and one's own corrections
        row("attendance/clock.rs:402 clock_state", P::Clock, C(NoL), call!(|c| verdict(clock::clock_state().await))),
        row("attendance/clock.rs:418 start_shift", P::Clock, C(NoL), call!(|c| verdict(clock::start_shift().await))),
        row("attendance/clock.rs:433 pause_shift", P::Clock, C(NoL), call!(|c| verdict(clock::pause_shift().await))),
        row("attendance/clock.rs:448 resume_shift", P::Clock, C(NoL), call!(|c| verdict(clock::resume_shift().await))),
        row("attendance/clock.rs:463 stop_shift", P::Clock, C(NoL), call!(|c| verdict(clock::stop_shift().await))),
        row("attendance/clock.rs:479 attendance_month", P::ClockHistory, C(NoL), call!(|c| verdict(clock::attendance_month(String::new()).await))),
        // One's own day without a reason: refused for the reason, past the
        // guard (a request of someone else is the permission error too).
        row("control_horario/requests.rs:222 ask_correction", P::TimeControlAsk, C(NoL), call!(|c| verdict(
            corrections::ask_correction(crate::control_horario::corrections::CorrectionInput {
                day: crate::control_horario::corrections::DayRef {
                    employee: c.user.employee_id.map(|id| id.to_string()).unwrap_or_default(),
                    date: "2026-03-02".into(),
                },
                ..Default::default()
            })
            .await))),
        // One's own request, already cancelled: refused for that, past the
        // guard (anybody else's, or an unknown one, is the permission error
        // too). Without a legajo there is none: that error, as before.
        row("control_horario/requests.rs:237 cancel_request", P::TimeControlAsk, C(Deny), call!(|c| {
            let id = match c.user.employee_id {
                Some(legajo) => sqlx::query_scalar::<_, Uuid>(
                    "INSERT INTO attendance_requests (tenant_id, employee_id, day, reason, \
                         requested_by, created_at, status, decided_by, decided_at) \
                     VALUES ($1, $2, '2026-03-02', 'Motivo', $3, now(), 'cancelled', $3, now()) \
                     RETURNING id",
                )
                .bind(c.user.tenant_id)
                .bind(legajo)
                .bind(c.user.id)
                .fetch_one(&c.pool)
                .await
                .unwrap()
                .to_string(),
                None => nobody(),
            };
            verdict(corrections::cancel_request(id).await)
        })),
        row("control_horario/requests.rs:250 my_requests", P::TimeControlAsk, C(NoL), call!(|c| verdict(corrections::my_requests().await))),
        row("control_horario/requests.rs:263 my_day", P::TimeControlAsk, C(NoL), call!(|c| verdict(corrections::my_day("2026-03-02".into()).await))),
        // Asistencia: one's own published schedule
        row("turnos/assignment.rs:236 schedule_week", P::ScheduleOwn, C(Pass), call!(|c| {
            let week = verdict(crate::turnos::assignment::schedule_week(String::new()).await);
            let month = verdict(crate::turnos::assignment::schedule_month(String::new()).await);
            assert_eq!(week, month, "the week and the month decide alike");
            week
        })),
        // Comunicación
        row("comms.rs:54 wall_feed", P::WallView, C(Pass), call!(|c| verdict(wall_feed().await))),
        row("comms.rs:216 wall_feed beyond one's área", P::WallView, A, Box::new(move |c: Ctx| {
            let beyond = beyond.clone();
            Box::pin(async move {
                match wall_feed().await {
                    Ok(seen) => beyond(&c, "post", &seen),
                    Err(_) => Verdict::Denied,
                }
            }) as Pin<Box<dyn Future<Output = Verdict>>>
        })),
        row("comms.rs:66 news_feed", P::NewsView, C(Pass), call!(|c| verdict(news_feed().await))),
        row("comms.rs:216 news_feed beyond one's área", P::NewsView, A, Box::new(move |c: Ctx| {
            let beyond = beyond_news.clone();
            Box::pin(async move {
                match news_feed().await {
                    Ok(seen) => beyond(&c, "news", &seen),
                    Err(_) => Verdict::Denied,
                }
            }) as Pin<Box<dyn Future<Output = Verdict>>>
        })),
        row("comms.rs:77 community_departments", P::WallPost, C(Pass), call!(|c| verdict(community_departments().await))),
        row("muro/data.rs:47 audience_reach", P::WallPost, C(Pass), call!(|c| verdict(crate::muro::data::audience_reach(None).await))),
        row("comms.rs:96 create_post (post)", P::WallPost, C(NoL), call!(|c| verdict(
            create_post("post".into(), String::new(), None, None, None).await))),
        row("comms.rs:125 toggle_reaction", P::WallReact, C(NoL), call!(|c| verdict(toggle_reaction(nobody()).await))),
        row("comms.rs:140 add_comment", P::WallReact, C(NoL), call!(|c| verdict(add_comment(nobody(), String::new()).await))),
        row("comms.rs:490 reacting beyond one's área", P::WallReact, A, Box::new(move |c: Ctx| {
            let (post, _) = of2[&c.user.tenant_id];
            Box::pin(async move {
                let reacted = toggle_reaction(post.to_string()).await.is_ok();
                if reacted {
                    toggle_reaction(post.to_string()).await.unwrap();
                }
                offered(reacted)
            }) as Pin<Box<dyn Future<Output = Verdict>>>
        })),
        // Reconocimientos y celebraciones
        row("culture.rs:78 company_values", P::RecognitionsView, C(Pass), call!(|c| verdict(culture::company_values().await))),
        row("culture.rs:90 recognitions_feed", P::RecognitionsView, C(Pass), call!(|c| verdict(culture::recognitions_feed().await))),
        row("culture.rs:101 recognizable_employees", P::Recognize, C(NoL), call!(|c| verdict(culture::recognizable_employees().await))),
        row("culture.rs:118 create_recognition", P::Recognize, C(Pass), call!(|c| verdict(
            culture::create_recognition(nobody(), nobody(), String::new(), "x".into()).await))),
        row("culture.rs:139 my_points", P::Redeem, C(NoL), call!(|c| verdict(culture::my_points().await))),
        row("culture.rs:154 request_redemption", P::Redeem, C(Pass), call!(|c| verdict(
            culture::request_redemption("x".into(), String::new()).await))),
        row("culture.rs:169 my_redemptions", P::Redeem, C(NoL), call!(|c| verdict(culture::my_redemptions().await))),
        row("culture.rs:214 upcoming_celebrations", P::Celebrations, C(Pass), call!(|c| verdict(culture::upcoming_celebrations().await))),
    ];
    // The navigation (and the part of each page) of each permission.
    for (site, label, permission, no_legajo) in [
        ("shell/nav.rs Muro", "Muro", P::WallView, Pass),
        ("shell/nav.rs Noticias", "Noticias", P::NewsView, Pass),
        ("shell/nav.rs Reconocimientos", "Reconocimientos", P::RecognitionsView, Pass),
        ("shell/nav.rs Celebraciones", "Celebraciones", P::Celebrations, Pass),
        ("shell/nav.rs Canjes", "Canjes", P::Redeem, Deny),
        ("shell/nav.rs Vacaciones", "Vacaciones", P::LeaveRequestOwn, Deny),
        ("shell/nav.rs Asistencia", "Asistencia", P::Clock, Deny),
        ("shell/nav.rs Turnos", "Turnos", P::ScheduleOwn, Deny),
        ("shell/nav.rs Mi legajo", "Mi legajo", P::OwnProfile, Pass),
        ("shell/nav.rs Organigrama", "Organigrama", P::OrgChart, Pass),
    ] {
        rows.push(row(site, permission, C(no_legajo), call!(|c| nav(&c, label, permission))));
    }
    rows
}

/// Every characterized row of the inventory of `super` (the step 2 rows
/// with an empty fixture: only their sites and permissions are read).
pub(super) fn characterized() -> Vec<Row> {
    let mut rows = console_rows();
    rows.extend(collaborator_rows(&Posts {
        of: Default::default(),
    }));
    rows
}

/// Everyone who calls: the seven users of the world and an account of
/// company A without a legajo (stored `'employee'`).
pub(super) async fn callers(pool: &sqlx::PgPool, w: &World) -> Vec<(Who, AuthUser, String)> {
    let mut all: Vec<(Who, AuthUser, String)> = Situation::ALL
        .into_iter()
        .map(|situation| {
            let who = w.get(situation);
            (Who::In(situation), who.user.clone(), who.token.clone())
        })
        .collect();
    let (user, token) = account(pool, w.a, "sin-legajo@a.dev", "employee", None).await;
    all.push((Who::NoLegajo, user, token));
    all
}

/// The verdict of every row for every caller, against what it expects.
async fn check(pool: &sqlx::PgPool, rows: &[Row], callers: &[(Who, AuthUser, String)]) {
    let rows: Vec<&Row> = rows.iter().collect();
    check_by(pool, &rows, callers, |row, who| row.expect.of(who)).await;
}

/// The verdict of every row for every caller, against `expected`.
async fn check_by(
    pool: &sqlx::PgPool,
    rows: &[&Row],
    callers: &[(Who, AuthUser, String)],
    expected: impl Fn(&Row, Who) -> Verdict,
) {
    let mut wrong = Vec::new();
    for (who, user, token) in callers {
        let held = match in_session(pool, token, crate::shell::panel_session).await {
            Ok(Some((_, _, held))) => held,
            other => panic!("{who:?}: no panel session: {other:?}"),
        };
        let ctx = Ctx {
            pool: pool.clone(),
            user: user.clone(),
            held,
        };
        for row in rows {
            let got = in_session(pool, token, || (row.call)(ctx.clone())).await;
            let expected = expected(row, *who);
            if got != expected {
                wrong.push(format!(
                    "{who:?} · {} ({}): got {got:?}, expected {expected:?}",
                    row.site,
                    row.permission.key()
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[sqlx::test]
async fn the_console_guards_answer_administrador_only(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    let callers = callers(&pool, &w).await;
    check(&pool, &console_rows(), &callers).await;
    check(&pool, &roles_rows(), &callers).await;
}

#[sqlx::test]
async fn the_collaborator_guards_answer_as_before(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    let posts = Posts::build(&pool, &w).await;
    let callers = callers(&pool, &w).await;
    check(&pool, &collaborator_rows(&posts), &callers).await;
}

/// What `who` gets from `row` while Colaborador of company A does not hold
/// `revoked`: refused, unless Administrador (who holds everything), of the
/// other company, a stored leader reading the team's schedule (step 3), or
/// an account without a legajo on a permission of one's own (it has no
/// legajo to use it on and gets the same answer as before).
fn while_revoked(row: &Row, who: Who, revoked: P) -> Verdict {
    let unaffected = match who {
        Who::In(Situation::Admin | Situation::OtherAdmin | Situation::OtherLeader) => true,
        Who::In(Situation::Leader | Situation::StoredLeaderWithoutReports) => {
            revoked == P::ScheduleOwn && row.site.starts_with("turnos/")
        }
        Who::In(_) => false,
        Who::NoLegajo => !revoked.info().general,
    };
    if unaffected {
        row.expect.of(who)
    } else {
        Verdict::Denied
    }
}

/// Saves Colaborador's permissions of company A as the roles screen does.
async fn save_collaborator(pool: &sqlx::PgPool, admin: &AuthUser, granted: &[P]) {
    let keys: Vec<String> = granted.iter().map(|g| P::key(*g).to_owned()).collect();
    super::roles::ssr::save(
        pool,
        admin,
        super::catalogue::SystemRole::Collaborator,
        &keys,
    )
    .await
    .unwrap();
}

/// Rule 7 of T9: revoking a Colaborador permission in the roles screen
/// refuses every guard of it and hides its navigation and its part of the
/// page (the screens read what the shell brings); granting it back
/// restores both. The permission Colaborador always holds cannot be
/// revoked.
#[sqlx::test]
async fn a_revoked_collaborator_permission_is_refused_until_granted_back(pool: sqlx::PgPool) {
    use super::catalogue::SystemRole;

    let w = World::build(&pool).await;
    let posts = Posts::build(&pool, &w).await;
    let callers = callers(&pool, &w).await;
    let admin = w.get(Situation::Admin).user.clone();
    let rows = collaborator_rows(&posts);
    let defaults: Vec<P> = P::all()
        .filter(|g| g.default_for(SystemRole::Collaborator))
        .collect();
    for revoked in defaults
        .iter()
        .copied()
        .filter(|g| g.info().locked.is_none())
    {
        let mine: Vec<&Row> = rows
            .iter()
            .filter(|row| row.permission == revoked)
            .collect();
        assert!(!mine.is_empty(), "{}: no guard", P::key(revoked));
        let rest: Vec<P> = defaults.iter().copied().filter(|g| *g != revoked).collect();
        save_collaborator(&pool, &admin, &rest).await;
        check_by(&pool, &mine, &callers, |row, who| {
            while_revoked(row, who, revoked)
        })
        .await;
        save_collaborator(&pool, &admin, &defaults).await;
        check_by(&pool, &mine, &callers, |row, who| row.expect.of(who)).await;
    }
    // The floor: the legajo is never revoked, and its page stays.
    let locked: Vec<P> = defaults
        .iter()
        .copied()
        .filter(|g| g.info().locked.is_some())
        .collect();
    assert_eq!(locked, [P::OwnProfile]);
    let without: Vec<String> = defaults
        .iter()
        .filter(|g| **g != P::OwnProfile)
        .map(|g| P::key(*g).to_owned())
        .collect();
    let refused = super::roles::ssr::save(&pool, &admin, SystemRole::Collaborator, &without).await;
    assert_eq!(
        super::tests::refusal(refused),
        super::roles::locked_refusal(P::OwnProfile)
    );
    let mine: Vec<&Row> = rows
        .iter()
        .filter(|row| row.permission == P::OwnProfile)
        .collect();
    check_by(&pool, &mine, &callers, |row, who| row.expect.of(who)).await;
}

/// Naming one's own legajo id is asking for oneself, not for someone else:
/// it never skips the permission of the action, and with the permission
/// revoked it is refused (R1-001 of the review of 898c35d).
#[sqlx::test]
async fn an_own_id_does_not_skip_the_permission(pool: sqlx::PgPool) {
    use super::catalogue::SystemRole;
    use crate::vacaciones::leave_balances_in_period;

    let w = World::build(&pool).await;
    let admin = w.get(Situation::Admin).user.clone();
    let defaults: Vec<P> = P::all()
        .filter(|g| g.default_for(SystemRole::Collaborator))
        .collect();
    let own_id = |situation: Situation| {
        w.get(situation)
            .user
            .employee_id
            .expect("the situation has a legajo")
            .to_string()
    };
    let situations = [
        Situation::Leader,
        Situation::EmployeeWithReports,
        Situation::Plain,
    ];

    // Granted: an explicit own id answers like the empty one (it is the
    // requester, not someone else) for both reads of one's own.
    for situation in situations {
        let who = w.get(situation);
        let own = own_id(situation);
        let quota = in_session(&pool, &who.token, || {
            crate::vacaciones::quota::area_quota(
                "2026-05-04".into(),
                "2026-05-05".into(),
                own.clone(),
            )
        })
        .await;
        assert_eq!(
            verdict(quota),
            Verdict::Passed,
            "{situation:?}: own id is oneself in area_quota"
        );
        let balances = in_session(&pool, &who.token, || {
            leave_balances_in_period(own.clone(), "2026".into())
        })
        .await;
        assert_eq!(
            verdict(balances),
            Verdict::Passed,
            "{situation:?}: own id is oneself in leave_balances_in_period"
        );
    }

    // Revoked: naming one's own id is refused like the empty one, never
    // let through to the target logic.
    let rest: Vec<P> = defaults
        .iter()
        .copied()
        .filter(|g| *g != P::LeaveRequestOwn)
        .collect();
    save_collaborator(&pool, &admin, &rest).await;
    for situation in situations {
        let who = w.get(situation);
        let own = own_id(situation);
        let quota = in_session(&pool, &who.token, || {
            crate::vacaciones::quota::area_quota(
                "2026-05-04".into(),
                "2026-05-05".into(),
                own.clone(),
            )
        })
        .await;
        assert_eq!(
            verdict(quota),
            Verdict::Denied,
            "{situation:?}: revoked area_quota with own id"
        );
        let balances = in_session(&pool, &who.token, || {
            leave_balances_in_period(own.clone(), "2026".into())
        })
        .await;
        assert_eq!(
            verdict(balances),
            Verdict::Denied,
            "{situation:?}: revoked leave_balances_in_period with own id"
        );
    }
    save_collaborator(&pool, &admin, &defaults).await;

    // The other own target that takes a named id (área overlaps) also keeps
    // its permission: revoked, naming one's own id is refused.
    let rest: Vec<P> = defaults
        .iter()
        .copied()
        .filter(|g| *g != P::LeaveArea)
        .collect();
    save_collaborator(&pool, &admin, &rest).await;
    for situation in situations {
        let who = w.get(situation);
        let own = own_id(situation);
        let overlaps = in_session(&pool, &who.token, || {
            crate::vacaciones::absences::area_overlaps(
                "2026-05-04".into(),
                "2026-05-05".into(),
                own.clone(),
            )
        })
        .await;
        assert_eq!(
            verdict(overlaps),
            Verdict::Denied,
            "{situation:?}: revoked area_overlaps with own id"
        );
    }
    save_collaborator(&pool, &admin, &defaults).await;
}

/// No row of the inventory silently disappears: each one is compared with
/// today's guard or characterized here, never both.
#[test]
fn every_inventory_row_is_compared_or_characterized() {
    use std::collections::BTreeSet;

    let compared: Vec<&str> = super::equivalence_tests::inventory()
        .iter()
        .map(|row| row.site)
        .collect();
    let characterized: Vec<&str> = characterized().iter().map(|row| row.site).collect();
    let all: BTreeSet<&str> = compared.iter().chain(&characterized).copied().collect();
    assert_eq!(
        all.len(),
        compared.len() + characterized.len(),
        "a row is in both"
    );
    assert_eq!(
        (compared.len(), characterized.len()),
        (super::equivalence_tests::COMPARED, CHARACTERIZED),
        "the reconciliation of the 171 rows changed"
    );
    assert_eq!(compared.len() + characterized.len(), 171);
}

/// The rows characterized here (the rest of the 171 are compared): 64 of
/// step 1, 51 of step 2.
const CHARACTERIZED: usize = 115;
