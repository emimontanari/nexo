//! Proof of equivalence (T7 of `odd/tasks/usuarios-roles-ajustes.md`): for
//! every row of the inventory of `super` (today's guards), in every
//! situation of [`Situation`], the resolver with the DEFAULT grants answers
//! exactly what today's guard answers — today's answer comes from calling
//! the guard or the function that decides it (the real `require_any_role`
//! and `require_user` with a real session, `View::of` and `confirm_writes`,
//! the time control's own report, the day editor, the approver chain, the
//! leave detail, the Muro's feed, the organigrama, the navigation...).
//!
//! The only differences are the named ones of `super`:
//!
//! - (a) a stored leader without an active direct report loses the Líder
//!   permissions;
//! - (b) a stored employee with an active direct report gains them over
//!   those reports;
//! - (c) an account stored as leader sees its own published schedule.
//!
//! What a guard decides beyond the role stays at the call site and is left
//! out of the targets here, on purpose: one's own request is never decided,
//! annulled or excepted by oneself (not even by an admin), and the Vacaciones
//! lists and decisions only take active people. A handful of UI rows test
//! the same predicate as `require_any_role(&[])` (`role == Admin`): their
//! site says so.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, TimeZone, Utc};
use uuid::Uuid;

use super::catalogue::{Permission as P, Reach, SystemRole};
use super::ssr::{reaches, resolve, Grants, Target};
use super::tests::{in_session, Situation, Someone, World};
use crate::auth::{AuthUser, Role};

/// The instant every time-based read runs at (no wall clock).
fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 3, 4, 15, 0, 0).unwrap()
}
const DAY: &str = "2026-03-02";

/// Which posts of the Muro a company has: (post, its área).
type Posts = Vec<(Uuid, Option<Uuid>)>;

/// How today's answer is obtained.
#[derive(Clone, Copy, Debug)]
enum Oracle {
    /// `require_any_role(roles)` with the user's session.
    Gate(&'static [Role]),
    /// `require_user()` with the user's session.
    SignedIn,
    /// `require_user()` and the legajo the function needs
    /// (`linked_employee_id`).
    Legajo,
    /// `create_post_for` of a wall post.
    WallPost,
    /// `create_post_for` of a news item.
    NewsPost,
    /// `decide_redemption_for`: refused with the permission error or not.
    RedemptionDecide,
    /// `report_at` of the time control answers (the page's gate).
    TimeControlGate,
    /// `approvals_at` answers (the corrections queue's gate).
    CorrectionQueue,
    /// The leader gate and `View::of(..).drafts()` (`publishes`' match).
    Publish,
    /// The leader gate and `View::of(..).confirm_repository()`.
    Repository,
    /// The navigation entry `label` is visible to the stored role.
    Nav(&'static str),
    /// The console switcher of the top bar.
    Switcher,
    /// `turnos::grid::Viewer::of(..).writes()`.
    GridWrites,
    /// `turnos::grid::Viewer::of(..).repository()`.
    GridRepository,
    /// The organigrama shows someone outside the user's área.
    ChartBeyondArea,
    /// The feed of `kind` shows a post addressed to another área.
    FeedBeyondArea(&'static str),
    /// Reacting to a post addressed to another área (toggled back).
    ReactBeyondArea,
    /// The schedule's people of `View::of(user)` include the ids.
    ScheduleRead,
    /// The leader gate and `View::of(user).confirm_writes(ids)`.
    ScheduleWrite,
    /// `report_at` with the ids as filter returns a row for each.
    TimeControl,
    /// Same, never one's own (deciding one's own request).
    TimeControlNotOwn,
    /// `editor_at` opens the day of the id.
    Correct,
    /// The leader gate and `managed_people` includes the ids.
    Managed,
    /// The leader gate, the id is of the company (the request's lookup) and
    /// `approver::ssr::decides` with the resolved chain.
    Decides,
    /// `managed_people` and `exception::grant_for`.
    Exception,
    /// `vacaciones::detail::ssr::detail` of a pending request of the id.
    Detail,
}

impl Oracle {
    /// The rows checked over legajos rather than once per user.
    fn per_target(self) -> bool {
        matches!(
            self,
            Oracle::ScheduleRead
                | Oracle::ScheduleWrite
                | Oracle::TimeControl
                | Oracle::TimeControlNotOwn
                | Oracle::Correct
                | Oracle::Managed
                | Oracle::Decides
                | Oracle::Exception
                | Oracle::Detail
        )
    }
}

/// One row of the inventory.
struct Row {
    site: &'static str,
    permission: P,
    /// The Colaborador permission that covers the user's own legajo on
    /// this row, when the row serves both (the schedule, the detail).
    own: Option<P>,
    oracle: Oracle,
}

const fn row(site: &'static str, permission: P, oracle: Oracle) -> Row {
    Row {
        site,
        permission,
        own: None,
        oracle,
    }
}

const ADMIN: &[Role] = &[Role::Admin];
const LEADER: &[Role] = &[Role::Leader];
/// `role == Admin`: `require_any_role(&[])`.
const ONLY_ADMIN: &[Role] = &[];

use Oracle as O;

/// The inventory of `super`, row by row (a table, kept as written).
#[rustfmt::skip]
fn inventory() -> Vec<Row> {
    let mut rows = vec![
        // Usuarios
        row("employees.rs:82 list_employees", P::UsersView, O::Gate(ADMIN)),
        row("employees.rs:93 my_employee", P::OwnProfile, O::Legajo),
        row("employees.rs:104 list_departments", P::OrgChart, O::SignedIn),
        row("employees.rs:223+401 employee_form", P::UsersEdit, O::Gate(ONLY_ADMIN)),
        row("employees.rs:243 save_employee", P::UsersEdit, O::Gate(ADMIN)),
        row("employees.rs:265+817 deactivate_employee", P::UsersDeactivate, O::Gate(ADMIN)),
        row("employees.rs:283+882 reactivate_employee", P::UsersDeactivate, O::Gate(ADMIN)),
        row("employees.rs:301+719 future_leave_to_cancel", P::UsersDeactivate, O::Gate(ADMIN)),
        row("employees/users.rs:444+685 list_users", P::UsersView, O::Gate(ADMIN)),
        row("employees/users.rs:459 user_filters", P::UsersView, O::Gate(ADMIN)),
        row("employees/users.rs:826+685 users CSV (role == Admin)", P::UsersExport, O::Gate(ONLY_ADMIN)),
        // Ajustes
        row("settings.rs:233 load_settings", P::SettingsGeneral, O::Gate(ADMIN)),
        row("settings.rs:249 save_settings", P::SettingsGeneral, O::Gate(ADMIN)),
        row("vacaciones/admin/policies/server.rs:147 save_time_zone", P::SettingsGeneral, O::Gate(ADMIN)),
        row("settings/catalog.rs:270 list_catalog", P::SettingsCatalog, O::Gate(ADMIN)),
        row("settings/catalog.rs:290 save_catalog_entry", P::SettingsCatalog, O::Gate(ADMIN)),
        row("settings/catalog.rs:305 delete_catalog_entry", P::SettingsCatalog, O::Gate(ADMIN)),
        // Vacaciones: one's own
        row("leaves.rs:197 my_leave_requests", P::LeaveRequestOwn, O::Legajo),
        row("leaves.rs:214 create_leave_request", P::LeaveRequestOwn, O::Legajo),
        row("leaves.rs:267 cancel_leave_request", P::LeaveRequestOwn, O::Legajo),
        row("vacaciones/data.rs:114 my_leave_balances", P::LeaveRequestOwn, O::Legajo),
        row("vacaciones/data.rs:137 leave_balances_in_period (own)", P::LeaveRequestOwn, O::Legajo),
        row("vacaciones/quota.rs:48 area_quota (own)", P::LeaveRequestOwn, O::Legajo),
        row("vacaciones/absences.rs:223 area_absences", P::LeaveArea, O::SignedIn),
        row("vacaciones/absences.rs:245 area_overlaps", P::LeaveArea, O::SignedIn),
        // Vacaciones: the team
        row("vacaciones/team.rs:266 team_leave_requests", P::LeaveTeam, O::Gate(LEADER)),
        row("vacaciones/team.rs:277 team_requests_csv", P::LeaveTeamExport, O::Gate(LEADER)),
        row("vacaciones/team.rs:319 team_leave_balances", P::LeaveTeam, O::Gate(LEADER)),
        row("vacaciones/team.rs:375 team_leave_balances' people", P::LeaveTeam, O::Managed),
        row("vacaciones/absences.rs:265 team_absence_calendar", P::LeaveTeam, O::Gate(LEADER)),
        row("vacaciones/absences.rs:265+379 team_absence_calendar's people", P::LeaveTeam, O::Managed),
        row("vacaciones/team.rs:299 bulk_decide_leaves", P::LeaveDecide, O::Gate(LEADER)),
        row("vacaciones/team.rs:299 bulk_decide_leaves per row", P::LeaveDecide, O::Decides),
        row("leaves.rs:241 decide_leave", P::LeaveDecide, O::Gate(LEADER)),
        row("leaves.rs:241+approver.rs:92 decide_leave per request", P::LeaveDecide, O::Decides),
        row("leaves/approver.rs:144 chain step 3", P::LeaveDecide, O::Decides),
        row("leaves/annul.rs:24 annul_leave", P::LeaveAnnul, O::Gate(LEADER)),
        row("leaves/annul.rs:24+58 annul_leave per request", P::LeaveAnnul, O::Decides),
        row("vacaciones/team.rs:342 create_leave_request_for", P::LeaveOnBehalf, O::Gate(LEADER)),
        row("vacaciones/team.rs:342+662 create_leave_request_for per person", P::LeaveOnBehalf, O::Managed),
        row("vacaciones/data.rs:209 leave_balances_in_period (someone else)", P::LeaveOnBehalf, O::Managed),
        row("vacaciones/absences.rs:610 area_quota (someone else)", P::LeaveOnBehalf, O::Managed),
        row("leaves/exception.rs:55 exception on behalf", P::LeaveException, O::Exception),
        row("leaves/create.rs:93 past start on behalf (role == Admin)", P::LeavePastDates, O::Gate(ONLY_ADMIN)),
        row("vacaciones/types_panel.rs:51 Administrar (role == Admin)", P::LeaveTypes, O::Gate(ONLY_ADMIN)),
        row("vacaciones/admin/sheets/server.rs:17 preview_sheet", P::LeaveImport, O::Gate(ADMIN)),
        row("vacaciones/admin/sheets/server.rs:35 import_sheet", P::LeaveImport, O::Gate(ADMIN)),
        row("vacaciones/admin/sheets/server.rs:50 sheet_imports", P::LeaveImport, O::Gate(ADMIN)),
        // Asistencia: Reloj
        row("attendance/clock.rs:402 clock_state", P::Clock, O::Legajo),
        row("attendance/clock.rs:418 start_shift", P::Clock, O::Legajo),
        row("attendance/clock.rs:433 pause_shift", P::Clock, O::Legajo),
        row("attendance/clock.rs:448 resume_shift", P::Clock, O::Legajo),
        row("attendance/clock.rs:463 stop_shift", P::Clock, O::Legajo),
        row("attendance/clock.rs:479 attendance_month", P::ClockHistory, O::Legajo),
        // Asistencia: Turnos
        row("turnos/assignment.rs:48 assign_shift_entries", P::ScheduleAssign, O::Gate(LEADER)),
        row("turnos/assignment.rs:335 confirm_writes", P::ScheduleAssign, O::ScheduleWrite),
        row("turnos/copy.rs:78 paste_schedule", P::ScheduleAssign, O::Gate(LEADER)),
        row("turnos/copy.rs:94 preview_duplicate", P::ScheduleAssign, O::Gate(LEADER)),
        row("turnos/copy.rs:110 duplicate_schedule", P::ScheduleAssign, O::Gate(LEADER)),
        row("turnos/copy.rs:246 confirm_writes of a copy", P::ScheduleAssign, O::ScheduleWrite),
        row("turnos/assignment.rs:181 publish_schedule", P::SchedulePublish, O::Publish),
        row("turnos/assignment.rs:198 publish_schedule_change", P::SchedulePublish, O::ScheduleWrite),
        row("turnos/assignment.rs:216 discard_schedule_change", P::SchedulePublish, O::ScheduleWrite),
        row("turnos/assignment.rs:236 schedule_week", P::ScheduleOwn, O::SignedIn),
        row("turnos/assignment.rs:365 confirm_repository", P::ShiftCatalogEdit, O::Repository),
        row("turnos/server.rs:28 admin_shift_templates", P::ShiftCatalogView, O::Gate(LEADER)),
        row("turnos/server.rs:101 admin_shift_patterns", P::ShiftCatalogView, O::Gate(LEADER)),
        row("turnos/grid.rs:107 Viewer::writes", P::ScheduleAssign, O::GridWrites),
        row("turnos/grid.rs:107 Viewer::repository", P::ShiftCatalogEdit, O::GridRepository),
        // Asistencia: Control horario
        row("control_horario.rs:404+482 time_control", P::TimeControlTeam, O::TimeControlGate),
        row("control_horario.rs:482 time_control's people", P::TimeControlTeam, O::TimeControl),
        row("control_horario/timesheet.rs:66 person_timesheet", P::TimeControlTeam, O::TimeControl),
        row("control_horario/export.rs:647 attendance CSV", P::TimeControlExport, O::TimeControlGate),
        row("control_horario/export.rs:647 attendance CSV's people", P::TimeControlExport, O::TimeControl),
        row("control_horario/corrections.rs:292 open_day", P::TimeControlCorrect, O::Correct),
        row("control_horario/corrections.rs:305+585 correct_day", P::TimeControlCorrect, O::TimeControlGate),
        row("control_horario/requests.rs:222 ask_correction", P::TimeControlAsk, O::Legajo),
        row("control_horario/requests.rs:237 cancel_request", P::TimeControlAsk, O::Legajo),
        row("control_horario/requests.rs:250 my_requests", P::TimeControlAsk, O::Legajo),
        row("control_horario/requests.rs:263 my_day", P::TimeControlAsk, O::Legajo),
        row("control_horario/requests.rs:276+582 approvals", P::TimeControlDecide, O::CorrectionQueue),
        row("control_horario/requests.rs:289+582 pending_requests", P::TimeControlDecide, O::CorrectionQueue),
        row("control_horario/requests.rs:302+847 decide_request", P::TimeControlDecide, O::TimeControlNotOwn),
        // Comunicación
        row("comms.rs:54 wall_feed", P::WallView, O::SignedIn),
        row("comms.rs:216 wall_feed beyond one's área", P::WallView, O::FeedBeyondArea("post")),
        row("comms.rs:66 news_feed", P::NewsView, O::SignedIn),
        row("comms.rs:216 news_feed beyond one's área", P::NewsView, O::FeedBeyondArea("news")),
        row("comms.rs:77 community_departments", P::WallPost, O::SignedIn),
        row("muro/data.rs:47 audience_reach", P::WallPost, O::SignedIn),
        row("comms.rs:96 create_post (post)", P::WallPost, O::WallPost),
        row("comms.rs:335 create_post (news)", P::NewsPublish, O::NewsPost),
        row("comms.rs:537 news composer (role == Admin)", P::NewsPublish, O::Gate(ONLY_ADMIN)),
        row("comms.rs:125 toggle_reaction", P::WallReact, O::Legajo),
        row("comms.rs:140 add_comment", P::WallReact, O::Legajo),
        row("comms.rs:490 reacting beyond one's área", P::WallReact, O::ReactBeyondArea),
        // Reconocimientos y celebraciones
        row("culture.rs:78 company_values", P::RecognitionsView, O::SignedIn),
        row("culture.rs:90 recognitions_feed", P::RecognitionsView, O::SignedIn),
        row("culture.rs:101 recognizable_employees", P::Recognize, O::Legajo),
        row("culture.rs:118 create_recognition", P::Recognize, O::Legajo),
        row("culture.rs:139 my_points", P::Redeem, O::Legajo),
        row("culture.rs:154 request_redemption", P::Redeem, O::Legajo),
        row("culture.rs:169 my_redemptions", P::Redeem, O::Legajo),
        row("culture.rs:184 pending_redemptions", P::RedemptionsDecide, O::Gate(ONLY_ADMIN)),
        row("culture.rs:195 decide_redemption", P::RedemptionsDecide, O::Gate(ONLY_ADMIN)),
        row("culture.rs:571 decide_redemption_for", P::RedemptionsDecide, O::RedemptionDecide),
        row("culture.rs:810 redemption queue (role == Admin)", P::RedemptionsDecide, O::Gate(ONLY_ADMIN)),
        row("culture.rs:214 upcoming_celebrations", P::Celebrations, O::SignedIn),
        // Organigrama
        row("orgchart.rs:32 org_chart", P::OrgChart, O::SignedIn),
        row("orgchart.rs:120 org_chart beyond one's área", P::OrgChart, O::ChartBeyondArea),
        // Consola and navigation
        row("shell/admin.rs:47 console gate", P::Console, O::Gate(ADMIN)),
        row("showcase.rs:42 components_access", P::Console, O::Gate(ADMIN)),
        row("shell/nav.rs:304 switcher", P::Console, O::Switcher),
        row("shell/topbar.rs:130 is_admin (role == Admin)", P::Console, O::Gate(ONLY_ADMIN)),
        row("shell/nav.rs Muro", P::WallView, O::Nav("Muro")),
        row("shell/nav.rs Noticias", P::NewsView, O::Nav("Noticias")),
        row("shell/nav.rs Reconocimientos", P::RecognitionsView, O::Nav("Reconocimientos")),
        row("shell/nav.rs Celebraciones", P::Celebrations, O::Nav("Celebraciones")),
        row("shell/nav.rs Canjes", P::Redeem, O::Nav("Canjes")),
        row("shell/nav.rs Vacaciones", P::LeaveRequestOwn, O::Nav("Vacaciones")),
        row("shell/nav.rs Aprobaciones", P::LeaveTeam, O::Nav("Aprobaciones")),
        row("shell/nav.rs Asistencia", P::Clock, O::Nav("Asistencia")),
        row("shell/nav.rs Turnos", P::ScheduleOwn, O::Nav("Turnos")),
        row("shell/nav.rs Control horario", P::TimeControlTeam, O::Nav("Control horario")),
        row("shell/nav.rs Mi legajo", P::OwnProfile, O::Nav("Mi legajo")),
        row("shell/nav.rs Organigrama", P::OrgChart, O::Nav("Organigrama")),
        row("shell/nav.rs ADMIN_NAV Usuarios", P::Console, O::Nav("Usuarios")),
        row("shell/nav.rs ADMIN_NAV Vacaciones y permisos", P::Console, O::Nav("Vacaciones y permisos")),
        row("shell/nav.rs ADMIN_NAV Turnos", P::Console, O::Nav("Turnos (consola)")),
        row("shell/nav.rs ADMIN_NAV Ajustes", P::Console, O::Nav("Ajustes")),
    ];
    // The schedule's reads and the leave detail serve the team and oneself.
    rows.push(Row {
        site: "turnos/assignment.rs:236+319 schedule_week's people (View::of)",
        permission: P::ScheduleTeam,
        own: Some(P::ScheduleOwn),
        oracle: O::ScheduleRead,
    });
    rows.push(Row {
        site: "vacaciones/detail.rs:114+210 leave_request_detail",
        permission: P::LeaveTeam,
        own: Some(P::LeaveRequestOwn),
        oracle: O::Detail,
    });
    // The admin-only server functions of the console, one row each.
    for (site, permission) in [
        ("vacaciones/admin/server.rs:17 admin_leave_types", P::LeaveTypes),
        ("vacaciones/admin/server.rs:31 create_leave_type", P::LeaveTypes),
        ("vacaciones/admin/server.rs:45 update_leave_type", P::LeaveTypes),
        ("vacaciones/admin/server.rs:59 archive_leave_type", P::LeaveTypes),
        ("vacaciones/admin/server.rs:73 unarchive_leave_type", P::LeaveTypes),
        ("vacaciones/admin/server.rs:87 delete_leave_type", P::LeaveTypes),
        ("vacaciones/admin/server.rs:102 set_leave_type_visible", P::LeaveTypes),
        ("vacaciones/admin/server.rs:117 move_leave_type", P::LeaveTypes),
        ("vacaciones/admin/policies/server.rs:17 admin_leave_policy", P::LeavePolicies),
        ("vacaciones/admin/policies/server.rs:34 save_balance_policy", P::LeavePolicies),
        ("vacaciones/admin/policies/server.rs:48 save_request_rules", P::LeavePolicies),
        ("vacaciones/admin/policies/server.rs:62 save_area_quotas", P::LeavePolicies),
        ("vacaciones/admin/policies/server.rs:76 save_blocked_date", P::LeavePolicies),
        ("vacaciones/admin/policies/server.rs:90 delete_blocked_date", P::LeavePolicies),
        ("vacaciones/admin/policies/server.rs:104 save_holiday", P::LeavePolicies),
        ("vacaciones/admin/policies/server.rs:118 delete_holiday", P::LeavePolicies),
        ("vacaciones/admin/policies/server.rs:133 load_national_holidays", P::LeavePolicies),
        ("vacaciones/admin/policies/server.rs:164 save_approver_rule", P::LeaveApprovers),
        ("vacaciones/admin/policies/server.rs:178 delete_approver_rule", P::LeaveApprovers),
        ("vacaciones/admin/policies/server.rs:194 save_approver_substitute", P::LeaveApprovers),
        ("vacaciones/admin/policies/server.rs:208 delete_approver_substitute", P::LeaveApprovers),
        ("vacaciones/admin/policies/server.rs:223+hours.rs:452 save_hours_bank", P::HoursBank),
        ("vacaciones/admin/policies/server.rs:242+hours.rs:403 add_hours_extra", P::HoursBank),
        ("turnos/server.rs:42 create_shift_template", P::ShiftCatalogEdit),
        ("turnos/server.rs:56 update_shift_template", P::ShiftCatalogEdit),
        ("turnos/server.rs:71 delete_shift_template", P::ShiftCatalogEdit),
        ("turnos/server.rs:85 restore_shift_template", P::ShiftCatalogEdit),
        ("turnos/server.rs:118 create_shift_pattern", P::ShiftCatalogEdit),
        ("turnos/server.rs:133 update_shift_pattern", P::ShiftCatalogEdit),
        ("turnos/server.rs:149 delete_shift_pattern", P::ShiftCatalogEdit),
        ("turnos/server.rs:163 restore_shift_pattern", P::ShiftCatalogEdit),
    ] {
        rows.push(row(site, permission, O::Gate(ADMIN)));
    }
    // The schedule's writes behind the leader gate, one row each.
    for site in [
        "turnos/assignment.rs:63 assign_rest_day",
        "turnos/assignment.rs:79 clear_scheduled_day",
        "turnos/assignment.rs:95 assign_pattern",
        "turnos/assignment.rs:111 update_shift_entry",
        "turnos/assignment.rs:130 update_pattern_assignment",
        "turnos/assignment.rs:146 save_schedule_edit",
        "turnos/assignment.rs:163 delete_shift_entry",
    ] {
        rows.push(row(site, P::ScheduleAssign, O::Gate(LEADER)));
    }
    for site in [
        "turnos/assignment.rs:198 publish_schedule_change (gate)",
        "turnos/assignment.rs:216 discard_schedule_change (gate)",
    ] {
        rows.push(row(site, P::SchedulePublish, O::Gate(LEADER)));
    }
    rows
}

/// What the world adds for these tests: posts of each área and a pending
/// request of every legajo of company A that has a vacation type.
struct Extra {
    /// Per company, its posts of each kind: (post, área).
    posts: BTreeMap<(Uuid, &'static str), Posts>,
    /// The pending request of each legajo of company A.
    requests: BTreeMap<Uuid, Uuid>,
}

async fn extra(pool: &sqlx::PgPool, w: &World) -> Extra {
    let mut posts = BTreeMap::new();
    for (tenant, author, areas) in [
        (w.a, w.admin_legajo, [w.sales, w.tech]),
        (w.b, w.b_admin_legajo, [w.b_area, w.b_other_area]),
    ] {
        for kind in ["post", "news"] {
            let mut list = Vec::new();
            for area in areas {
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
                list.push((id, Some(area)));
            }
            posts.insert((tenant, kind), list);
        }
    }
    let vacation: Uuid = sqlx::query_scalar(
        "SELECT id FROM leave_types WHERE tenant_id = $1 AND code = 'vacaciones'",
    )
    .bind(w.a)
    .fetch_one(pool)
    .await
    .unwrap();
    let mut requests = BTreeMap::new();
    for legajo in [w.admin_legajo, w.lead, w.r1, w.lone, w.boss, w.r3] {
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO leave_requests \
                 (tenant_id, employee_id, leave_type_id, start_date, end_date, status) \
             VALUES ($1, $2, $3, '2026-05-04', '2026-05-05', 'pending') RETURNING id",
        )
        .bind(w.a)
        .bind(legajo)
        .bind(vacation)
        .fetch_one(pool)
        .await
        .unwrap();
        requests.insert(legajo, id);
    }
    Extra { posts, requests }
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

/// The legajo sets each per-target row is checked over, for `user`: the
/// leader's active report, the employee-with-reports' report, the leader's
/// inactive report, mixed sets, oneself and the other company's report.
fn targets(w: &World, user: &AuthUser, oracle: Oracle) -> Vec<Vec<Uuid>> {
    let me = user.employee_id.expect("every situation has a legajo");
    let mut sets = vec![
        vec![w.r1],
        vec![w.r3],
        vec![w.r1x],
        vec![w.r1, w.r3],
        vec![w.r1, w.r1x],
        vec![me],
        vec![w.b_report],
    ];
    // Leave rows take active people only (a call-site rule).
    if matches!(
        oracle,
        Oracle::Managed | Oracle::Decides | Oracle::Exception | Oracle::Detail
    ) {
        sets.retain(|set| !set.contains(&w.r1x));
    }
    // Nobody decides or excepts their own request (a call-site rule).
    if matches!(
        oracle,
        Oracle::Decides | Oracle::Exception | Oracle::TimeControlNotOwn
    ) {
        sets.retain(|set| !set.contains(&me));
    }
    // One person at a time.
    if matches!(
        oracle,
        Oracle::Correct | Oracle::Decides | Oracle::Exception | Oracle::Detail
    ) {
        sets.retain(|set| set.len() == 1);
    }
    // The detail needs a request: company B has no vacation type, so only
    // A's legajos have one (B's users ask for A's: another company).
    if matches!(oracle, Oracle::Detail) {
        sets.retain(|set| set[0] != w.b_report && (user.tenant_id == w.a || set[0] != me));
    }
    sets
}

/// Today's answer of `oracle` for `who` (over `ids` for a per-target row).
async fn today(
    pool: &sqlx::PgPool,
    w: &World,
    x: &Extra,
    who: &Someone,
    oracle: Oracle,
    ids: &[Uuid],
) -> bool {
    use crate::auth::ssr::{require_any_role, require_user};
    use crate::turnos::assignment::ssr::{people, View};

    let user = &who.user;
    let gate = |roles: &'static [Role]| async move {
        in_session(pool, &who.token, || require_any_role(roles))
            .await
            .is_ok()
    };
    match oracle {
        Oracle::Gate(roles) => gate(roles).await,
        Oracle::SignedIn => in_session(pool, &who.token, require_user).await.is_ok(),
        Oracle::Legajo => {
            in_session(pool, &who.token, require_user).await.is_ok()
                && crate::leaves::ssr::linked_employee_id(user).is_ok()
        }
        Oracle::WallPost | Oracle::NewsPost => {
            let kind = if matches!(oracle, Oracle::WallPost) {
                "post"
            } else {
                "news"
            };
            crate::comms::ssr::create_post_for(
                pool,
                user,
                kind,
                "Hola",
                Some("Título".into()),
                None,
                false,
            )
            .await
            .is_ok()
        }
        Oracle::RedemptionDecide => {
            let result =
                crate::culture::ssr::decide_redemption_for(pool, user, Uuid::new_v4(), true).await;
            !matches!(result, Err(ref err)
                if crate::attendance::clock::refusal_text(err) == super::roles::DENIED)
        }
        Oracle::TimeControlGate => {
            crate::control_horario::ssr::report_at(pool, user, &control(&[]), now())
                .await
                .is_ok()
        }
        Oracle::CorrectionQueue => crate::control_horario::requests::ssr::approvals_at(pool, user)
            .await
            .is_ok(),
        Oracle::Publish => gate(LEADER).await && View::of(user).drafts(),
        Oracle::Repository => gate(LEADER).await && View::of(user).confirm_repository().is_ok(),
        Oracle::Nav(label) => {
            use crate::shell::nav::{ADMIN_NAV, COLLAB_NAV};
            let item = match label.strip_suffix(" (consola)") {
                Some(label) => ADMIN_NAV.iter().find(|item| item.label == label),
                None => COLLAB_NAV
                    .iter()
                    .chain(ADMIN_NAV)
                    .find(|item| item.label == label),
            };
            item.unwrap_or_else(|| panic!("no entry {label}"))
                .visible_to(user.role)
        }
        Oracle::Switcher => crate::shell::nav::ShellKind::Collab
            .switcher(user.role)
            .is_some(),
        Oracle::GridWrites => crate::turnos::grid::Viewer::of(Some(user)).writes(),
        Oracle::GridRepository => crate::turnos::grid::Viewer::of(Some(user)).repository(),
        Oracle::ChartBeyondArea => {
            let mine = area_of(pool, user.employee_id).await;
            let (forest, _) = crate::orgchart::ssr::org_chart(pool, user).await.unwrap();
            let mut stack: Vec<&crate::orgchart::OrgNode> = forest.iter().collect();
            let mut beyond = false;
            while let Some(node) = stack.pop() {
                beyond |= node.department_id != mine;
                stack.extend(node.children.iter());
            }
            beyond
        }
        Oracle::FeedBeyondArea(kind) => {
            let mine = area_of(pool, user.employee_id).await;
            let feed = crate::comms::ssr::feed_for(pool, user, kind).await.unwrap();
            let seen: BTreeSet<Uuid> = feed.iter().map(|post| post.id).collect();
            x.posts[&(user.tenant_id, kind)]
                .iter()
                .any(|(post, area)| *area != mine && seen.contains(post))
        }
        Oracle::ReactBeyondArea => {
            let mine = area_of(pool, user.employee_id).await;
            let (post, _) = *x.posts[&(user.tenant_id, "post")]
                .iter()
                .find(|(_, area)| *area != mine)
                .expect("a post of another área");
            let reacted = crate::comms::ssr::toggle_reaction_for(pool, user, post)
                .await
                .is_ok();
            if reacted {
                crate::comms::ssr::toggle_reaction_for(pool, user, post)
                    .await
                    .unwrap();
            }
            reacted
        }
        Oracle::ScheduleRead => {
            let seen: BTreeSet<Uuid> = people(pool, user.tenant_id, View::of(user))
                .await
                .unwrap()
                .into_iter()
                .map(|person| person.id)
                .collect();
            ids.iter().all(|id| seen.contains(id))
        }
        Oracle::ScheduleWrite => {
            let mut conn = pool.acquire().await.unwrap();
            gate(LEADER).await
                && View::of(user)
                    .confirm_writes(&mut conn, user.tenant_id, ids)
                    .await
                    .is_ok()
        }
        Oracle::TimeControl | Oracle::TimeControlNotOwn => {
            match crate::control_horario::ssr::report_at(pool, user, &control(ids), now()).await {
                Ok(report) => {
                    let rows: BTreeSet<Uuid> =
                        report.rows.iter().map(|row| row.person.id).collect();
                    ids.iter().all(|id| rows.contains(id))
                }
                Err(_) => false,
            }
        }
        Oracle::Correct => {
            let day = crate::control_horario::corrections::DayRef {
                employee: ids[0].to_string(),
                date: DAY.into(),
            };
            crate::control_horario::corrections::ssr::editor_at(pool, user, &day, now())
                .await
                .is_ok()
        }
        Oracle::Managed => {
            let managed: BTreeSet<Uuid> = crate::vacaciones::team::ssr::managed_people(pool, user)
                .await
                .unwrap()
                .into_iter()
                .map(|person| person.0)
                .collect();
            gate(LEADER).await && ids.iter().all(|id| managed.contains(id))
        }
        Oracle::Decides => {
            let id = ids[0];
            let ours: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM employees WHERE id = $1 AND tenant_id = $2)",
            )
            .bind(id)
            .bind(user.tenant_id)
            .fetch_one(pool)
            .await
            .unwrap();
            if !(gate(LEADER).await && ours) {
                return false;
            }
            let deciders = crate::leaves::approver::ssr::resolve_at(pool, user.tenant_id, id)
                .await
                .unwrap();
            crate::leaves::approver::ssr::decides(user, id, &deciders)
        }
        Oracle::Exception => {
            let managed = Box::pin(today(pool, w, x, who, Oracle::Managed, ids)).await;
            managed
                && crate::leaves::exception::grant_for(
                    user.id,
                    user.role,
                    user.employee_id,
                    ids[0],
                    Some("Motivo".into()),
                )
                .is_some()
        }
        Oracle::Detail => {
            let request = x.requests[&ids[0]];
            crate::vacaciones::detail::ssr::detail(pool, user, &request.to_string())
                .await
                .is_ok()
        }
    }
}

fn control(ids: &[Uuid]) -> crate::control_horario::ControlInput {
    crate::control_horario::ControlInput {
        date: DAY.into(),
        people: ids.iter().map(Uuid::to_string).collect(),
        ..Default::default()
    }
}

/// The resolver's answer for `row` over `ids` (or once, for a gate).
async fn resolved(pool: &sqlx::PgPool, grants: &Grants, row: &Row, ids: &[Uuid]) -> bool {
    match row.oracle {
        Oracle::Legajo | Oracle::WallPost => grants.can(row.permission, Target::Own),
        Oracle::ChartBeyondArea | Oracle::FeedBeyondArea(_) | Oracle::ReactBeyondArea => {
            grants.can(row.permission, Target::Company)
        }
        oracle if oracle.per_target() => {
            let mut conn = pool.acquire().await.unwrap();
            let mut all = !ids.is_empty();
            for id in ids {
                let own = row.own.is_some_and(|own| {
                    Some(*id) == grants.legajo() && grants.can(own, Target::Own)
                });
                all &= own
                    || reaches(&mut conn, grants, row.permission, &[*id])
                        .await
                        .unwrap();
            }
            // A set is reached whole or not at all.
            if row.own.is_none() {
                assert_eq!(
                    all,
                    reaches(&mut conn, grants, row.permission, ids)
                        .await
                        .unwrap()
                );
            }
            all
        }
        _ => grants.holds(row.permission),
    }
}

/// Whether `permission` is one Líder holds by default (the ones (a) and
/// (b) are about).
fn leaders(permission: P) -> bool {
    permission.default_for(SystemRole::Leader)
}

/// The named difference a cell may show, if any.
fn named(situation: Situation, row: &Row, today: bool, resolved: bool) -> Option<&'static str> {
    if today == resolved {
        return None;
    }
    match (situation, today, resolved) {
        (Situation::StoredLeaderWithoutReports, true, false) if leaders(row.permission) => {
            Some("a")
        }
        (Situation::EmployeeWithReports, false, true) if leaders(row.permission) => Some("b"),
        (
            Situation::Leader | Situation::StoredLeaderWithoutReports | Situation::OtherLeader,
            false,
            true,
        ) if row.own == Some(P::ScheduleOwn) => Some("c"),
        _ => Some("unexpected"),
    }
}

#[sqlx::test]
async fn default_grants_decide_as_todays_guards(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    let x = extra(&pool, &w).await;
    let rows = inventory();
    // Every permission of the catalogue is some row's.
    let covered: BTreeSet<P> = rows.iter().map(|row| row.permission).collect();
    let missing: Vec<&str> = P::all()
        .filter(|p| !covered.contains(p))
        .map(|p| p.key())
        .collect();
    assert!(
        missing.is_empty(),
        "permissions without a guard: {missing:?}"
    );

    let mut cells = 0usize;
    let mut differences: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for situation in Situation::ALL {
        let who = w.get(situation);
        let grants = resolve(&pool, &who.user).await.unwrap();
        for row in &rows {
            let sets = if row.oracle.per_target() {
                targets(&w, &who.user, row.oracle)
            } else {
                vec![Vec::new()]
            };
            for ids in sets {
                let was = today(&pool, &w, &x, who, row.oracle, &ids).await;
                let is = resolved(&pool, &grants, row, &ids).await;
                cells += 1;
                if let Some(name) = named(situation, row, was, is) {
                    differences.entry(name).or_default().push(format!(
                        "{situation:?} · {} · {ids:?}: today {was}, resolver {is}",
                        row.site
                    ));
                }
            }
        }
    }
    let unexpected = differences.remove("unexpected").unwrap_or_default();
    assert!(
        unexpected.is_empty(),
        "differences that are not (a), (b) or (c):\n{}",
        unexpected.join("\n")
    );
    let count = |name: &str| differences.get(name).map_or(0, Vec::len);
    println!(
        "{} rows × {} situations = {cells} cells; (a) {}, (b) {}, (c) {}",
        rows.len(),
        Situation::ALL.len(),
        count("a"),
        count("b"),
        count("c")
    );
    assert!(count("a") > 0 && count("b") > 0 && count("c") > 0);
    // (a) is every Líder gate of the stored leader without reports, and
    // (b) every one of the employee with reports: whole, not partial.
    for (name, situation) in [
        ("a", Situation::StoredLeaderWithoutReports),
        ("b", Situation::EmployeeWithReports),
    ] {
        let who = w.get(situation);
        let grants = resolve(&pool, &who.user).await.unwrap();
        for p in P::all().filter(|p| leaders(*p)) {
            assert_eq!(
                grants.holds(p),
                name == "b",
                "{name}: {} for {situation:?}",
                p.key()
            );
        }
    }
}

/// The Líder permissions reach exactly the direct reports in each
/// situation, with the default grants (the sets the per-target rows use).
#[sqlx::test]
async fn leaders_reach_their_direct_reports_only(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    for (situation, reports) in [
        (Situation::Admin, vec![]),
        (Situation::Leader, vec![w.r1, w.r1x]),
        (Situation::StoredLeaderWithoutReports, vec![]),
        (Situation::EmployeeWithReports, vec![w.r3]),
        (Situation::Plain, vec![]),
        (Situation::OtherAdmin, vec![]),
        (Situation::OtherLeader, vec![w.b_report]),
    ] {
        let grants = resolve(&pool, &w.get(situation).user).await.unwrap();
        let reports: BTreeSet<Uuid> = reports.into_iter().collect();
        assert_eq!(grants.reports(), &reports, "{situation:?}");
        for p in P::all().filter(|p| p.info().reach == Reach::Team && leaders(*p)) {
            for id in [w.r1, w.r1x, w.r3, w.lead, w.b_report] {
                let expected = grants.has_role(SystemRole::Admin) || reports.contains(&id);
                assert_eq!(
                    grants.can(p, Target::People(&[id])),
                    expected,
                    "{situation:?} {}",
                    p.key()
                );
            }
        }
    }
}
