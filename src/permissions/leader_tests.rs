//! The three named differences of `super` (T9 of
//! `odd/tasks/usuarios-roles-ajustes.md`, steps 3 to 5), pinned as intended
//! now that the Líder guards ask the resolver (S16 and S17, confirmed by
//! the user on 15/12):
//!
//! - (a) a stored leader without an active direct report loses the Líder
//!   abilities: the pages refuse and their entries and controls are gone;
//! - (b) a stored employee with an active direct report gains them over
//!   that report;
//! - (c) a leader sees their own published schedule beside the team's.
//!
//! Each module's part sits under its heading; the row-by-row verdicts are
//! in `super::characterization_tests`.

use uuid::Uuid;

use super::catalogue::Permission as P;
use super::roles::DENIED;
use super::tests::{in_session, refusal, Situation, World};

/// A rule of the schedule of `legajo` on `day` (a rest day), published or
/// a draft.
async fn rest(pool: &sqlx::PgPool, legajo: Uuid, day: &str, published: bool) {
    sqlx::query(
        "INSERT INTO shift_entry_rules \
             (tenant_id, employee_id, start_date, kind, frequency, published_at) \
         SELECT tenant_id, id, $2::date, 'rest', 'once', \
                CASE WHEN $3 THEN now() END FROM employees WHERE id = $1",
    )
    .bind(legajo)
    .bind(day)
    .bind(published)
    .execute(pool)
    .await
    .unwrap();
}

/// What the shell brings for `situation` (`panel_session`).
async fn held(pool: &sqlx::PgPool, w: &World, situation: Situation) -> super::Held {
    match in_session(pool, &w.get(situation).token, crate::shell::panel_session).await {
        Ok(Some((_, _, held))) => held,
        other => panic!("{situation:?}: no panel session: {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// Turnos (step 3)
// ---------------------------------------------------------------------------

/// The ids of the people of the week of 2026-03-02 that `situation` reads,
/// and the week.
async fn week(
    pool: &sqlx::PgPool,
    w: &World,
    situation: Situation,
) -> crate::turnos::schedule::ScheduleRange {
    in_session(pool, &w.get(situation).token, || {
        crate::turnos::assignment::schedule_week("2026-03-02".into())
    })
    .await
    .unwrap()
}

fn ids(range: &crate::turnos::schedule::ScheduleRange) -> std::collections::BTreeSet<Uuid> {
    range.people.iter().map(|person| person.id).collect()
}

/// (c): the leader's week is their team, drafts included, and their own
/// published row (never a draft of theirs, which only RR.HH. sees); the
/// counter of pending changes is the team's. Their own row is read-only.
#[sqlx::test]
async fn c_a_leader_sees_their_own_published_schedule_beside_the_team(pool: sqlx::PgPool) {
    use std::collections::BTreeSet;

    let w = World::build(&pool).await;
    rest(&pool, w.lead, "2026-03-03", true).await;
    rest(&pool, w.lead, "2026-03-04", false).await;
    rest(&pool, w.r1, "2026-03-04", false).await;
    let day = |text: &str| chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap();

    let range = week(&pool, &w, Situation::Leader).await;
    assert_eq!(ids(&range), BTreeSet::from([w.lead, w.r1, w.r1x]));
    assert_eq!(range.own, Some(w.lead), "their own row is marked");
    assert!(range.day(w.lead, day("2026-03-03")).unwrap().rest);
    assert!(
        !range.day(w.lead, day("2026-03-04")).unwrap().rest,
        "a draft of their own never reaches them"
    );
    assert!(range.day(w.r1, day("2026-03-04")).unwrap().rest);
    assert_eq!(range.drafts, 1, "the team's pending changes only");

    // A collaborator: their own published row, nobody else.
    let range = week(&pool, &w, Situation::Plain).await;
    assert_eq!(ids(&range), BTreeSet::from([w.r1]));
    assert!(!range.day(w.r1, day("2026-03-04")).unwrap().rest);
    assert_eq!(range.drafts, 0);

    // RR.HH.: the company, drafts included, and nothing is marked
    // read-only.
    let range = week(&pool, &w, Situation::Admin).await;
    assert!(ids(&range).is_superset(&BTreeSet::from([w.lead, w.r1, w.r3, w.admin_legajo])));
    assert_eq!(range.own, None);
    assert!(range.day(w.lead, day("2026-03-04")).unwrap().rest);
}

/// (a) in Turnos: the stored leader without an active report reads only
/// their own row, writes nobody's schedule and the grid offers them no
/// control of the team.
#[sqlx::test]
async fn a_a_stored_leader_without_reports_loses_the_schedule_of_a_team(pool: sqlx::PgPool) {
    use crate::turnos::grid::Viewer;
    use std::collections::BTreeSet;

    let w = World::build(&pool).await;
    let lone = w.get(Situation::StoredLeaderWithoutReports);
    assert_eq!(
        ids(&week(&pool, &w, Situation::StoredLeaderWithoutReports).await),
        BTreeSet::from([w.lone])
    );
    let input = crate::turnos::schedule::RestDayInput {
        employee_ids: vec![w.r1.to_string()],
        date: "2026-03-05".into(),
        ..Default::default()
    };
    let written = in_session(&pool, &lone.token, || {
        crate::turnos::assignment::assign_rest_day(input.clone())
    })
    .await;
    assert_eq!(refusal(written), DENIED);
    let published = in_session(
        &pool,
        &lone.token,
        crate::turnos::assignment::publish_schedule,
    )
    .await;
    assert_eq!(refusal(published), DENIED);
    let viewer = Viewer::of(&held(&pool, &w, Situation::StoredLeaderWithoutReports).await);
    assert_eq!(viewer, Viewer::PERSON);
}

/// (b) in Turnos: the stored employee with an active report writes and
/// publishes that report's schedule (never anybody else's) and the grid
/// offers them the team's controls.
#[sqlx::test]
async fn b_a_stored_employee_with_a_report_gains_the_schedule_of_the_team(pool: sqlx::PgPool) {
    use crate::turnos::grid::Viewer;

    let w = World::build(&pool).await;
    let boss = w.get(Situation::EmployeeWithReports);
    let rest_of = |legajo: Uuid| crate::turnos::schedule::RestDayInput {
        employee_ids: vec![legajo.to_string()],
        date: "2026-03-05".into(),
        ..Default::default()
    };
    let written = in_session(&pool, &boss.token, || {
        crate::turnos::assignment::assign_rest_day(rest_of(w.r3))
    })
    .await;
    assert_eq!(written.unwrap(), 1);
    let refused = in_session(&pool, &boss.token, || {
        crate::turnos::assignment::assign_rest_day(rest_of(w.r1))
    })
    .await;
    assert_eq!(refusal(refused), DENIED);
    let published = in_session(
        &pool,
        &boss.token,
        crate::turnos::assignment::publish_schedule,
    )
    .await;
    assert_eq!(published.unwrap(), 1);
    let viewer = Viewer::of(&held(&pool, &w, Situation::EmployeeWithReports).await);
    assert_eq!(viewer, Viewer::LEADER);
    assert!(held(&pool, &w, Situation::EmployeeWithReports)
        .await
        .has(P::ShiftCatalogView));
}

// ---------------------------------------------------------------------------
// Control horario (step 4)
// ---------------------------------------------------------------------------

/// The labels of the collaborator navigation `situation` sees.
async fn nav(pool: &sqlx::PgPool, w: &World, situation: Situation) -> Vec<&'static str> {
    let held = held(pool, w, situation).await;
    crate::shell::items_for(w.get(situation).user.role, &held)
        .iter()
        .map(|item| item.label)
        .collect()
}

/// The time control of 2026-03-02 for `situation`.
async fn time_control(
    pool: &sqlx::PgPool,
    w: &World,
    situation: Situation,
) -> Result<crate::control_horario::ControlReport, leptos::prelude::ServerFnError> {
    in_session(pool, &w.get(situation).token, || {
        crate::control_horario::time_control(crate::control_horario::ControlInput {
            date: "2026-03-02".into(),
            ..Default::default()
        })
    })
    .await
}

/// (a) in Control horario: the stored leader without an active report is
/// refused the page, the day editor and the corrections to decide, and the
/// entry is gone from their navigation.
#[sqlx::test]
async fn a_a_stored_leader_without_reports_loses_the_time_control(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    let lone = w.get(Situation::StoredLeaderWithoutReports);
    assert_eq!(
        refusal(time_control(&pool, &w, Situation::StoredLeaderWithoutReports).await),
        DENIED
    );
    let opened = in_session(&pool, &lone.token, || {
        crate::control_horario::corrections::open_day(crate::control_horario::corrections::DayRef {
            employee: w.r1.to_string(),
            date: "2026-03-02".into(),
        })
    })
    .await;
    assert_eq!(refusal(opened), DENIED);
    let queue = in_session(
        &pool,
        &lone.token,
        crate::control_horario::requests::approvals,
    )
    .await;
    assert_eq!(refusal(queue), DENIED);
    assert!(!nav(&pool, &w, Situation::StoredLeaderWithoutReports)
        .await
        .contains(&"Control horario"));
}

/// (b) in Control horario: the stored employee with an active report sees
/// that report's time control (never themselves nor anybody else), opens
/// their day and decides their corrections, and has the entry.
#[sqlx::test]
async fn b_a_stored_employee_with_a_report_gains_the_time_control(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    let boss = w.get(Situation::EmployeeWithReports);
    let report = time_control(&pool, &w, Situation::EmployeeWithReports)
        .await
        .unwrap();
    let rows: Vec<Uuid> = report.rows.iter().map(|row| row.person.id).collect();
    assert_eq!(rows, [w.r3]);
    let open = |legajo: Uuid| {
        crate::control_horario::corrections::open_day(crate::control_horario::corrections::DayRef {
            employee: legajo.to_string(),
            date: "2026-03-02".into(),
        })
    };
    assert!(in_session(&pool, &boss.token, || open(w.r3)).await.is_ok());
    assert_eq!(
        refusal(in_session(&pool, &boss.token, || open(w.r1)).await),
        DENIED
    );
    let queue = in_session(
        &pool,
        &boss.token,
        crate::control_horario::requests::approvals,
    )
    .await;
    assert!(queue.is_ok());
    assert!(nav(&pool, &w, Situation::EmployeeWithReports)
        .await
        .contains(&"Control horario"));
}

// ---------------------------------------------------------------------------
// Vacaciones (step 5) and S19
// ---------------------------------------------------------------------------

use super::catalogue::SystemRole;
use super::characterization_tests::{pending_leave, save_role};

/// Rejects (without a reason) the request `request` as `situation`: the
/// permission error when they may not decide it, the reason's otherwise.
async fn decide(
    pool: &sqlx::PgPool,
    w: &World,
    situation: Situation,
    request: Uuid,
) -> Result<(), leptos::prelude::ServerFnError> {
    in_session(pool, &w.get(situation).token, || {
        crate::leaves::decide_leave(request.to_string(), "false".into(), None)
    })
    .await
}

/// Whether `situation` may decide `request` (past the authority, the
/// missing reason is what refuses it).
async fn decides(pool: &sqlx::PgPool, w: &World, situation: Situation, request: Uuid) -> bool {
    match decide(pool, w, situation, request).await {
        Ok(()) => true,
        Err(err) => {
            // Refused (the permission error, or one's own request), or let
            // through to the reason the rejection lacks.
            let text = crate::attendance::clock::refusal_text(&err);
            let own = "No podés resolver tu propia solicitud.";
            assert!(
                [DENIED, own, crate::leaves::reasons::REJECTION_REQUIRED].contains(&text.as_str()),
                "{situation:?}: {text}"
            );
            text == crate::leaves::reasons::REJECTION_REQUIRED
        }
    }
}

/// The requesters of the team list `situation` reads.
async fn listed(
    pool: &sqlx::PgPool,
    w: &World,
    situation: Situation,
) -> Result<std::collections::BTreeSet<Uuid>, leptos::prelude::ServerFnError> {
    in_session(
        pool,
        &w.get(situation).token,
        crate::vacaciones::team::team_leave_requests,
    )
    .await
    .map(|rows| rows.iter().map(|row| row.request.requester_id).collect())
}

/// Names the account of `situation` approver of `legajo`'s requests (a
/// rule for the person, as RR.HH. sets it in the console).
async fn name_approver(pool: &sqlx::PgPool, w: &World, situation: Situation, legajo: Uuid) {
    sqlx::query(
        "INSERT INTO leave_approver_rules (tenant_id, scope, employee_id, approver_user_id) \
         VALUES ($1, 'employee', $2, $3)",
    )
    .bind(w.a)
    .bind(legajo)
    .bind(w.get(situation).user.id)
    .execute(pool)
    .await
    .unwrap();
}

/// (a) in Vacaciones: the stored leader without an active report decides
/// nobody's request, reads no team and has no "Aprobaciones".
#[sqlx::test]
async fn a_a_stored_leader_without_reports_loses_the_approvals(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    let r1 = pending_leave(&pool, w.r1).await;
    assert!(!decides(&pool, &w, Situation::StoredLeaderWithoutReports, r1).await);
    assert_eq!(
        refusal(listed(&pool, &w, Situation::StoredLeaderWithoutReports).await),
        DENIED
    );
    let lone = w.get(Situation::StoredLeaderWithoutReports);
    let balances = in_session(
        &pool,
        &lone.token,
        crate::vacaciones::team::team_leave_balances,
    )
    .await;
    assert_eq!(refusal(balances), DENIED);
    assert!(!nav(&pool, &w, Situation::StoredLeaderWithoutReports)
        .await
        .contains(&"Aprobaciones"));
}

/// (b) in Vacaciones: the stored employee with an active report reads that
/// report's requests and balances and is step 3 of the approver chain for
/// them: the chain names them and they decide; before, it fell to RR.HH.
#[sqlx::test]
async fn b_a_stored_employee_with_a_report_decides_at_step_3(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    let r3 = pending_leave(&pool, w.r3).await;
    let r1 = pending_leave(&pool, w.r1).await;
    let deciders = crate::leaves::approver::ssr::resolve_at(&pool, w.a, w.r3)
        .await
        .unwrap();
    let boss = &w.get(Situation::EmployeeWithReports).user;
    assert_eq!(deciders.users, [boss.id], "step 3 names them");
    assert_eq!(deciders.name, "beto@a.dev Prueba");
    assert!(decides(&pool, &w, Situation::EmployeeWithReports, r3).await);
    assert!(!decides(&pool, &w, Situation::EmployeeWithReports, r1).await);
    assert_eq!(
        listed(&pool, &w, Situation::EmployeeWithReports)
            .await
            .unwrap(),
        [w.r3].into_iter().collect()
    );
    assert!(nav(&pool, &w, Situation::EmployeeWithReports)
        .await
        .contains(&"Aprobaciones"));
}

/// S19 (the user's decision of 15/12, «Estar nombrado alcanza para
/// aprobar»): a person RR.HH. names approver decides exactly the requests
/// the chain assigns them, without being Líder, and that opens nothing
/// else: not another request, not a team, not the time control.
#[sqlx::test]
async fn s19_a_named_approver_decides_what_the_chain_assigns_and_nothing_else(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    let r3 = pending_leave(&pool, w.r3).await;
    let r1 = pending_leave(&pool, w.r1).await;
    let named = Situation::StoredLeaderWithoutReports;
    assert!(!decides(&pool, &w, named, r3).await, "not named yet");
    name_approver(&pool, &w, named, w.r3).await;

    // What deciding needs: the request, in the list and in its detail.
    assert!(decides(&pool, &w, named, r3).await);
    assert_eq!(
        listed(&pool, &w, named).await.unwrap(),
        [w.r3].into_iter().collect()
    );
    let token = &w.get(named).token;
    let detail = |id: Uuid| crate::vacaciones::detail::leave_request_detail(id.to_string());
    assert!(in_session(&pool, token, || detail(r3)).await.is_ok());
    assert!(nav(&pool, &w, named).await.contains(&"Aprobaciones"));

    // Nothing else: another request, a team, the time control, shifts.
    assert!(!decides(&pool, &w, named, r1).await);
    assert!(in_session(&pool, token, || detail(r1)).await.is_err());
    for refused in [
        refusal(in_session(&pool, token, crate::vacaciones::team::team_leave_balances).await),
        refusal(
            in_session(&pool, token, || {
                crate::vacaciones::absences::team_absence_calendar(String::new(), String::new())
            })
            .await,
        ),
        refusal(
            in_session(&pool, token, || {
                crate::vacaciones::team::create_leave_request_for(
                    w.r3.to_string(),
                    Default::default(),
                    None,
                )
            })
            .await,
        ),
        refusal(
            in_session(&pool, token, || {
                crate::leaves::annul::annul_leave(r3.to_string(), None)
            })
            .await,
        ),
        refusal(time_control(&pool, &w, named).await),
        refusal(in_session(&pool, token, crate::control_horario::requests::approvals).await),
        refusal(in_session(&pool, token, crate::turnos::assignment::publish_schedule).await),
    ] {
        assert_eq!(refused, DENIED);
    }
    let labels = nav(&pool, &w, named).await;
    assert!(!labels.contains(&"Control horario"), "{labels:?}");

    // A substitute in force decides for the approver they replace, and the
    // approver does not while it lasts.
    let today = crate::leaves::clock::today(&pool, w.a).await.unwrap();
    sqlx::query(
        "INSERT INTO leave_approver_substitutes \
             (tenant_id, approver_user_id, substitute_user_id, from_date, to_date) \
         VALUES ($1, $2, $3, $4, $4)",
    )
    .bind(w.a)
    .bind(w.get(named).user.id)
    .bind(w.get(Situation::Plain).user.id)
    .bind(today)
    .execute(&pool)
    .await
    .unwrap();
    assert!(decides(&pool, &w, Situation::Plain, r3).await);
    assert!(!decides(&pool, &w, named, r3).await);
    assert!(!decides(&pool, &w, Situation::Plain, r1).await, "their own");
}

/// S19: a substitute holds the gate only while their range is in force,
/// as the chain reads it: one whose range starts in the future does not
/// hold `vacaciones.decidir` yet and has no "Aprobaciones"; one in force
/// does.
#[sqlx::test]
async fn s19_a_substitute_holds_the_gate_only_while_their_range_is_in_force(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    let today = crate::leaves::clock::today(&pool, w.a).await.unwrap();
    let substitute = |from: chrono::NaiveDate, to: chrono::NaiveDate| {
        sqlx::query(
            "INSERT INTO leave_approver_substitutes \
                 (tenant_id, approver_user_id, substitute_user_id, from_date, to_date) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(w.a)
        .bind(w.get(Situation::Leader).user.id)
        .bind(w.get(Situation::Plain).user.id)
        .bind(from)
        .bind(to)
        .execute(&pool)
    };
    let plain = Situation::Plain;
    assert!(!held(&pool, &w, plain).await.has(P::LeaveDecide));

    substitute(today + chrono::Days::new(7), today + chrono::Days::new(14))
        .await
        .unwrap();
    assert!(!held(&pool, &w, plain).await.has(P::LeaveDecide), "not yet");
    assert!(!nav(&pool, &w, plain).await.contains(&"Aprobaciones"));

    substitute(today, today).await.unwrap();
    assert!(held(&pool, &w, plain).await.has(P::LeaveDecide), "in force");
    assert!(nav(&pool, &w, plain).await.contains(&"Aprobaciones"));
}

/// S19 with the grants: a leader decides their reports' requests
/// (`vacaciones.decidir`), never anyone else's unless named; revoking the
/// permission from Líder takes that away (the chain falls to RR.HH.), and a
/// person RR.HH. named keeps deciding what they were named for: the
/// nomination is RR.HH.'s own, explicit grant (`vacaciones.aprobadores`,
/// Administrador's alone).
#[sqlx::test]
async fn s19_revoking_decidir_from_lider_keeps_the_named_approvers(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    let admin = w.get(Situation::Admin).user.clone();
    let r1 = pending_leave(&pool, w.r1).await;
    let r3 = pending_leave(&pool, w.r3).await;
    // Not named for r3 (Tecnología, not their report): never.
    assert!(decides(&pool, &w, Situation::Leader, r1).await);
    assert!(!decides(&pool, &w, Situation::Leader, r3).await);
    // Named for r3: the leader decides it too.
    name_approver(&pool, &w, Situation::Leader, w.r3).await;
    assert!(decides(&pool, &w, Situation::Leader, r3).await);

    let defaults: Vec<P> = P::all()
        .filter(|p| p.default_for(SystemRole::Leader))
        .collect();
    let rest: Vec<P> = defaults
        .iter()
        .copied()
        .filter(|p| *p != P::LeaveDecide)
        .collect();
    save_role(&pool, &admin, SystemRole::Leader, &rest).await;
    // Their report's request: no more (the chain names RR.HH.).
    assert!(!decides(&pool, &w, Situation::Leader, r1).await);
    let deciders = crate::leaves::approver::ssr::resolve_at(&pool, w.a, w.r1)
        .await
        .unwrap();
    assert_eq!(deciders.name, crate::leaves::approver::HR_LABEL);
    // What RR.HH. named them for: still.
    assert!(decides(&pool, &w, Situation::Leader, r3).await);
    save_role(&pool, &admin, SystemRole::Leader, &defaults).await;
    assert!(decides(&pool, &w, Situation::Leader, r1).await);
}

/// The two Líder permissions that are off by default, granted: the leader
/// loads a request with a start in the past and RR.HH.'s exception to a
/// blocked date for their direct reports, and for nobody else.
#[sqlx::test]
async fn the_permissions_off_by_default_granted_to_lider_reach_direct_reports_only(
    pool: sqlx::PgPool,
) {
    use crate::leaves::LeaveRequestInput;

    let w = World::build(&pool).await;
    let admin = w.get(Situation::Admin).user.clone();
    let leader = w.get(Situation::Leader);
    let today = crate::leaves::clock::today(&pool, w.a).await.unwrap();
    let day = |offset: i64| (today + chrono::Duration::days(offset)).to_string();
    let permiso: String = sqlx::query_scalar(
        "SELECT code FROM leave_types WHERE tenant_id = $1 AND NOT deducts_balance \
           AND unit = 'days' AND visible AND archived_at IS NULL ORDER BY code LIMIT 1",
    )
    .bind(w.a)
    .fetch_one(&pool)
    .await
    .unwrap();
    let past = |code: &str| LeaveRequestInput {
        leave_type_code: code.to_owned(),
        start_date: day(-3),
        end_date: day(-3),
        ..Default::default()
    };
    // A blocked date at "impide pedir", far ahead.
    sqlx::query(
        "INSERT INTO leave_blocked_dates (tenant_id, name, start_date, end_date, level) \
         VALUES ($1, 'Cierre', '2030-03-04', '2030-03-05', 'block')",
    )
    .bind(w.a)
    .execute(&pool)
    .await
    .unwrap();
    let blocked = LeaveRequestInput {
        leave_type_code: "vacaciones".into(),
        start_date: "2030-03-04".into(),
        end_date: "2030-03-04".into(),
        ..Default::default()
    };
    let load = |legajo: Uuid, input: LeaveRequestInput, exception: Option<&str>| {
        let exception = exception.map(str::to_owned);
        in_session(&pool, &leader.token, move || {
            crate::vacaciones::team::create_leave_request_for(legajo.to_string(), input, exception)
        })
    };

    // Off by default: refused for the reason, as before.
    assert_eq!(
        refusal(load(w.r1, past(&permiso), None).await),
        crate::leaves::create::PAST_DATES
    );
    let message = refusal(load(w.r1, blocked.clone(), Some("Viaje")).await);
    assert_ne!(message, DENIED);
    assert!(message.contains("Cierre"), "{message}");

    let mut granted: Vec<P> = P::all()
        .filter(|p| p.default_for(SystemRole::Leader))
        .collect();
    granted.extend([P::LeavePastDates, P::LeaveException]);
    save_role(&pool, &admin, SystemRole::Leader, &granted).await;
    // Their direct report: both.
    assert!(load(w.r1, past(&permiso), None).await.is_ok());
    let id = load(w.r1, blocked.clone(), Some("Viaje")).await.unwrap();
    let reason: Option<String> =
        sqlx::query_scalar("SELECT exception_reason FROM leave_requests WHERE id = $1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(reason.as_deref(), Some("Viaje"));
    // Anybody else: the permission error, whatever they send.
    assert_eq!(refusal(load(w.r3, past(&permiso), None).await), DENIED);
    assert_eq!(
        refusal(load(w.r3, blocked.clone(), Some("Viaje")).await),
        DENIED
    );
    // The screens offer the exception to who holds it.
    let team = in_session(
        &pool,
        &leader.token,
        crate::vacaciones::team::team_leave_balances,
    )
    .await
    .unwrap();
    assert!(team.may_except);
}

/// Revoking `vacaciones.ver_equipo` and `vacaciones.decidir` together
/// leaves the leader without the list and the detail of their reports'
/// requests (deciding opened them while it was held); revoking
/// `vacaciones.decidir` and `vacaciones.anular` takes the row actions away.
#[sqlx::test]
async fn without_seeing_or_deciding_the_team_the_list_and_its_actions_go(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    let admin = w.get(Situation::Admin).user.clone();
    let leader = w.get(Situation::Leader);
    let r1 = pending_leave(&pool, w.r1).await;
    let defaults: Vec<P> = P::all()
        .filter(|p| p.default_for(SystemRole::Leader))
        .collect();
    let without = |gone: &[P]| -> Vec<P> {
        defaults
            .iter()
            .copied()
            .filter(|p| !gone.contains(p))
            .collect()
    };
    let rows = || {
        in_session(
            &pool,
            &leader.token,
            crate::vacaciones::team::team_leave_requests,
        )
    };
    let row = rows().await.unwrap();
    assert!(row.iter().any(|row| row.request.id == r1 && row.can_decide));

    save_role(
        &pool,
        &admin,
        SystemRole::Leader,
        &without(&[P::LeaveDecide]),
    )
    .await;
    let row = rows().await.unwrap();
    assert!(row
        .iter()
        .any(|row| row.request.id == r1 && !row.can_decide));

    // An approved request: annulling it follows `vacaciones.anular`.
    sqlx::query("UPDATE leave_requests SET status = 'approved' WHERE id = $1")
        .bind(r1)
        .execute(&pool)
        .await
        .unwrap();
    save_role(&pool, &admin, SystemRole::Leader, &defaults).await;
    assert!(rows()
        .await
        .unwrap()
        .iter()
        .any(|row| row.request.id == r1 && row.can_annul));
    save_role(
        &pool,
        &admin,
        SystemRole::Leader,
        &without(&[P::LeaveAnnul]),
    )
    .await;
    assert!(rows()
        .await
        .unwrap()
        .iter()
        .any(|row| row.request.id == r1 && !row.can_annul));

    save_role(
        &pool,
        &admin,
        SystemRole::Leader,
        &without(&[P::LeaveTeam, P::LeaveDecide]),
    )
    .await;
    assert_eq!(refusal(rows().await), DENIED);
    let detail = in_session(&pool, &leader.token, || {
        crate::vacaciones::detail::leave_request_detail(r1.to_string())
    })
    .await;
    assert!(detail.is_err());
    assert!(!nav(&pool, &w, Situation::Leader)
        .await
        .contains(&"Aprobaciones"));
}
