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
}

impl Expect {
    fn of(self, who: Who) -> Verdict {
        match self {
            Expect::AdminOnly => offered(matches!(
                who,
                Who::In(Situation::Admin) | Who::In(Situation::OtherAdmin)
            )),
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

/// Every characterized row of the inventory of `super`.
pub(super) fn characterized() -> Vec<Row> {
    console_rows()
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
            let expected = row.expect.of(*who);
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

/// The rows characterized here (the rest of the 171 are compared).
const CHARACTERIZED: usize = 64;
