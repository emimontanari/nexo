//! Copy and paste, and "Duplicar planificación" (S9, S11 and S14 of
//! `odd/tasks/asistencia.md`, T5b; artboard `03-menus-de-celda`: "Copiar"
//! of a filled cell and the "Más acciones" menu), through the real
//! endpoints, over the fixed week of [`super::company`].
//!
//! Every write is a draft only who writes sees until it is published;
//! pasting or duplicating what the destination already holds is a no-op; a
//! refusal says its message and writes nothing; RR.HH. writes anybody (and
//! another company's legajos are refused like missing ones), a leader their
//! team only (S15, [`super::leader_tests`]), a collaborator nobody.

use super::*;
use crate::turnos::copy::{
    DuplicateSchedule, PasteSchedule, PreviewDuplicate, NOTHING_TO_PASTE, PERIOD_INVALID,
    SAME_PERIOD, TARGETS_REQUIRED,
};
use crate::turnos::schedule::EMPLOYEE_NOT_FOUND;

/// The fields of a `PasteSchedule` request: the day copied and where it
/// goes.
pub(super) fn paste_fields(source: (Uuid, &str), targets: &[(Uuid, &str)]) -> String {
    let mut pairs: Vec<(String, String)> = vec![
        ("input[source][employee_id]".into(), source.0.to_string()),
        ("input[source][date]".into(), source.1.to_owned()),
    ];
    for (index, (employee, day)) in targets.iter().enumerate() {
        pairs.push((
            format!("input[targets][{index}][employee_id]"),
            employee.to_string(),
        ));
        pairs.push((format!("input[targets][{index}][date]"), (*day).to_owned()));
    }
    form_pairs(&pairs)
}

/// The fields of a `PreviewDuplicate` / `DuplicateSchedule` request.
pub(super) fn duplicate_fields(employees: &[Uuid], period: &str, from: &str, to: &str) -> String {
    let mut pairs: Vec<(String, String)> = Vec::new();
    for (index, id) in employees.iter().enumerate() {
        pairs.push((format!("input[employee_ids][{index}]"), id.to_string()));
    }
    pairs.push(("input[period]".into(), period.to_owned()));
    pairs.push(("input[from]".into(), from.to_owned()));
    pairs.push(("input[to]".into(), to.to_owned()));
    form_pairs(&pairs)
}

/// A second company with one legajo and one rest day of it.
pub(super) async fn foreign(pool: &sqlx::PgPool) -> Uuid {
    let (tenant,): (Uuid,) = sqlx::query_as(
        "INSERT INTO organizations (name, slug) VALUES ('Org B', 'org-b') RETURNING id",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    let employee: Uuid = sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date) \
         VALUES ($1, 'Bruno', 'Bravo', 'bruno@orgb.test', 'Vendedor', '2023-01-02') RETURNING id",
    )
    .bind(tenant)
    .fetch_one(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO shift_entry_rules (tenant_id, employee_id, start_date, kind) \
         VALUES ($1, $2, '2026-12-07', 'rest')",
    )
    .bind(tenant)
    .bind(employee)
    .execute(pool)
    .await
    .unwrap();
    employee
}

#[sqlx::test(migrations = "./migrations")]
async fn a_pasted_day_is_a_draft_only_rrhh_sees_and_pasting_it_again_changes_nothing(
    pool: sqlx::PgPool,
) {
    let c = company(&pool).await;
    user(&pool, "bruno@nexo.test", Role::Employee, c.bruno).await;
    let app = app(pool.clone());
    let admin = login(&app, "rrhh@nexo.test").await;

    // Ana's published Monday (Mañana) onto Ana's and Bruno's empty Friday.
    let body = paste_fields(
        (c.ana, "2026-12-07"),
        &[(c.ana, "2026-12-11"), (c.bruno, "2026-12-11")],
    );
    let (status, _, said) = post(&app, PasteSchedule::PATH, &body, Some(&admin)).await;
    assert_eq!((status, said.as_str()), (StatusCode::OK, "2"), "{said}");
    let body = page(&app, WEEK, &admin).await;
    let grid_admin = grid(&body);
    for id in [c.ana, c.bruno] {
        let friday = cell(grid_admin, id, "2026-12-11");
        assert!(friday.contains(">Mañana<"), "{friday}");
        assert_eq!(attr(cell_tag(friday), "data-draft"), Some("true"));
    }
    assert!(grid_admin.contains(">Publicar (4)<"), "{grid_admin}");
    // The people do not see it yet.
    let bruno = login(&app, "bruno@nexo.test").await;
    let body = page(&app, WEEK, &bruno).await;
    assert_eq!(
        attr(
            cell_tag(cell(grid(&body), c.bruno, "2026-12-11")),
            "data-kind"
        ),
        Some("empty")
    );

    // The same paste again, and a paste onto a day that already holds the
    // same (Paula's pattern Wednesday is Mañana), write nothing.
    let rows = stored_rows(&pool).await;
    let body = paste_fields(
        (c.ana, "2026-12-07"),
        &[
            (c.ana, "2026-12-11"),
            (c.bruno, "2026-12-11"),
            (c.paula, "2026-12-09"),
            (c.ana, "2026-12-07"),
        ],
    );
    let (status, _, said) = post(&app, PasteSchedule::PATH, &body, Some(&admin)).await;
    assert_eq!((status, said.as_str()), (StatusCode::OK, "0"), "{said}");
    assert_eq!(stored_rows(&pool).await, rows, "an identical paste wrote");

    // A rest day pasted over Bruno's conflicting Wednesday replaces both
    // shifts: the published ones stay for Bruno until it is published.
    let body = paste_fields((c.ana, "2026-12-12"), &[(c.bruno, "2026-12-09")]);
    let (status, _, said) = post(&app, PasteSchedule::PATH, &body, Some(&admin)).await;
    assert_eq!((status, said.as_str()), (StatusCode::OK, "1"), "{said}");
    let body = page(&app, WEEK, &admin).await;
    let wednesday = cell(grid(&body), c.bruno, "2026-12-09");
    assert_eq!(
        attr(cell_tag(wednesday), "data-kind"),
        Some("rest"),
        "{wednesday}"
    );
    assert_eq!(attr(cell_tag(wednesday), "data-conflict"), None);
    assert_eq!(attr(cell_tag(wednesday), "data-draft"), Some("true"));
    let body = page(&app, WEEK, &bruno).await;
    let published = cell(grid(&body), c.bruno, "2026-12-09");
    assert!(
        published.contains("Mañana") && published.contains("Tarde"),
        "{published}"
    );

    // A shift pasted over a day of a pattern takes that day only.
    let body = paste_fields((c.ana, "2026-12-09"), &[(c.paula, "2026-12-10")]);
    let (status, _, said) = post(&app, PasteSchedule::PATH, &body, Some(&admin)).await;
    assert_eq!((status, said.as_str()), (StatusCode::OK, "1"), "{said}");
    let body = page(&app, WEEK, &admin).await;
    let grid_admin = grid(&body);
    assert!(cell(grid_admin, c.paula, "2026-12-10").contains(">Partido<"));
    assert!(cell(grid_admin, c.paula, "2026-12-12").contains(">Mañana<"));

    // Publishing is what makes it reach the person.
    let (status, _, said) = post(&app, PublishSchedule::PATH, "", Some(&admin)).await;
    assert_eq!(status, StatusCode::OK, "{said}");
    let body = page(&app, WEEK, &bruno).await;
    let grid_bruno = grid(&body);
    assert!(cell(grid_bruno, c.bruno, "2026-12-11").contains(">Mañana<"));
    assert_eq!(
        attr(
            cell_tag(cell(grid_bruno, c.bruno, "2026-12-09")),
            "data-kind"
        ),
        Some("rest")
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn a_paste_is_refused_with_its_message_and_writes_nothing(pool: sqlx::PgPool) {
    let c = company(&pool).await;
    let other = foreign(&pool).await;
    let app = app(pool.clone());
    let admin = login(&app, "rrhh@nexo.test").await;
    let before = stored_rows(&pool).await;
    let cases = [
        // Leo's Monday holds nothing.
        (
            paste_fields((c.leo, "2026-12-07"), &[(c.ana, "2026-12-11")]),
            NOTHING_TO_PASTE,
        ),
        (paste_fields((c.ana, "2026-12-07"), &[]), TARGETS_REQUIRED),
        (
            paste_fields((c.ana, "2026-12-07"), &[(other, "2026-12-11")]),
            EMPLOYEE_NOT_FOUND,
        ),
        (
            paste_fields((other, "2026-12-07"), &[(c.ana, "2026-12-11")]),
            EMPLOYEE_NOT_FOUND,
        ),
        (
            paste_fields((c.ana, "2026-12-07"), &[(c.ana, "viernes")]),
            DATE_INVALID,
        ),
    ];
    for (body, message) in cases {
        let (status, _, said) = post(&app, PasteSchedule::PATH, &body, Some(&admin)).await;
        assert_ne!(status, StatusCode::OK, "{message}: {said}");
        assert!(said.contains(message), "{message}: {said}");
        assert_eq!(stored_rows(&pool).await, before, "{message} wrote a row");
    }

    // A leader outside their team (Carla) and a collaborator anywhere.
    for (email, person) in [("lider@nexo.test", c.carla), ("ana@nexo.test", c.ana)] {
        let body = paste_fields((c.ana, "2026-12-07"), &[(person, "2026-12-11")]);
        let session = login(&app, email).await;
        let (status, _, said) = post(&app, PasteSchedule::PATH, &body, Some(&session)).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{email}: {said}");
        assert!(said.contains("No tenés permisos"), "{said}");
    }
    assert_eq!(stored_rows(&pool).await, before, "nothing written");
}

#[sqlx::test(migrations = "./migrations")]
async fn duplicating_a_period_says_how_many_changes_first_and_then_makes_exactly_those(
    pool: sqlx::PgPool,
) {
    let c = company(&pool).await;
    let app = app(pool.clone());
    let admin = login(&app, "rrhh@nexo.test").await;
    let before = stored_rows(&pool).await;

    // Ana has four days with something (Monday, Wednesday, the draft
    // Thursday and the rest Saturday), Bruno two (Tuesday and the two
    // shifts of Wednesday): six days change in the next week.
    let week = duplicate_fields(&[c.ana, c.bruno], "semana", "2026-12-09", "2026-12-16");
    let (status, _, said) = post(&app, PreviewDuplicate::PATH, &week, Some(&admin)).await;
    assert_eq!((status, said.as_str()), (StatusCode::OK, "6"), "{said}");
    assert_eq!(stored_rows(&pool).await, before, "the preview wrote");

    let (status, _, said) = post(&app, DuplicateSchedule::PATH, &week, Some(&admin)).await;
    assert_eq!((status, said.as_str()), (StatusCode::OK, "6"), "{said}");
    let body = page(&app, "/panel/turnos?semana=2026-12-14", &admin).await;
    let next = grid(&body);
    for (id, day, text) in [
        (c.ana, "2026-12-14", ">Mañana<"),
        (c.ana, "2026-12-16", ">Partido<"),
        (c.ana, "2026-12-17", ">Noche larga<"),
        (c.bruno, "2026-12-15", ">Mañana<"),
    ] {
        let copied = cell(next, id, day);
        assert!(copied.contains(text), "{day}: {copied}");
        assert_eq!(attr(cell_tag(copied), "data-draft"), Some("true"), "{day}");
    }
    // Both shifts of Bruno's Wednesday, with their conflict.
    let both = cell(next, c.bruno, "2026-12-16");
    assert!(both.contains("Mañana") && both.contains("Tarde"), "{both}");
    assert_eq!(attr(cell_tag(both), "data-conflict"), Some("true"));
    // The same cell, read twice, names its shifts in the same order.
    let again = page(&app, "/panel/turnos?semana=2026-12-14", &admin).await;
    assert_eq!(cell(grid(&again), c.bruno, "2026-12-16"), both);
    assert_eq!(
        attr(cell_tag(cell(next, c.ana, "2026-12-19")), "data-kind"),
        Some("rest")
    );
    assert_eq!(
        attr(cell_tag(cell(next, c.ana, "2026-12-18")), "data-kind"),
        Some("empty"),
        "an empty day copies nothing"
    );
    // Only RR.HH. sees them until they are published.
    let ana = login(&app, "ana@nexo.test").await;
    let body = page(&app, "/panel/turnos?semana=2026-12-14", &ana).await;
    assert!(!body.contains("Partido"), "a draft reached the person");

    // Again: nothing left to change, and the preview says so too.
    let rows = stored_rows(&pool).await;
    for path in [PreviewDuplicate::PATH, DuplicateSchedule::PATH] {
        let (status, _, said) = post(&app, path, &week, Some(&admin)).await;
        assert_eq!(
            (status, said.as_str()),
            (StatusCode::OK, "0"),
            "{path}: {said}"
        );
    }
    assert_eq!(stored_rows(&pool).await, rows);

    // A month goes day by day onto the next one.
    let month = duplicate_fields(&[c.ana], "mes", "2026-12-01", "2027-01-20");
    let (status, _, said) = post(&app, PreviewDuplicate::PATH, &month, Some(&admin)).await;
    assert_eq!(status, StatusCode::OK, "{said}");
    let preview = said.clone();
    let (status, _, said) = post(&app, DuplicateSchedule::PATH, &month, Some(&admin)).await;
    assert_eq!((status, said.as_str()), (StatusCode::OK, preview.as_str()));
    assert_eq!(preview, "8", "Ana's four days of each of the two weeks");
    let body = page(&app, "/panel/turnos?semana=2027-01-07", &admin).await;
    assert!(cell(grid(&body), c.ana, "2027-01-07").contains(">Mañana<"));
}

#[sqlx::test(migrations = "./migrations")]
async fn a_duplicate_is_refused_with_its_message_and_writes_nothing(pool: sqlx::PgPool) {
    let c = company(&pool).await;
    let other = foreign(&pool).await;
    let app = app(pool.clone());
    let admin = login(&app, "rrhh@nexo.test").await;
    let before = stored_rows(&pool).await;
    let cases = [
        (
            duplicate_fields(&[c.ana], "semana", "2026-12-07", "2026-12-13"),
            SAME_PERIOD,
        ),
        (
            duplicate_fields(&[c.ana], "año", "2026-12-07", "2026-12-14"),
            PERIOD_INVALID,
        ),
        (
            duplicate_fields(&[c.ana, other], "semana", "2026-12-07", "2026-12-14"),
            EMPLOYEE_NOT_FOUND,
        ),
        (
            duplicate_fields(&[], "semana", "2026-12-07", "2026-12-14"),
            crate::turnos::schedule::EMPLOYEES_REQUIRED,
        ),
        (
            duplicate_fields(&[c.ana], "semana", "2026-12-07", "pronto"),
            DATE_INVALID,
        ),
    ];
    for (body, message) in cases {
        for path in [PreviewDuplicate::PATH, DuplicateSchedule::PATH] {
            let (status, _, said) = post(&app, path, &body, Some(&admin)).await;
            assert_ne!(status, StatusCode::OK, "{path} {message}: {said}");
            assert!(said.contains(message), "{path} {message}: {said}");
            assert_eq!(stored_rows(&pool).await, before, "{path} {message} wrote");
        }
    }

    // A leader outside their team (Carla) and a collaborator anywhere.
    for (email, person) in [("lider@nexo.test", c.carla), ("ana@nexo.test", c.ana)] {
        let body = duplicate_fields(&[person], "semana", "2026-12-07", "2026-12-14");
        let session = login(&app, email).await;
        for path in [PreviewDuplicate::PATH, DuplicateSchedule::PATH] {
            let (status, _, said) = post(&app, path, &body, Some(&session)).await;
            assert_eq!(
                status,
                StatusCode::INTERNAL_SERVER_ERROR,
                "{email} {path}: {said}"
            );
            assert!(said.contains("No tenés permisos"), "{said}");
        }
    }
    assert_eq!(stored_rows(&pool).await, before, "nothing written");
}

#[sqlx::test(migrations = "./migrations")]
async fn rrhh_and_a_leader_get_the_batch_menu_and_a_collaborator_does_not(pool: sqlx::PgPool) {
    company(&pool).await;
    let app = app(pool.clone());
    for email in ["rrhh@nexo.test", "lider@nexo.test"] {
        let session = login(&app, email).await;
        for path in [WEEK, MONTH] {
            let body = page(&app, path, &session).await;
            let batch = open_tags(grid(&body), r#"aria-label="Más acciones""#);
            assert_eq!(batch.len(), 1, "{email} {path}");
            assert_eq!(attr(batch[0], "aria-haspopup"), Some("menu"));
        }
    }
    let ana = login(&app, "ana@nexo.test").await;
    for path in [WEEK, MONTH] {
        let body = page(&app, path, &ana).await;
        assert!(
            !grid(&body).contains(r#"aria-label="Más acciones""#),
            "{path}"
        );
    }
}
