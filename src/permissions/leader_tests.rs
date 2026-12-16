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
