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
//! The Líder rows (steps 3 to 5) act over people: their verdict is the one
//! over the caller's direct report ([`Targets::report`]; who has none gets
//! somebody else's report), and the same call must refuse what lies
//! beyond the caller's scope — somebody of the company who is not their
//! report, a set mixing both, another company's legajo and, where the site
//! says so, oneself ([`over_team`]); reaching any of those is
//! [`Verdict::Beyond`], which no row expects.
//!
//! Every row of the inventory is characterized here, or explicitly
//! excluded as no permission's ([`every_inventory_row_is_characterized_or_excluded`]).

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
    /// Reached somebody beyond the caller's scope ([`over_team`]).
    Beyond,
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

/// The verdict of a call over people as an authority check: let through,
/// or refused for any reason (another company's legajo is refused as not
/// found, which is a refusal too).
pub(super) fn strict<T>(result: Result<T, ServerFnError>) -> Verdict {
    if result.is_ok() {
        Verdict::Passed
    } else {
        Verdict::Denied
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

/// The legajos a call over people is tried on, for one caller.
#[derive(Clone, Copy, Debug)]
pub(super) struct Targets {
    /// The caller's active direct report; for who has none, somebody
    /// else's report (never the caller).
    pub report: Uuid,
    /// Somebody of the caller's company who is neither their report nor
    /// themselves.
    pub stranger: Uuid,
    /// A legajo of the other company.
    pub foreign: Uuid,
}

/// What a call gets to work with.
#[derive(Clone)]
pub(super) struct Ctx {
    pub pool: sqlx::PgPool,
    pub user: AuthUser,
    /// What the shell brings for the user (`panel_session`).
    pub held: Held,
    pub targets: Targets,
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
    /// Administrador, and whoever has an active direct report (Líder),
    /// over that report: (a) the stored leader without reports is refused,
    /// (b) the stored employee with one passes.
    Leader,
}

impl Expect {
    pub(super) fn of(self, who: Who) -> Verdict {
        match self {
            Expect::AdminOnly => offered(matches!(
                who,
                Who::In(Situation::Admin) | Who::In(Situation::OtherAdmin)
            )),
            Expect::Leader => offered(matches!(
                who,
                Who::In(
                    Situation::Admin
                        | Situation::OtherAdmin
                        | Situation::Leader
                        | Situation::EmployeeWithReports
                        | Situation::OtherLeader
                )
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

/// Whether a call over people may name oneself.
#[derive(Clone, Copy, Debug)]
pub(super) enum Oneself {
    /// Never, not even Administrador (one's own request).
    Never,
    /// Only Administrador, who reaches the whole company.
    AdminOnly,
    /// Anyone who reaches the rest (one's own row of a list).
    Anyone,
}

/// A call over the legajos it is given.
pub(super) type Over = Box<dyn Fn(Vec<Uuid>) -> Pin<Box<dyn Future<Output = Verdict>>>>;

/// The verdict of `reached` over the caller's report, once the same call
/// refused what lies beyond the caller's scope: another company's legajo,
/// and for anyone but Administrador somebody who is not their report and
/// (when `sets`) a set mixing both; oneself as `oneself` says. Reaching any
/// of those is [`Verdict::Beyond`].
pub(super) async fn over_team(c: &Ctx, oneself: Oneself, sets: bool, reached: Over) -> Verdict {
    let t = c.targets;
    let admin = c.user.role == crate::auth::Role::Admin;
    let main = reached(vec![t.report]).await;
    let mut beyond = Vec::new();
    if reached(vec![t.foreign]).await == Verdict::Passed {
        beyond.push("another company");
    }
    if !admin {
        if reached(vec![t.stranger]).await == Verdict::Passed {
            beyond.push("not their report");
        }
        if sets && reached(vec![t.report, t.stranger]).await == Verdict::Passed {
            beyond.push("a mixed set");
        }
    }
    if let Some(me) = c.user.employee_id {
        let allowed = match oneself {
            Oneself::Never => false,
            Oneself::AdminOnly => admin,
            Oneself::Anyone => true,
        };
        if !allowed && reached(vec![me]).await == Verdict::Passed {
            beyond.push("oneself");
        }
    }
    if beyond.is_empty() {
        main
    } else {
        eprintln!("{:?} reached {beyond:?}", c.user.email);
        Verdict::Beyond
    }
}

/// [`over_team`] of a call: `over!(c, oneself, sets, |c, ids| body)`.
macro_rules! over {
    ($c:ident, $oneself:expr, $sets:expr, |$c2:ident, $ids:ident| $body:expr) => {{
        let c2 = $c.clone();
        over_team(
            &$c,
            $oneself,
            $sets,
            Box::new(move |$ids: Vec<Uuid>| {
                let $c2 = c2.clone();
                Box::pin(async move {
                    #[allow(unused_variables)]
                    let $c2 = $c2;
                    $body
                }) as Pin<Box<dyn Future<Output = Verdict>>>
            }),
        )
        .await
    }};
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
    use crate::segments::{self, AxisKey, ValueKey, Visibility};
    use crate::settings::{load_settings, save_settings, SettingsInput};
    use crate::turnos::server as shifts;
    use crate::vacaciones::admin::policies::server as policies;
    use crate::vacaciones::admin::server as types;
    use crate::vacaciones::admin::sheets::{server as sheets, types::SheetKind};
    use Expect::AdminOnly as A;

    let now = Utc.with_ymd_and_hms(2026, 3, 4, 15, 0, 0).unwrap();
    // An axis and a value of nobody.
    let axis = || AxisKey::Custom(Uuid::new_v4());
    let value = move || ValueKey { axis: axis(), id: Uuid::new_v4() };
    let mut rows = vec![
        // Usuarios
        row("employees.rs:82 list_employees", P::UsersView, A, call!(|c| verdict(list_employees().await))),
        row("employees.rs:223+401 employee_form", P::UsersEdit, A, call!(|c| verdict(employee_form(None).await))),
        row("employees.rs:243 save_employee", P::UsersEdit, A, call!(|c| verdict(
            save_employee(None, EmployeeInput::default(), SentField::default(), SentField::default(), SentField::default()).await))),
        row("employees.rs:265+817 deactivate_employee", P::UsersDeactivate, A, call!(|c| verdict(deactivate_employee(nobody()).await))),
        row("employees.rs:283+882 reactivate_employee", P::UsersDeactivate, A, call!(|c| verdict(reactivate_employee(nobody()).await))),
        row("employees.rs:301+719 future_leave_to_cancel", P::UsersDeactivate, A, call!(|c| verdict(future_leave_to_cancel(nobody()).await))),
        row("employees/users.rs:444+685 list_users", P::UsersView, A, call!(|c| verdict(list_users(UsersInput::default(), None).await))),
        row("employees/users.rs:459 user_filters", P::UsersView, A, call!(|c| verdict(crate::employees::users::user_filters().await))),
        row("employees/users.rs:826+685 users CSV (role == Admin)", P::UsersExport, A, call!(|c| verdict(
            export_at(&c.pool, &c.user, &UsersInput::default(), now).await))),
        // Segmentación (T3 of `odd/tasks/segmentacion.md`)
        row("segments.rs list_axes", P::Segmentation, A, call!(|c| verdict(segments::list_axes().await))),
        row("segments.rs create_axis", P::Segmentation, A, call!(|c| verdict(segments::create_axis(String::new(), Visibility::Everyone).await))),
        row("segments.rs update_axis", P::Segmentation, A, call!(|c| verdict(segments::update_axis(axis(), "X".into(), Visibility::Everyone).await))),
        row("segments.rs delete_axis", P::Segmentation, A, call!(|c| verdict(segments::delete_axis(axis()).await))),
        row("segments.rs create_value", P::Segmentation, A, call!(|c| verdict(segments::create_value(axis(), "X".into()).await))),
        row("segments.rs rename_value", P::Segmentation, A, call!(|c| verdict(segments::rename_value(value(), "X".into()).await))),
        row("segments.rs archive_value", P::Segmentation, A, call!(|c| verdict(segments::archive_value(value(), true).await))),
        row("segments.rs delete_value", P::Segmentation, A, call!(|c| verdict(segments::delete_value(value()).await))),
        row("segments.rs assign_person", P::Segmentation, A, call!(|c| verdict(segments::assign_person(value(), Uuid::new_v4(), None).await))),
        row("segments.rs remove_person", P::Segmentation, A, call!(|c| verdict(segments::remove_person(value(), Uuid::new_v4()).await))),
        row("segments.rs value_candidates", P::Segmentation, A, call!(|c| verdict(segments::value_candidates(value(), "x".into()).await))),
        row("segments/audience.rs reached_people", P::Segmentation, A, call!(|c| verdict(
            segments::audience::reached_people(Default::default(), None).await))),
        row("segments.rs person_axes", P::Segmentation, A, call!(|c| verdict(segments::person_axes(Uuid::new_v4()).await))),
        row("segments.rs value_people", P::Segmentation, A, call!(|c| verdict(segments::value_people(value(), String::new(), None).await))),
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
        // Somebody else's, which everybody of the company reads.
        row("comms.rs delete_post (somebody else's)", P::WallModerate, A, call!(|c| {
            let post: Uuid = sqlx::query_scalar(
                "INSERT INTO posts (tenant_id, author_id, body) \
                 SELECT tenant_id, id, 'Hola' FROM employees \
                 WHERE tenant_id = $1 AND id IS DISTINCT FROM $2 LIMIT 1 RETURNING id",
            )
            .bind(c.user.tenant_id)
            .bind(c.user.employee_id)
            .fetch_one(&c.pool)
            .await
            .unwrap();
            strict(crate::comms::delete_post(post.to_string()).await)
        })),
        row("shell/nav.rs ADMIN_NAV Segmentación", P::Segmentation, A, call!(|c| offered(
            ShellKind::Admin.items_for(c.user.role, &c.held).iter().any(|item| item.label == "Segmentación")))),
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
                    "WITH a AS (INSERT INTO audiences (tenant_id) VALUES ($1) RETURNING id), \
                          v AS (INSERT INTO audience_values \
                                    (tenant_id, audience_id, department_id) \
                                SELECT $1, id, $4 FROM a) \
                     INSERT INTO posts (tenant_id, author_id, kind, title, body, audience_id) \
                     SELECT $1, $2, $3, 'Título', 'Hola', id FROM a RETURNING id",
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
    use crate::comms::{add_comment, create_post, news_feed, toggle_reaction, wall_feed};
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
        row("people.rs list_people", P::Directory, C(Pass), call!(|c| verdict(crate::people::list_people(
            crate::people::PeopleInput { search: String::new(), sort_slug: "nombre".into() }, None).await))),
        row("segments.rs public_segments", P::Directory, C(Pass), call!(|c| verdict(crate::segments::public_segments(nobody()).await))),
        // T4 of `odd/tasks/personas.md` (S5): the reach is the company for
        // every holder; before, Administrador only (`A`).
        row("orgchart.rs:120 org_chart beyond one's área", P::OrgChart, C(Pass), call!(|c| {
            let mine = area_of(&c.pool, c.user.employee_id).await;
            match crate::orgchart::org_chart().await {
                Ok(chart) => {
                    let mut stack: Vec<&crate::orgchart::OrgNode> = chart.tree.iter().collect();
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
        row("comms.rs:54 wall_feed", P::WallView, C(Pass), call!(|c| verdict(wall_feed(None).await))),
        row("comms.rs:216 wall_feed beyond one's área", P::WallView, A, Box::new(move |c: Ctx| {
            let beyond = beyond.clone();
            Box::pin(async move {
                match wall_feed(None).await {
                    Ok(seen) => beyond(&c, "post", &seen.rows),
                    Err(_) => Verdict::Denied,
                }
            }) as Pin<Box<dyn Future<Output = Verdict>>>
        })),
        row("comms.rs:66 news_feed", P::NewsView, C(Pass), call!(|c| verdict(news_feed(None).await))),
        row("comms.rs:216 news_feed beyond one's área", P::NewsView, A, Box::new(move |c: Ctx| {
            let beyond = beyond_news.clone();
            Box::pin(async move {
                match news_feed(None).await {
                    Ok(seen) => beyond(&c, "news", &seen.rows),
                    Err(_) => Verdict::Denied,
                }
            }) as Pin<Box<dyn Future<Output = Verdict>>>
        })),
        row("segments/audience.rs audience_options", P::WallPost, C(Pass), call!(|c| verdict(
            crate::segments::audience::audience_options().await))),
        row("segments/audience.rs audience_reach", P::WallPost, C(Pass), call!(|c| verdict(
            crate::segments::audience::audience_reach(Default::default()).await))),
        row("comms.rs:96 create_post (post)", P::WallPost, C(NoL), call!(|c| verdict(
            create_post("post".into(), String::new(), None, None, None, None, None, None).await))),
        row("comms.rs:125 toggle_reaction", P::WallReact, C(NoL), call!(|c| verdict(toggle_reaction(nobody(), "like".into()).await))),
        row("comms.rs:140 add_comment", P::WallReact, C(NoL), call!(|c| verdict(add_comment(nobody(), String::new(), None).await))),
        row("comms.rs:490 reacting beyond one's área", P::WallReact, A, Box::new(move |c: Ctx| {
            let (post, _) = of2[&c.user.tenant_id];
            Box::pin(async move {
                let reacted = toggle_reaction(post.to_string(), "like".into()).await.is_ok();
                if reacted {
                    toggle_reaction(post.to_string(), "like".into()).await.unwrap();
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
        ("shell/nav.rs Directorio", "Directorio", P::Directory, Pass),
        ("shell/nav.rs Mi legajo", "Mi legajo", P::OwnProfile, Pass),
        ("shell/nav.rs Organigrama", "Organigrama", P::OrgChart, Pass),
    ] {
        rows.push(row(site, permission, C(no_legajo), call!(|c| nav(&c, label, permission))));
    }
    rows
}

/// The published schedule rule of `legajo` (a rest day), created the
/// first time it is asked for: what the schedule's per-rule calls name.
/// Publishing or discarding a rule without a pending change changes
/// nothing, so every caller finds the world as built.
async fn published_rule(pool: &sqlx::PgPool, legajo: Uuid) -> Uuid {
    let existing: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM shift_entry_rules WHERE employee_id = $1 AND published_at IS NOT NULL",
    )
    .bind(legajo)
    .fetch_optional(pool)
    .await
    .unwrap();
    if let Some(id) = existing {
        return id;
    }
    sqlx::query_scalar(
        "INSERT INTO shift_entry_rules \
             (tenant_id, employee_id, start_date, kind, frequency, published_at) \
         SELECT tenant_id, id, '2026-03-02', 'rest', 'once', now() FROM employees \
         WHERE id = $1 RETURNING id",
    )
    .bind(legajo)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Step 3 of the plan (L22): the schedule's Líder guards (and what was
/// left of the repository's). With the default grants they answer
/// Administrador and whoever has an active direct report, over that
/// report: (a) and (b) of `super` are the rows' verdicts for the stored
/// leader without reports and the stored employee with one.
#[rustfmt::skip]
pub(super) fn turnos_rows() -> Vec<Row> {
    use crate::permissions::ssr::{reaches, resolve};
    use crate::turnos::assignment::{self as schedule, ssr::View};
    use crate::turnos::copy::{self, DuplicateInput};
    use crate::turnos::grid::Viewer;
    use crate::turnos::schedule::ScheduleEdit;
    use crate::turnos::server as shifts;
    use Expect::{AdminOnly as A, Leader as L};

    let strings = |ids: &[Uuid]| ids.iter().map(Uuid::to_string).collect::<Vec<_>>();
    let duplicate = move |ids: &[Uuid]| DuplicateInput {
        employee_ids: strings(ids),
        period: copy::WEEK.into(),
        from: "2026-03-02".into(),
        to: "2026-03-09".into(),
    };
    let mut rows = vec![
        row("turnos/assignment.rs:48 assign_shift_entries", P::ScheduleAssign, L, call!(|c| verdict(
            schedule::assign_shift_entries(Default::default()).await))),
        // The rule every write asks, over the ids a client sends: the
        // schedule's own check answers what `reaches` answers.
        row("turnos/assignment.rs:335 confirm_writes", P::ScheduleAssign, L, call!(|c| over!(c, Oneself::AdminOnly, true, |c, ids| {
            let grants = resolve(&c.pool, &c.user).await.unwrap();
            let mut conn = c.pool.acquire().await.unwrap();
            let confirmed = strict(View::over(&grants, P::ScheduleAssign)
                .confirm_writes(&mut conn, c.user.tenant_id, &ids)
                .await);
            let reached = reaches(&mut conn, &grants, P::ScheduleAssign, &ids).await.unwrap();
            if offered(reached) == confirmed { confirmed } else { Verdict::Beyond }
        }))),
        row("turnos/copy.rs:78 paste_schedule", P::ScheduleAssign, L, call!(|c| verdict(
            copy::paste_schedule(Default::default()).await))),
        row("turnos/copy.rs:94 preview_duplicate", P::ScheduleAssign, L, call!(|c| verdict(
            copy::preview_duplicate(Default::default()).await))),
        row("turnos/copy.rs:110 duplicate_schedule", P::ScheduleAssign, L, call!(|c| verdict(
            copy::duplicate_schedule(Default::default()).await))),
        // The preview writes nothing: it rolls its transaction back.
        row("turnos/copy.rs:246 confirm_writes of a copy", P::ScheduleAssign, L, call!(|c| over!(c, Oneself::AdminOnly, true, |c, ids| {
            strict(copy::preview_duplicate(duplicate(&ids)).await)
        }))),
        // Nothing is pending in the world: publishing publishes nothing.
        row("turnos/assignment.rs:181 publish_schedule", P::SchedulePublish, L, call!(|c| verdict(
            schedule::publish_schedule().await))),
        row("turnos/assignment.rs:198 publish_schedule_change", P::SchedulePublish, L, call!(|c| over!(c, Oneself::AdminOnly, false, |c, ids| {
            let rule = published_rule(&c.pool, ids[0]).await;
            strict(schedule::publish_schedule_change(rule.to_string()).await)
        }))),
        row("turnos/assignment.rs:216 discard_schedule_change", P::SchedulePublish, L, call!(|c| over!(c, Oneself::AdminOnly, false, |c, ids| {
            let rule = published_rule(&c.pool, ids[0]).await;
            strict(schedule::discard_schedule_change(rule.to_string()).await)
        }))),
        // A shift's own fields are the repository's.
        row("turnos/assignment.rs:365 confirm_repository", P::ShiftCatalogEdit, A, call!(|c| verdict(
            schedule::save_schedule_edit(ScheduleEdit { shift: Some(Default::default()), ..Default::default() }).await))),
        row("turnos/server.rs:28 admin_shift_templates", P::ShiftCatalogView, L, call!(|c| verdict(
            shifts::admin_shift_templates().await))),
        row("turnos/server.rs:101 admin_shift_patterns", P::ShiftCatalogView, L, call!(|c| verdict(
            shifts::admin_shift_patterns().await))),
        row("turnos/grid.rs:107 Viewer::writes", P::ScheduleAssign, L, call!(|c| offered(Viewer::of(&c.held).writes()))),
        row("turnos/grid.rs:107 Viewer::repository", P::ShiftCatalogEdit, A, call!(|c| offered(Viewer::of(&c.held).repository()))),
        // The week's people: the team (drafts included) beside one's own
        // published row, which anyone with a legajo sees ((c) of `super`).
        row("turnos/assignment.rs:236+319 schedule_week's people (View::of)", P::ScheduleTeam, L, call!(|c| over!(c, Oneself::Anyone, true, |c, ids| {
            match schedule::schedule_week("2026-03-02".into()).await {
                Ok(range) => offered(ids.iter().all(|id| range.people.iter().any(|p| p.id == *id))),
                Err(_) => Verdict::Denied,
            }
        }))),
    ];
    // The schedule's writes behind the guard, one row each (empty forms).
    let writes: Vec<(&'static str, P, Call)> = vec![
        ("turnos/assignment.rs:63 assign_rest_day", P::ScheduleAssign, call!(|c| verdict(
            schedule::assign_rest_day(Default::default()).await))),
        ("turnos/assignment.rs:79 clear_scheduled_day", P::ScheduleAssign, call!(|c| verdict(
            schedule::clear_scheduled_day(Default::default()).await))),
        ("turnos/assignment.rs:95 assign_pattern", P::ScheduleAssign, call!(|c| verdict(
            schedule::assign_pattern(Default::default()).await))),
        ("turnos/assignment.rs:111 update_shift_entry", P::ScheduleAssign, call!(|c| verdict(
            schedule::update_shift_entry(nobody(), Default::default()).await))),
        ("turnos/assignment.rs:130 update_pattern_assignment", P::ScheduleAssign, call!(|c| verdict(
            schedule::update_pattern_assignment(nobody(), Default::default()).await))),
        ("turnos/assignment.rs:146 save_schedule_edit", P::ScheduleAssign, call!(|c| verdict(
            schedule::save_schedule_edit(Default::default()).await))),
        ("turnos/assignment.rs:163 delete_shift_entry", P::ScheduleAssign, call!(|c| verdict(
            schedule::delete_shift_entry(nobody()).await))),
        ("turnos/assignment.rs:198 publish_schedule_change (gate)", P::SchedulePublish, call!(|c| verdict(
            schedule::publish_schedule_change(nobody()).await))),
        ("turnos/assignment.rs:216 discard_schedule_change (gate)", P::SchedulePublish, call!(|c| verdict(
            schedule::discard_schedule_change(nobody()).await))),
    ];
    for (site, permission, call) in writes {
        rows.push(row(site, permission, L, call));
    }
    rows
}

/// A pending request of correction of `legajo` (asked by an account of
/// its company), created the first time it is asked for: what deciding
/// names. It asks for no change, so approving it applies nothing and it
/// stays pending ("ya no se puede aplicar"): every caller finds it as
/// built.
async fn pending_correction(pool: &sqlx::PgPool, legajo: Uuid) -> Uuid {
    let existing: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM attendance_requests WHERE employee_id = $1")
            .bind(legajo)
            .fetch_optional(pool)
            .await
            .unwrap();
    if let Some(id) = existing {
        return id;
    }
    sqlx::query_scalar(
        "INSERT INTO attendance_requests \
             (tenant_id, employee_id, day, reason, requested_by, created_at) \
         SELECT e.tenant_id, e.id, '2026-03-02', 'Motivo', \
                (SELECT u.id FROM users u WHERE u.tenant_id = e.tenant_id ORDER BY u.id LIMIT 1), \
                '2026-03-03T12:00:00Z' \
         FROM employees e WHERE e.id = $1 RETURNING id",
    )
    .bind(legajo)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Step 4 of the plan (L22): the time control's Líder guards. With the
/// default grants they answer Administrador and whoever has an active
/// direct report, over that report ((a) and (b) of `super`).
#[rustfmt::skip]
pub(super) fn control_rows() -> Vec<Row> {
    use crate::control_horario::corrections::{correct_day, open_day, CorrectionInput, DayRef};
    use crate::control_horario::export::{ssr::export_at, ReportKind};
    use crate::control_horario::requests::{approvals, decide_request, pending_requests, Decision};
    use crate::control_horario::timesheet::{person_timesheet, SheetInput};
    use crate::control_horario::{ssr::evaluate_at, time_control, ControlInput};
    use Expect::Leader as L;

    let now = Utc.with_ymd_and_hms(2026, 3, 4, 15, 0, 0).unwrap();
    let day = |ids: &[Uuid]| ControlInput {
        date: "2026-03-02".into(),
        people: ids.iter().map(Uuid::to_string).collect(),
        ..Default::default()
    };
    let shows = |report: &crate::control_horario::ControlReport, ids: &[Uuid]| {
        offered(ids.iter().all(|id| report.rows.iter().any(|row| row.person.id == *id)))
    };
    vec![
        row("control_horario.rs:404+482 time_control", P::TimeControlTeam, L, call!(|c| verdict(
            time_control(day(&[])).await))),
        row("control_horario.rs:482 time_control's people", P::TimeControlTeam, L, call!(|c| over!(c, Oneself::AdminOnly, true, |c, ids| {
            match time_control(day(&ids)).await {
                Ok(report) => shows(&report, &ids),
                Err(_) => Verdict::Denied,
            }
        }))),
        row("control_horario/timesheet.rs:66 person_timesheet", P::TimeControlTeam, L, call!(|c| over!(c, Oneself::AdminOnly, false, |c, ids| {
            strict(person_timesheet(SheetInput {
                employee: ids[0].to_string(),
                date: "2026-03-02".into(),
                ..Default::default()
            }).await)
        }))),
        row("control_horario/export.rs:647 attendance CSV", P::TimeControlExport, L, call!(|c| verdict(
            export_at(&c.pool, &c.user, &Default::default(), ReportKind::Consolidated, now).await))),
        // The CSV is the page's own computation over the export's scope.
        row("control_horario/export.rs:647 attendance CSV's people", P::TimeControlExport, L, call!(|c| over!(c, Oneself::AdminOnly, true, |c, ids| {
            match evaluate_at(&c.pool, &c.user, P::TimeControlExport, &day(&ids), now).await {
                Ok(evaluated) => shows(&evaluated.report, &ids),
                Err(_) => Verdict::Denied,
            }
        }))),
        row("control_horario/corrections.rs:292 open_day", P::TimeControlCorrect, L, call!(|c| over!(c, Oneself::AdminOnly, false, |c, ids| {
            strict(open_day(DayRef { employee: ids[0].to_string(), date: "2026-03-02".into() }).await)
        }))),
        // Without a reason: refused for that, past the guard.
        row("control_horario/corrections.rs:305+585 correct_day", P::TimeControlCorrect, L, call!(|c| verdict(
            correct_day(CorrectionInput {
                day: DayRef { employee: c.targets.report.to_string(), date: "2026-03-02".into() },
                ..Default::default()
            }).await))),
        row("control_horario/requests.rs:276+582 approvals", P::TimeControlDecide, L, call!(|c| verdict(approvals().await))),
        row("control_horario/requests.rs:289+582 pending_requests", P::TimeControlDecide, L, call!(|c| verdict(
            pending_requests().await))),
        // Past the guard a request without changes stays pending.
        row("control_horario/requests.rs:302+847 decide_request", P::TimeControlDecide, L, call!(|c| over!(c, Oneself::Never, false, |c, ids| {
            let request = pending_correction(&c.pool, ids[0]).await;
            verdict(decide_request(Decision { request: request.to_string(), approve: true, note: String::new() }).await)
        }))),
        row("shell/nav.rs Control horario", P::TimeControlTeam, L, call!(|c| nav(&c, "Control horario", P::TimeControlTeam))),
    ]
}

/// The pending request of `legajo` (May 2026, the company's vacations),
/// created the first time it is asked for, in either company (company B
/// gets the type first): what deciding, annulling and the detail name.
/// Every call names it without changing it (a rejection without its
/// reason, an annulment of a request that is not approved).
pub(super) async fn pending_leave(pool: &sqlx::PgPool, legajo: Uuid) -> Uuid {
    let existing: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM leave_requests WHERE employee_id = $1")
            .bind(legajo)
            .fetch_optional(pool)
            .await
            .unwrap();
    if let Some(id) = existing {
        return id;
    }
    // Company B has no catalogue: it gets a copy of A's vacation type.
    sqlx::query(
        "INSERT INTO leave_types \
         SELECT (jsonb_populate_record(NULL::leave_types, \
                    to_jsonb(t) || jsonb_build_object('id', gen_random_uuid(), \
                                                      'tenant_id', e.tenant_id))).* \
         FROM leave_types t, employees e \
         WHERE e.id = $1 AND t.tenant_id = $2 AND t.code = 'vacaciones' \
           AND NOT EXISTS (SELECT 1 FROM leave_types o \
                           WHERE o.tenant_id = e.tenant_id AND o.code = 'vacaciones')",
    )
    .bind(legajo)
    .bind(crate::tenant::DEMO_ORG_ID)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query_scalar(
        "INSERT INTO leave_requests \
             (tenant_id, employee_id, leave_type_id, start_date, end_date, status) \
         SELECT e.tenant_id, e.id, t.id, '2026-05-04', '2026-05-05', 'pending' \
         FROM employees e JOIN leave_types t ON t.tenant_id = e.tenant_id \
         WHERE e.id = $1 AND t.code = 'vacaciones' RETURNING id",
    )
    .bind(legajo)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// The verdict of a call that, once authorized, fails for one of `past`
/// (the reason of the call's own made-up input): let through for those or
/// a success, refused for anything else (the permission error, one's own
/// request, an unknown request of another company).
pub(super) fn past_the_guard<T>(result: Result<T, ServerFnError>, past: &[&str]) -> Verdict {
    match result {
        Ok(_) => Verdict::Passed,
        Err(err) => offered(past.contains(&crate::attendance::clock::refusal_text(&err).as_str())),
    }
}

/// What `create_leave_request_for` adds over `ids` for the caller: `None`
/// when they do not request for them at all.
async fn on_behalf(c: &Ctx, ids: &[Uuid]) -> Option<crate::vacaciones::team::ssr::BehalfExtras> {
    use crate::permissions::ssr::{reaches, resolve};
    let grants = resolve(&c.pool, &c.user).await.unwrap();
    let mut conn = c.pool.acquire().await.unwrap();
    let reached = grants.holds(P::LeaveOnBehalf)
        && reaches(&mut conn, &grants, P::LeaveOnBehalf, ids)
            .await
            .unwrap();
    reached.then(|| crate::vacaciones::team::ssr::behalf_extras(&grants, ids[0]))
}

/// Step 5 of the plan (L22): Vacaciones, the team and its decisions. With
/// the default grants they answer Administrador and whoever has an active
/// direct report, over that report ((a) and (b) of `super`; (b) includes
/// step 3 of the approver chain). The two permissions Líder does not hold
/// by default answer Administrador only.
#[rustfmt::skip]
pub(super) fn vacaciones_rows() -> Vec<Row> {
    use crate::leaves::annul::{annul_leave, ssr::NOT_APPROVED};
    use crate::leaves::reasons::REJECTION_REQUIRED;
    use crate::leaves::{decide_leave, LeaveRequestInput};
    use crate::vacaciones::absences::team_absence_calendar;
    use crate::vacaciones::data::leave_balances_in_period;
    use crate::vacaciones::detail::leave_request_detail;
    use crate::vacaciones::team::{
        bulk_decide_leaves, create_leave_request_for, team_leave_balances, team_leave_requests,
        team_requests_csv,
    };
    use Expect::{AdminOnly as A, Leader as L};

    /// What a request on behalf without a type answers past the guard.
    const NO_TYPE: &str = "Elegí un tipo de permiso.";
    vec![
        row("vacaciones/team.rs:266 team_leave_requests", P::LeaveTeam, L, call!(|c| verdict(team_leave_requests().await))),
        row("vacaciones/team.rs:277 team_requests_csv", P::LeaveTeamExport, L, call!(|c| verdict(
            team_requests_csv(Default::default()).await))),
        row("vacaciones/team.rs:319 team_leave_balances", P::LeaveTeam, L, call!(|c| verdict(team_leave_balances().await))),
        row("vacaciones/team.rs:375 team_leave_balances' people", P::LeaveTeam, L, call!(|c| over!(c, Oneself::AdminOnly, true, |c, ids| {
            match team_leave_balances().await {
                Ok(team) => offered(ids.iter().all(|id| team.members.iter().any(|m| m.id == *id))),
                Err(_) => Verdict::Denied,
            }
        }))),
        row("vacaciones/absences.rs:265 team_absence_calendar", P::LeaveTeam, L, call!(|c| verdict(
            team_absence_calendar(String::new(), String::new()).await))),
        row("vacaciones/absences.rs:265+379 team_absence_calendar's people", P::LeaveTeam, L, call!(|c| over!(c, Oneself::AdminOnly, true, |c, ids| {
            match team_absence_calendar("2026-05".into(), String::new()).await {
                Ok(calendar) => offered(ids.iter().all(|id| calendar.people.iter().any(|p| p.id == *id))),
                Err(_) => Verdict::Denied,
            }
        }))),
        row("vacaciones/team.rs:299 bulk_decide_leaves", P::LeaveDecide, L, call!(|c| verdict(
            bulk_decide_leaves(Vec::new(), "true".into(), None).await))),
        // A rejection without its reason: refused for that, after the
        // authority of each row.
        row("vacaciones/team.rs:299 bulk_decide_leaves per row", P::LeaveDecide, L, call!(|c| over!(c, Oneself::Never, false, |c, ids| {
            let request = pending_leave(&c.pool, ids[0]).await;
            match bulk_decide_leaves(vec![request.to_string()], "false".into(), None).await {
                Ok(outcome) => offered(outcome.rows.iter().all(|row| row.error.as_deref() == Some(REJECTION_REQUIRED))),
                Err(_) => Verdict::Denied,
            }
        }))),
        row("leaves.rs:241 decide_leave", P::LeaveDecide, L, call!(|c| verdict(decide_leave(nobody(), "true".into(), None).await))),
        row("leaves.rs:241+approver.rs:92 decide_leave per request", P::LeaveDecide, L, call!(|c| over!(c, Oneself::Never, false, |c, ids| {
            let request = pending_leave(&c.pool, ids[0]).await;
            past_the_guard(decide_leave(request.to_string(), "false".into(), None).await, &[REJECTION_REQUIRED])
        }))),
        // Who the chain names: of the company, never oneself.
        row("leaves/approver.rs:144 chain step 3", P::LeaveDecide, L, call!(|c| over!(c, Oneself::Never, false, |c, ids| {
            let id = ids[0];
            let ours: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM employees WHERE id = $1 AND tenant_id = $2)",
            )
            .bind(id)
            .bind(c.user.tenant_id)
            .fetch_one(&c.pool)
            .await
            .unwrap();
            let deciders = crate::leaves::approver::ssr::resolve_at(&c.pool, c.user.tenant_id, id).await.unwrap();
            offered(ours && crate::leaves::approver::ssr::decides(&c.user, id, &deciders))
        }))),
        row("leaves/annul.rs:24 annul_leave", P::LeaveAnnul, L, call!(|c| verdict(annul_leave(nobody(), None).await))),
        // The request is pending: refused for that, after the authority.
        row("leaves/annul.rs:24+58 annul_leave per request", P::LeaveAnnul, L, call!(|c| over!(c, Oneself::Never, false, |c, ids| {
            let request = pending_leave(&c.pool, ids[0]).await;
            past_the_guard(annul_leave(request.to_string(), None).await, &[NOT_APPROVED])
        }))),
        row("vacaciones/team.rs:342 create_leave_request_for", P::LeaveOnBehalf, L, call!(|c| past_the_guard(
            create_leave_request_for(c.targets.report.to_string(), LeaveRequestInput::default(), None).await, &[NO_TYPE]))),
        // One's own legajo is one's own request, under its rules.
        row("vacaciones/team.rs:342+662 create_leave_request_for per person", P::LeaveOnBehalf, L, call!(|c| over!(c, Oneself::AdminOnly, false, |c, ids| {
            past_the_guard(create_leave_request_for(ids[0].to_string(), LeaveRequestInput::default(), None).await, &[NO_TYPE])
        }))),
        // One's own id is one's own balances.
        row("vacaciones/data.rs:209 leave_balances_in_period (someone else)", P::LeaveOnBehalf, L, call!(|c| over!(c, Oneself::Anyone, false, |c, ids| {
            strict(leave_balances_in_period(ids[0].to_string(), "2026".into()).await)
        }))),
        row("vacaciones/absences.rs:610 area_quota (someone else)", P::LeaveOnBehalf, L, call!(|c| over!(c, Oneself::Anyone, false, |c, ids| {
            strict(crate::vacaciones::quota::area_quota("2026-05-04".into(), "2026-05-05".into(), ids[0].to_string()).await)
        }))),
        // Off for Líder by default: Administrador only, over someone of the
        // company who is not themselves (their own request has no
        // exception and starts when it may).
        row("leaves/exception.rs:55 exception on behalf", P::LeaveException, A, call!(|c| over!(c, Oneself::Never, false, |c, ids| {
            offered(on_behalf(&c, &ids).await.is_some_and(|extras| extras.exception))
        }))),
        row("leaves/create.rs:93 past start on behalf (role == Admin)", P::LeavePastDates, A, call!(|c| over!(c, Oneself::Never, false, |c, ids| {
            offered(on_behalf(&c, &ids).await.is_some_and(|extras| extras.past))
        }))),
        row("shell/nav.rs Aprobaciones", P::LeaveTeam, L, call!(|c| nav(&c, "Aprobaciones", P::LeaveTeam))),
        // One's own request is one's own view.
        row("vacaciones/detail.rs:114+210 leave_request_detail", P::LeaveTeam, L, call!(|c| over!(c, Oneself::Anyone, false, |c, ids| {
            let request = pending_leave(&c.pool, ids[0]).await;
            strict(leave_request_detail(request.to_string()).await)
        }))),
    ]
}

/// Every characterized row of the inventory of `super` (the step 2 rows
/// with an empty fixture: only their sites and permissions are read).
pub(super) fn characterized() -> Vec<Row> {
    let mut rows = console_rows();
    rows.extend(collaborator_rows(&Posts {
        of: Default::default(),
    }));
    rows.extend(turnos_rows());
    rows.extend(control_rows());
    rows.extend(vacaciones_rows());
    rows
}

/// One caller: who, their account, their session and the legajos a call
/// over people is tried on.
pub(super) struct Caller {
    pub who: Who,
    pub user: AuthUser,
    pub token: String,
    pub targets: Targets,
}

/// Everyone who calls: the seven users of the world and an account of
/// company A without a legajo (stored `'employee'`).
pub(super) async fn callers(pool: &sqlx::PgPool, w: &World) -> Vec<Caller> {
    let targets = |who: Who| {
        let (report, stranger, foreign) = match who {
            Who::In(
                Situation::Admin | Situation::Leader | Situation::StoredLeaderWithoutReports,
            )
            | Who::NoLegajo => (w.r1, w.r3, w.b_report),
            Who::In(Situation::EmployeeWithReports) => (w.r3, w.r1, w.b_report),
            Who::In(Situation::Plain) => (w.r3, w.lone, w.b_report),
            Who::In(Situation::OtherAdmin) => (w.b_report, w.b_lead, w.r1),
            Who::In(Situation::OtherLeader) => (w.b_report, w.b_admin_legajo, w.r1),
        };
        Targets {
            report,
            stranger,
            foreign,
        }
    };
    let mut all: Vec<Caller> = Situation::ALL
        .into_iter()
        .map(|situation| {
            let who = w.get(situation);
            Caller {
                who: Who::In(situation),
                user: who.user.clone(),
                token: who.token.clone(),
                targets: targets(Who::In(situation)),
            }
        })
        .collect();
    let (user, token) = account(pool, w.a, "sin-legajo@a.dev", "employee", None).await;
    all.push(Caller {
        who: Who::NoLegajo,
        user,
        token,
        targets: targets(Who::NoLegajo),
    });
    all
}

/// The verdict of every row for every caller, against what it expects.
pub(super) async fn check(pool: &sqlx::PgPool, rows: &[Row], callers: &[Caller]) {
    let rows: Vec<&Row> = rows.iter().collect();
    check_by(pool, &rows, callers, |row, who| row.expect.of(who)).await;
}

/// The verdict of every row for every caller, against `expected`.
pub(super) async fn check_by(
    pool: &sqlx::PgPool,
    rows: &[&Row],
    callers: &[Caller],
    expected: impl Fn(&Row, Who) -> Verdict,
) {
    let mut wrong = Vec::new();
    for Caller {
        who,
        user,
        token,
        targets,
    } in callers
    {
        let held = match in_session(pool, token, crate::shell::panel_session).await {
            Ok(Some((_, _, held))) => held,
            other => panic!("{who:?}: no panel session: {other:?}"),
        };
        let ctx = Ctx {
            pool: pool.clone(),
            user: user.clone(),
            held,
            targets: *targets,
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
/// other company, a leader (an active direct report) reading the team's
/// schedule, or an account without a legajo on a permission of one's own
/// (it has no legajo to use it on and gets the same answer as before).
fn while_revoked(row: &Row, who: Who, revoked: P) -> Verdict {
    let unaffected = match who {
        Who::In(Situation::Admin | Situation::OtherAdmin | Situation::OtherLeader) => true,
        Who::In(Situation::Leader | Situation::EmployeeWithReports) => {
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
    save_role(
        pool,
        admin,
        super::catalogue::SystemRole::Collaborator,
        granted,
    )
    .await;
}

/// Saves `role`'s permissions of the admin's company as the roles screen
/// does.
pub(super) async fn save_role(
    pool: &sqlx::PgPool,
    admin: &AuthUser,
    role: super::catalogue::SystemRole,
    granted: &[P],
) {
    let keys: Vec<String> = granted.iter().map(|g| P::key(*g).to_owned()).collect();
    super::roles::ssr::save(pool, admin, role, &keys)
        .await
        .unwrap();
}

/// The rows of `vacaciones.ver_equipo` that deciding also opens: whoever
/// decides a request sees it in the list and in its detail, so a leader who
/// keeps `vacaciones.decidir` keeps them for the requests of their reports.
const DECIDING_SHOWS: [&str; 2] = [
    "vacaciones/team.rs:266 team_leave_requests",
    "vacaciones/detail.rs:114+210 leave_request_detail",
];

/// What `who` gets from `row` while Líder of company A does not hold
/// `revoked`: refused, unless Administrador or of the other company (whose
/// Líder keeps it), or a leader still deciding the request ([`DECIDING_SHOWS`]).
pub(super) fn while_leader_revoked(row: &Row, who: Who, revoked: P) -> Verdict {
    let unaffected = match who {
        Who::In(Situation::Admin | Situation::OtherAdmin | Situation::OtherLeader) => true,
        Who::In(Situation::Leader | Situation::EmployeeWithReports) => {
            revoked == P::LeaveTeam && DECIDING_SHOWS.contains(&row.site)
        }
        _ => false,
    };
    if unaffected {
        row.expect.of(who)
    } else {
        Verdict::Denied
    }
}

/// Rule 4 of this part of T9: each Líder permission of `rows`, revoked in
/// the roles screen, refuses every row of it (and every screen's check)
/// for the leaders of company A, and granting it back restores them.
pub(super) async fn revoke_each_leader_permission(pool: &sqlx::PgPool, w: &World, rows: &[Row]) {
    use super::catalogue::SystemRole;

    let callers = callers(pool, w).await;
    let admin = w.get(Situation::Admin).user.clone();
    let defaults: Vec<P> = P::all()
        .filter(|g| g.default_for(SystemRole::Leader))
        .collect();
    let mut revoked_some = false;
    for revoked in defaults.iter().copied() {
        let mine: Vec<&Row> = rows
            .iter()
            .filter(|row| row.permission == revoked)
            .collect();
        if mine.is_empty() {
            continue;
        }
        revoked_some = true;
        let rest: Vec<P> = defaults.iter().copied().filter(|g| *g != revoked).collect();
        save_role(pool, &admin, SystemRole::Leader, &rest).await;
        check_by(pool, &mine, &callers, |row, who| {
            while_leader_revoked(row, who, revoked)
        })
        .await;
        save_role(pool, &admin, SystemRole::Leader, &defaults).await;
        check_by(pool, &mine, &callers, |row, who| row.expect.of(who)).await;
    }
    assert!(revoked_some, "no Líder permission among the rows");
}

#[sqlx::test]
async fn the_schedule_guards_answer_the_leaders_over_their_reports(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    let callers = callers(&pool, &w).await;
    check(&pool, &turnos_rows(), &callers).await;
}

#[sqlx::test]
async fn a_revoked_schedule_permission_is_refused_until_granted_back(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    revoke_each_leader_permission(&pool, &w, &turnos_rows()).await;
}

#[sqlx::test]
async fn the_time_control_guards_answer_the_leaders_over_their_reports(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    let callers = callers(&pool, &w).await;
    check(&pool, &control_rows(), &callers).await;
}

#[sqlx::test]
async fn a_revoked_time_control_permission_is_refused_until_granted_back(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    revoke_each_leader_permission(&pool, &w, &control_rows()).await;
}

#[sqlx::test]
async fn the_leave_guards_answer_the_leaders_over_their_reports(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    let callers = callers(&pool, &w).await;
    check(&pool, &vacaciones_rows(), &callers).await;
}

#[sqlx::test]
async fn a_revoked_leave_permission_is_refused_until_granted_back(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    revoke_each_leader_permission(&pool, &w, &vacaciones_rows()).await;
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

/// The rows of the inventory of `super` that protect no permission:
/// session plumbing (signing in and out, the shell's session, one's own
/// notifications), which every signed-in account keeps.
const EXCLUDED: [&str; 1] = ["`auth.rs` `current_user`/`login`/`logout`"];

/// No row of the inventory silently disappears (rule 6 of the second part
/// of T9): the 171 rows of the proof of T7 are all characterized here (115
/// in steps 1 and 2, 56 in steps 3 to 5; no row is compared with the old
/// guards any more), plus the 2 of the directory (T2 of
/// `odd/tasks/personas.md`), and every row of the table of `super` is either
/// excluded ([`EXCLUDED`]) or migrated with each permission it names
/// characterized by some row.
#[test]
fn every_inventory_row_is_characterized_or_excluded() {
    use std::collections::BTreeSet;

    let rows = characterized();
    let sites: BTreeSet<&str> = rows.iter().map(|row| row.site).collect();
    assert_eq!(sites.len(), rows.len(), "a row is characterized twice");
    assert_eq!(rows.len(), CHARACTERIZED, "the reconciliation changed");
    assert_eq!(CHARACTERIZED, 115 + 56 + 2 + 16 + 1);
    assert_eq!(CHARACTERIZED, 190);
    let pinned: BTreeSet<P> = rows.iter().map(|row| row.permission).collect();
    let missing: Vec<P> = P::all().filter(|p| !pinned.contains(p)).collect();
    assert!(missing.is_empty(), "permissions without a row: {missing:?}");

    let table: Vec<&str> = include_str!("../permissions.rs")
        .lines()
        .filter(|line| line.starts_with("//! | `"))
        .collect();
    assert!(table.len() > 50, "the inventory table is read");
    for excluded in EXCLUDED {
        assert_eq!(
            table.iter().filter(|line| line.contains(excluded)).count(),
            1,
            "{excluded}"
        );
    }
    for line in table {
        if EXCLUDED.iter().any(|excluded| line.contains(excluded)) {
            continue;
        }
        assert!(line.contains("**migrated**"), "not migrated: {line}");
        let cell = line
            .trim_end_matches('|')
            .rsplit('|')
            .next()
            .expect("a permission column");
        let named: Vec<&str> = cell
            .split('`')
            .skip(1)
            .step_by(2)
            .filter(|token| token.contains('.') && !token.starts_with('.'))
            .collect();
        assert!(!named.is_empty(), "no permission: {line}");
        for name in named {
            let permission = P::from_key(name).unwrap_or_else(|| panic!("{name}: {line}"));
            assert!(pinned.contains(&permission), "{name} has no row: {line}");
        }
    }
}

/// The rows characterized here: 64 of step 1, 51 of step 2, 24 of step 3
/// (Turnos), 11 of step 4 (Control horario) and 21 of step 5 (Vacaciones),
/// and 2 of the directory (T2 of `odd/tasks/personas.md`: its server
/// function and its entry of the navigation), and 16 of the segmentation
/// (T3, T4 and T5 of `odd/tasks/segmentacion.md`: its 14 server functions,
/// its entry of the navigation and the people an audience reaches; what the
/// composers ask, `audience_options` and `audience_reach`, takes the place
/// of the two rows of step 2 that chose an área), and 1 of «Moderar el
/// muro» (T2 of `odd/tasks/muro-interaccion.md`).
const CHARACTERIZED: usize = 190;
