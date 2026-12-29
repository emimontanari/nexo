//! A leader writes the schedule of their team (S15 of
//! `odd/tasks/asistencia.md`, T5c: "El líder también, en su equipo"),
//! through the real endpoints, over the fixed week of [`super::company`]:
//! Leo leads Ana and Bruno; Carla is nobody's report and Paula is RR.HH.
//!
//! - Every schedule write a leader calls for their direct reports lands as
//!   a draft, exactly as RR.HH.'s does.
//! - Anything that reaches somebody else — a person outside the team, the
//!   leader themselves, another company's legajo, or a list that mixes one
//!   of them with the team — is refused whole with "No tenés permisos para
//!   esta acción." and writes nothing.
//! - "Publicar (n)" of a leader counts their team's pending changes and
//!   publishing publishes exactly those.
//! - The repository stays RR.HH.'s: a leader neither arms a shift from
//!   scratch nor edits a shift's own fields.
//! - A collaborator is refused every write.

use super::copy_tests::{duplicate_fields, foreign, paste_fields};
use super::*;
use crate::turnos::copy::{DuplicateSchedule, PasteSchedule, PreviewDuplicate};

const DENIED: &str = "No tenés permisos para esta acción.";

/// Every stored row of the schedule and of the repository, of every
/// company, so a refusal can be proven to leave nothing behind.
async fn everything(pool: &sqlx::PgPool) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT * FROM ( \
           SELECT concat_ws('|', 'entry', tenant_id, id, employee_id, start_date, kind, \
                            shift_id, frequency, until_date, include_holidays, removes, \
                            replaces_id, published_at IS NULL) AS line FROM shift_entry_rules \
           UNION ALL \
           SELECT concat_ws('|', 'assignment', tenant_id, id, employee_id, pattern_id, \
                            start_date, repeat_cycle, until_date, include_holidays, removes, \
                            replaces_id, published_at IS NULL) \
           FROM shift_pattern_assignments \
           UNION ALL \
           SELECT concat_ws('|', 'shift', tenant_id, id, name, color, description, 
                            archived_at IS NULL) \
           FROM shifts \
         ) rows ORDER BY line",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

/// The unpublished rows of `employee_id`.
async fn drafts_of(pool: &sqlx::PgPool, employee_id: Uuid) -> i64 {
    sqlx::query_scalar(
        "SELECT (SELECT COUNT(*) FROM shift_entry_rules \
                 WHERE employee_id = $1 AND published_at IS NULL) \
              + (SELECT COUNT(*) FROM shift_pattern_assignments \
                 WHERE employee_id = $1 AND published_at IS NULL)",
    )
    .bind(employee_id)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// The rows of `employees`, to prove a leader's writes never touch them.
async fn rows_of(pool: &sqlx::PgPool, employees: &[Uuid]) -> Vec<String> {
    everything(pool)
        .await
        .into_iter()
        .filter(|line| employees.iter().any(|id| line.contains(&id.to_string())))
        .collect()
}

/// Sends `body` to `path` and expects it to be accepted; returns the
/// answer.
async fn accepted(app: &axum::Router, session: &str, path: &str, body: &str) -> String {
    let (status, _, said) = post(app, path, body, Some(session)).await;
    assert_eq!(status, StatusCode::OK, "{path}: {said}");
    said
}

/// Sends `body` to `path` and expects the refusal `message`.
async fn refused(app: &axum::Router, session: &str, path: &str, body: &str, message: &str) {
    let (status, _, said) = post(app, path, body, Some(session)).await;
    assert_eq!(
        status,
        crate::refusals::status_of(message),
        "{path} {body}: {said}"
    );
    assert!(said.contains(message), "{path} {body}: {said}");
}

/// The fields of an `AssignRestDay` request for `people` on `day`.
fn rest_fields(people: &[Uuid], day: &str) -> String {
    let mut pairs: Vec<(String, String)> = Vec::new();
    for (index, id) in people.iter().enumerate() {
        pairs.push((format!("input[employee_ids][{index}]"), id.to_string()));
    }
    pairs.push(("input[date]".into(), day.into()));
    pairs.push(("input[frequency]".into(), String::new()));
    pairs.push(("input[until]".into(), String::new()));
    form_pairs(&pairs)
}

/// The fields of a `ClearScheduledDay` request for `people` on `day`.
fn clear_fields(people: &[Uuid], day: &str) -> String {
    let mut pairs: Vec<(String, String)> = Vec::new();
    for (index, id) in people.iter().enumerate() {
        pairs.push((format!("input[employee_ids][{index}]"), id.to_string()));
    }
    pairs.push(("input[date]".into(), day.into()));
    form_pairs(&pairs)
}

/// The fields of an `AssignPattern` request for `people` from `day`.
fn pattern_fields(people: &[Uuid], pattern: Uuid, day: &str) -> String {
    let mut pairs: Vec<(String, String)> = Vec::new();
    for (index, id) in people.iter().enumerate() {
        pairs.push((format!("input[employee_ids][{index}]"), id.to_string()));
    }
    pairs.push(("input[details][start_date]".into(), day.into()));
    pairs.push(("input[details][pattern_id]".into(), pattern.to_string()));
    pairs.push(("input[details][repeat]".into(), "true".into()));
    pairs.push(("input[details][until]".into(), String::new()));
    pairs.push(("input[details][include_holidays]".into(), "false".into()));
    form_pairs(&pairs)
}

/// A repository shift on `day`, once.
fn once(shift: Uuid, day: &str) -> ShiftEntryDetails {
    ShiftEntryDetails {
        date: day.into(),
        shift_id: shift.to_string(),
        new_shift: None,
        frequency: String::new(),
        until: String::new(),
        include_holidays: false,
    }
}

/// The rule of `employee_id` starting on `day` (published or not).
async fn entry_on(pool: &sqlx::PgPool, employee_id: Uuid, day: &str) -> Uuid {
    sqlx::query_scalar(
        "SELECT id FROM shift_entry_rules \
         WHERE employee_id = $1 AND start_date = $2 AND replaces_id IS NULL",
    )
    .bind(employee_id)
    .bind(date(day))
    .fetch_one(pool)
    .await
    .unwrap()
}

/// The pattern assignment of `employee_id`.
async fn assignment_of(pool: &sqlx::PgPool, employee_id: Uuid) -> Uuid {
    sqlx::query_scalar(
        "SELECT id FROM shift_pattern_assignments \
         WHERE employee_id = $1 AND replaces_id IS NULL",
    )
    .bind(employee_id)
    .fetch_one(pool)
    .await
    .unwrap()
}

/// A draft rest day of `employee_id` on `day`, written straight into the
/// table (the fixture needs one for the leader themselves); returns its id.
async fn draft_rest(pool: &sqlx::PgPool, employee_id: Uuid, day: &str) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO shift_entry_rules (tenant_id, employee_id, start_date, kind) \
         VALUES ($1, $2, $3, 'rest') RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .bind(employee_id)
    .bind(date(day))
    .fetch_one(pool)
    .await
    .unwrap()
}

// ---------------------------------------------------------------------------
// What a leader writes for their team
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn a_leader_writes_the_schedule_of_their_direct_reports_as_drafts(pool: sqlx::PgPool) {
    let c = company(&pool).await;
    let app = app(pool.clone());
    let leader = login(&app, "lider@nexo.test").await;
    let ana = login(&app, "ana@nexo.test").await;
    let manana = shift_id(&pool, "Mañana").await;
    let rotativa = pattern_id(&pool, "Rotativa").await;
    let outside = rows_of(&pool, &[c.carla, c.paula, c.leo]).await;
    let (_, _, shifts) = stored_rows(&pool).await;

    // A shift from the repository for both reports: drafts the leader sees
    // and Ana does not.
    let body = entry_fields(&[c.ana, c.bruno], &once(manana, "2026-12-11"));
    assert_eq!(
        accepted(&app, &leader, AssignShiftEntries::PATH, &body).await,
        "2"
    );
    let led = page(&app, WEEK, &leader).await;
    for id in [c.ana, c.bruno] {
        let friday = cell(grid(&led), id, "2026-12-11");
        assert!(friday.contains(">Mañana<"), "{friday}");
        assert_eq!(attr(cell_tag(friday), "data-draft"), Some("true"));
    }
    let own = page(&app, WEEK, &ana).await;
    assert_eq!(
        attr(cell_tag(cell(grid(&own), c.ana, "2026-12-11")), "data-kind"),
        Some("empty"),
        "a draft never reaches the person"
    );

    // A rest day, an explicitly empty day and a pattern.
    let bruno_drafts = drafts_of(&pool, c.bruno).await;
    let body = rest_fields(&[c.bruno], "2026-12-13");
    assert_eq!(
        accepted(&app, &leader, AssignRestDay::PATH, &body).await,
        "1"
    );
    let body = clear_fields(&[c.ana], "2026-12-12");
    assert_eq!(
        accepted(&app, &leader, ClearScheduledDay::PATH, &body).await,
        "1"
    );
    let body = pattern_fields(&[c.bruno], rotativa, "2026-12-14");
    assert_eq!(
        accepted(&app, &leader, AssignPattern::PATH, &body).await,
        "1"
    );
    assert_eq!(drafts_of(&pool, c.bruno).await, bruno_drafts + 2);

    // Editing an entry and a pattern assignment of the team.
    let thursday = draft_entry(&pool, c.ana, "2026-12-10").await;
    let body = edit_entry_fields(thursday, &once(manana, "2026-12-10"));
    accepted(&app, &leader, UpdateShiftEntry::PATH, &body).await;
    let assignment = assignment_of(&pool, c.bruno).await;
    let body = edit_pattern_fields(
        assignment,
        &PatternAssignmentDetails {
            pattern_id: rotativa.to_string(),
            start_date: "2026-12-14".into(),
            repeat: false,
            until: String::new(),
            include_holidays: false,
        },
    );
    accepted(&app, &leader, UpdatePatternAssignment::PATH, &body).await;
    // "Editar turno" with the rule of the day only: a draft that replaces
    // Ana's published Monday.
    let monday = entry_on(&pool, c.ana, "2026-12-07").await;
    let weekly = ShiftEntryDetails {
        frequency: "weekly".into(),
        include_holidays: true,
        ..once(manana, "2026-12-07")
    };
    let body = schedule_edit_fields(monday, None, Some(&weekly));
    accepted(&app, &leader, SaveScheduleEdit::PATH, &body).await;
    let led = page(&app, "/panel/turnos?semana=2026-12-14", &leader).await;
    let next_monday = cell(grid(&led), c.ana, "2026-12-14");
    assert_eq!(attr(cell_tag(next_monday), "data-draft"), Some("true"));

    // Deleting a published entry is a draft: Ana keeps it until published.
    let wednesday = entry_on(&pool, c.ana, "2026-12-09").await;
    let body = form_body(&[("id", &wednesday.to_string())]);
    accepted(&app, &leader, DeleteShiftEntry::PATH, &body).await;
    let own = page(&app, WEEK, &ana).await;
    assert!(cell(grid(&own), c.ana, "2026-12-09").contains(">Partido<"));
    // …and discarding it brings the published entry back for the leader.
    assert_eq!(
        accepted(&app, &leader, DiscardScheduleChange::PATH, &body).await,
        "1"
    );
    let led = page(&app, WEEK, &leader).await;
    let wednesday_cell = cell(grid(&led), c.ana, "2026-12-09");
    assert_eq!(attr(cell_tag(wednesday_cell), "data-draft"), None);

    // Publishing one change reaches Ana.
    let body = form_body(&[("id", &thursday.to_string())]);
    assert_eq!(
        accepted(&app, &leader, PublishScheduleChange::PATH, &body).await,
        "1"
    );
    let own = page(&app, WEEK, &ana).await;
    assert!(cell(grid(&own), c.ana, "2026-12-10").contains(">Mañana<"));

    // Paste and duplicate, inside the team.
    let body = paste_fields((c.ana, "2026-12-07"), &[(c.bruno, "2026-12-10")]);
    assert_eq!(
        accepted(&app, &leader, PasteSchedule::PATH, &body).await,
        "1"
    );
    let body = duplicate_fields(&[c.ana, c.bruno], "semana", "2026-12-07", "2026-12-21");
    let preview = accepted(&app, &leader, PreviewDuplicate::PATH, &body).await;
    assert_ne!(preview, "0");
    assert_eq!(
        accepted(&app, &leader, DuplicateSchedule::PATH, &body).await,
        preview,
        "the preview counts what duplicating does"
    );

    // Nothing of anybody else changed, and the repository is untouched.
    assert_eq!(rows_of(&pool, &[c.carla, c.paula, c.leo]).await, outside);
    assert_eq!(stored_rows(&pool).await.2, shifts);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_leaders_publish_covers_exactly_the_pending_changes_of_their_team(pool: sqlx::PgPool) {
    let c = company(&pool).await;
    let app = app(pool.clone());
    let leader = login(&app, "lider@nexo.test").await;
    let admin = login(&app, "rrhh@nexo.test").await;
    let body = rest_fields(&[c.ana], "2026-12-13");
    accepted(&app, &leader, AssignRestDay::PATH, &body).await;

    // Ana's two drafts are the team's; Carla's is not.
    let led = page(&app, WEEK, &leader).await;
    let publish = open_tags(grid(&led), r#"data-turnos="publicar""#);
    assert_eq!(publish.len(), 1, "{led}");
    assert!(!publish[0].contains(" disabled"), "{}", publish[0]);
    assert!(grid(&led).contains(">Publicar (2)<"), "{led}");
    assert_eq!(
        accepted(&app, &leader, PublishSchedule::PATH, "").await,
        "2",
        "publishing does what the counter says"
    );
    assert_eq!(drafts_of(&pool, c.ana).await, 0);
    assert_eq!(drafts_of(&pool, c.carla).await, 1, "Carla's draft stays");
    let led = page(&app, WEEK, &leader).await;
    assert!(grid(&led).contains(">Publicar (0)<"), "{led}");
    let all = page(&app, WEEK, &admin).await;
    assert!(grid(&all).contains(">Publicar (1)<"), "{all}");

    // Ana sees what was published.
    let ana = login(&app, "ana@nexo.test").await;
    let own = page(&app, WEEK, &ana).await;
    assert!(cell(grid(&own), c.ana, "2026-12-10").contains(">Noche larga<"));
    assert_eq!(
        attr(cell_tag(cell(grid(&own), c.ana, "2026-12-13")), "data-kind"),
        Some("rest")
    );

    // RR.HH. still publishes the whole company.
    assert_eq!(accepted(&app, &admin, PublishSchedule::PATH, "").await, "1");
    assert_eq!(drafts_of(&pool, c.carla).await, 0);
}

// ---------------------------------------------------------------------------
// What a leader is refused
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn a_leader_is_refused_beyond_their_team_and_nothing_is_written(pool: sqlx::PgPool) {
    let c = company(&pool).await;
    let other = foreign(&pool).await;
    let own = draft_rest(&pool, c.leo, "2026-12-11").await;
    let app = app(pool.clone());
    let leader = login(&app, "lider@nexo.test").await;
    let manana = shift_id(&pool, "Mañana").await;
    let rotativa = pattern_id(&pool, "Rotativa").await;
    let before = everything(&pool).await;

    // Lists of people: somebody outside the team, the leader, another
    // company's legajo, and the team mixed with somebody outside it.
    let lists: [Vec<Uuid>; 4] = [
        vec![c.carla],
        vec![c.leo],
        vec![other],
        vec![c.ana, c.carla],
    ];
    for people in &lists {
        let targets: Vec<(Uuid, &str)> = people.iter().map(|id| (*id, "2026-12-11")).collect();
        let bodies = [
            (
                AssignShiftEntries::PATH,
                entry_fields(people, &once(manana, "2026-12-11")),
            ),
            (AssignRestDay::PATH, rest_fields(people, "2026-12-13")),
            (ClearScheduledDay::PATH, clear_fields(people, "2026-12-11")),
            (
                AssignPattern::PATH,
                pattern_fields(people, rotativa, "2026-12-14"),
            ),
            (
                PasteSchedule::PATH,
                paste_fields((c.ana, "2026-12-07"), &targets),
            ),
            (
                PreviewDuplicate::PATH,
                duplicate_fields(people, "semana", "2026-12-07", "2026-12-14"),
            ),
            (
                DuplicateSchedule::PATH,
                duplicate_fields(people, "semana", "2026-12-07", "2026-12-14"),
            ),
        ];
        for (path, body) in &bodies {
            refused(&app, &leader, path, body, DENIED).await;
        }
    }
    // Copying a day of somebody outside the team onto the team.
    let body = paste_fields((c.carla, "2026-12-07"), &[(c.ana, "2026-12-11")]);
    refused(&app, &leader, PasteSchedule::PATH, &body, DENIED).await;

    // Rules of somebody outside the team and of the leader themselves.
    let carla = draft_entry(&pool, c.carla, "2026-12-07").await;
    for id in [carla, own] {
        let id_body = form_body(&[("id", &id.to_string())]);
        let bodies = [
            (
                UpdateShiftEntry::PATH,
                edit_entry_fields(id, &once(manana, "2026-12-11")),
            ),
            (
                SaveScheduleEdit::PATH,
                schedule_edit_fields(id, None, Some(&once(manana, "2026-12-11"))),
            ),
            (DeleteShiftEntry::PATH, id_body.clone()),
            (PublishScheduleChange::PATH, id_body.clone()),
            (DiscardScheduleChange::PATH, id_body),
        ];
        for (path, body) in &bodies {
            refused(&app, &leader, path, body, DENIED).await;
        }
    }
    let paula = assignment_of(&pool, c.paula).await;
    let id_body = form_body(&[("id", &paula.to_string())]);
    let bodies = [
        (
            UpdatePatternAssignment::PATH,
            edit_pattern_fields(
                paula,
                &PatternAssignmentDetails {
                    pattern_id: rotativa.to_string(),
                    start_date: "2026-12-07".into(),
                    repeat: false,
                    until: String::new(),
                    include_holidays: false,
                },
            ),
        ),
        (PublishScheduleChange::PATH, id_body.clone()),
        (DiscardScheduleChange::PATH, id_body),
    ];
    for (path, body) in &bodies {
        refused(&app, &leader, path, body, DENIED).await;
    }

    // Another company's rule is no rule at all, for a leader too.
    let foreign_rule: Uuid =
        sqlx::query_scalar("SELECT id FROM shift_entry_rules WHERE employee_id = $1")
            .bind(other)
            .fetch_one(&pool)
            .await
            .unwrap();
    let id_body = form_body(&[("id", &foreign_rule.to_string())]);
    for path in [
        DeleteShiftEntry::PATH,
        PublishScheduleChange::PATH,
        DiscardScheduleChange::PATH,
    ] {
        refused(
            &app,
            &leader,
            path,
            &id_body,
            super::super::schedule::ENTRY_NOT_FOUND,
        )
        .await;
    }

    assert_eq!(everything(&pool).await, before, "nothing was written");
}

#[sqlx::test(migrations = "./migrations")]
async fn the_repository_stays_rrhhs_when_a_leader_assigns_or_edits(pool: sqlx::PgPool) {
    let c = company(&pool).await;
    let app = app(pool.clone());
    let leader = login(&app, "lider@nexo.test").await;
    let manana = shift_id(&pool, "Mañana").await;
    let before = everything(&pool).await;

    // A shift armed from scratch would join the repository.
    let scratch = ShiftEntryDetails {
        shift_id: String::new(),
        new_shift: Some(ShiftInput {
            name: "Guardia del líder".into(),
            color: "brand".into(),
            ranges: vec![RangeInput::new("08:00", "12:00")],
            description: String::new(),
        }),
        ..once(manana, "2026-12-11")
    };
    let body = entry_fields(&[c.ana], &scratch);
    refused(&app, &leader, AssignShiftEntries::PATH, &body, DENIED).await;
    // The edit of a team entry that changes the shift's own fields.
    let monday = entry_on(&pool, c.ana, "2026-12-07").await;
    let body = schedule_edit_fields(
        monday,
        Some((manana, "Mañana del líder")),
        Some(&ShiftEntryDetails {
            frequency: "weekly".into(),
            ..once(manana, "2026-12-07")
        }),
    );
    refused(&app, &leader, SaveScheduleEdit::PATH, &body, DENIED).await;
    let body = schedule_edit_fields(monday, Some((manana, "Mañana del líder")), None);
    refused(&app, &leader, SaveScheduleEdit::PATH, &body, DENIED).await;
    assert_eq!(shift_name(&pool, manana).await, "Mañana");
    assert_eq!(everything(&pool).await, before, "nothing was written");

    // The catalog the assign panels offer is readable, the repository's
    // writes are not.
    use crate::turnos::server::{AdminShiftPatterns, AdminShiftTemplates, CreateShiftTemplate};
    for (path, name) in [
        (AdminShiftTemplates::PATH, "Mañana"),
        (AdminShiftPatterns::PATH, "Rotativa"),
    ] {
        let said = accepted(&app, &leader, path, "").await;
        assert!(said.contains(name), "{path}: {said}");
    }
    let body = form_pairs(&[
        ("input[name]".into(), "Nuevo".into()),
        ("input[color]".into(), "brand".into()),
        ("input[description]".into(), String::new()),
        ("input[ranges][0][start]".into(), "09:00".into()),
        ("input[ranges][0][end]".into(), "12:00".into()),
    ]);
    refused(&app, &leader, CreateShiftTemplate::PATH, &body, DENIED).await;
    let body = template_fields(manana, "Mañana del líder", "09:00", "17:00");
    refused(&app, &leader, UpdateShiftTemplate::PATH, &body, DENIED).await;
    assert_eq!(everything(&pool).await, before, "nothing was written");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_collaborator_is_refused_every_write_of_the_schedule(pool: sqlx::PgPool) {
    let c = company(&pool).await;
    let app = app(pool.clone());
    let ana = login(&app, "ana@nexo.test").await;
    let manana = shift_id(&pool, "Mañana").await;
    let rotativa = pattern_id(&pool, "Rotativa").await;
    let thursday = draft_entry(&pool, c.ana, "2026-12-10").await;
    let id_body = form_body(&[("id", &thursday.to_string())]);
    let before = everything(&pool).await;
    let team = [c.ana, c.bruno];
    let bodies = [
        (
            AssignShiftEntries::PATH,
            entry_fields(&team, &once(manana, "2026-12-11")),
        ),
        (AssignRestDay::PATH, rest_fields(&team, "2026-12-13")),
        (ClearScheduledDay::PATH, clear_fields(&team, "2026-12-11")),
        (
            AssignPattern::PATH,
            pattern_fields(&team, rotativa, "2026-12-14"),
        ),
        (
            UpdateShiftEntry::PATH,
            edit_entry_fields(thursday, &once(manana, "2026-12-11")),
        ),
        (
            SaveScheduleEdit::PATH,
            schedule_edit_fields(thursday, None, Some(&once(manana, "2026-12-11"))),
        ),
        (DeleteShiftEntry::PATH, id_body.clone()),
        (PublishScheduleChange::PATH, id_body.clone()),
        (DiscardScheduleChange::PATH, id_body),
        (PublishSchedule::PATH, String::new()),
        (
            PasteSchedule::PATH,
            paste_fields((c.ana, "2026-12-07"), &[(c.ana, "2026-12-11")]),
        ),
        (
            PreviewDuplicate::PATH,
            duplicate_fields(&team, "semana", "2026-12-07", "2026-12-14"),
        ),
        (
            DuplicateSchedule::PATH,
            duplicate_fields(&team, "semana", "2026-12-07", "2026-12-14"),
        ),
    ];
    for (path, body) in &bodies {
        refused(&app, &ana, path, body, DENIED).await;
    }
    assert_eq!(everything(&pool).await, before, "nothing was written");
}

// ---------------------------------------------------------------------------
// What a leader's page offers
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn a_leader_gets_the_writing_controls_for_their_team_only(pool: sqlx::PgPool) {
    let c = company(&pool).await;
    let app = app(pool.clone());
    let session = login(&app, "lider@nexo.test").await;
    for path in [WEEK, MONTH] {
        let body = page(&app, path, &session).await;
        let grid = grid(&body);

        // The team and the leader's own row (S17), nobody else; their own
        // row is read-only: no cell of it is a control.
        assert!(grid.contains(">Colaborador (3/3)<"), "{path}: {grid}");
        for day in ["2026-12-07", "2026-12-11"] {
            let own = cell(grid, c.leo, day);
            assert!(!own.contains("<button"), "{path}: {own}");
        }
        for outside in [c.carla, c.paula] {
            assert!(
                !grid.contains(&format!(r#"data-person="{outside}""#)),
                "{path}: {outside} is not in the team"
            );
        }
        for outside in [c.carla, c.paula] {
            assert!(!body.contains(&outside.to_string()), "{path}: {outside}");
        }

        // Publish with its counter, the "+" menu and "Más acciones".
        let publish = open_tags(grid, r#"data-turnos="publicar""#);
        assert_eq!(publish.len(), 1, "{path}: {grid}");
        assert!(grid.contains(">Publicar (1)<"), "{path}: {grid}");
        let add = open_tags(grid, r#"aria-label="Asignar""#);
        assert_eq!(add.len(), 1, "{path}: {grid}");
        assert_eq!(attr(add[0], "aria-haspopup"), Some("menu"));
        let batch = open_tags(grid, r#"aria-label="Más acciones""#);
        assert_eq!(batch.len(), 1, "{path}: {grid}");

        // Every filled cell of the team opens its menu, an empty one the
        // assign panel.
        let monday = cell(grid, c.ana, "2026-12-07");
        assert_eq!(
            open_tags(monday, r#"aria-haspopup="menu""#).len(),
            1,
            "{path}: {monday}"
        );
        let friday = cell(grid, c.ana, "2026-12-11");
        let trigger = open_tags(friday, "<button");
        assert_eq!(trigger.len(), 1, "{path}: {friday}");
        assert_eq!(attr(trigger[0], "aria-haspopup"), Some("dialog"));

        // The repository is RR.HH.'s.
        assert!(!grid.contains(r#"href="/admin/turnos""#), "{path}: {grid}");
        assert!(!grid.contains("Repositorio de turnos"), "{path}: {grid}");
    }
}
