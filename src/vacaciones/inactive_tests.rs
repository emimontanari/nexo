//! S6 of `odd/tasks/vacaciones-cierre.md`: the pending requests of
//! someone whose legajo is inactive are no longer offered for a decision
//! (list, tab count, detail and the server itself); the resolved ones stay
//! in Gestión and the CSV, marked "Inactivo".

use axum::http::StatusCode;
use chrono::{Days, NaiveDate};
use leptos::prelude::*;
use leptos::server_fn::ServerFn;
use uuid::Uuid;

use super::gestion_tests::{auth, row, status_of, team};
use super::team::{ssr, TeamRequestsCsv};
use super::tests::{app, form_body, insert_request, login, post, type_id};
use crate::leaves::ssr as leaves;
use crate::tenant::DEMO_ORG_ID;
use crate::test_support::{nesting_violations, open_tags};

const INACTIVE: &str =
    "Esa persona tiene el legajo inactivo: su solicitud ya no se puede resolver.";

fn fday(n: u64) -> NaiveDate {
    crate::leaves::clock_tests::demo_today() + Days::new(20 + n)
}

/// Rita (inactive) with a pending, an approved and a rejected request, and
/// Raúl (active) with a pending one: `(rita pending, approved, rejected,
/// raúl pending)`.
async fn seed(pool: &sqlx::PgPool) -> (Uuid, Uuid, Uuid, Uuid) {
    let t = team(pool).await;
    let kind = type_id(pool, DEMO_ORG_ID, "enfermedad").await;
    let mut ids = Vec::new();
    for (person, n, status) in [
        (t.rita, 1, "pending"),
        (t.rita, 2, "approved"),
        (t.rita, 3, "rejected"),
        (t.raul, 1, "pending"),
    ] {
        let range = (fday(n), fday(n));
        ids.push(insert_request(pool, DEMO_ORG_ID, person, kind, range, status, None).await);
    }
    sqlx::query("UPDATE employees SET status = 'inactive' WHERE id = $1")
        .bind(t.rita)
        .execute(pool)
        .await
        .unwrap();
    (ids[0], ids[1], ids[2], ids[3])
}

#[sqlx::test(migrations = "./migrations")]
async fn an_inactive_persons_pending_request_is_not_offered(pool: sqlx::PgPool) {
    let (pending, approved, rejected, raul) = seed(&pool).await;
    for email in ["lidia@nexo.test", "admin@nexo.test"] {
        let viewer = auth(&pool, email).await;
        let rows = ssr::requests(&pool, &viewer).await.unwrap();
        let mut listed: Vec<(Uuid, bool, bool)> = rows
            .iter()
            .filter(|r| [pending, approved, rejected, raul].contains(&r.request.id))
            .map(|r| (r.request.id, r.inactive, r.can_decide))
            .collect();
        listed.sort();
        let mut expected = vec![
            (approved, true, false),
            (rejected, true, false),
            (raul, false, true),
        ];
        expected.sort();
        assert_eq!(listed, expected, "{email}");
        // The tab counts what the viewer can decide.
        assert_eq!(rows.iter().filter(|r| r.can_decide).count(), 1, "{email}");
        // The detail offers no decision either.
        let detail = super::detail::ssr::detail(&pool, &viewer, &pending.to_string())
            .await
            .unwrap();
        assert!(!detail.can_decide, "{email}");
        // And the server refuses it, alone or in bulk.
        let single = leaves::decide(&pool, &viewer, pending, true).await;
        assert_eq!(super::request::error_text(&single.unwrap_err()), INACTIVE);
        let ids = [pending.to_string()];
        let bulk = ssr::bulk_decide_with(&pool, &viewer, &ids, false, Some("Motivo"))
            .await
            .unwrap();
        assert_eq!(bulk.rows[0].error.as_deref(), Some(INACTIVE), "{email}");
        assert_eq!(status_of(&pool, pending).await, "pending");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn the_csv_marks_the_legajo_and_starts_with_a_bom(pool: sqlx::PgPool) {
    seed(&pool).await;
    let app = app(pool.clone());
    let session = login(&app, "lidia@nexo.test").await;
    let query = form_body(&[
        ("query[search]", ""),
        ("query[status]", ""),
        ("query[sort]", "estado"),
        ("query[descending]", "false"),
    ]);
    let (status, _, body) = post(&app, TeamRequestsCsv::PATH, &query, Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let text: String = leptos::serde_json::from_str(&body).unwrap();
    let text = text.strip_prefix('\u{FEFF}').expect("a UTF-8 BOM first");
    let lines: Vec<Vec<&str>> = text
        .split("\r\n")
        .filter(|l| !l.is_empty())
        .map(|l| l.split(',').collect())
        .collect();
    assert_eq!(
        lines[0],
        [
            "Nombre",
            "Correo",
            "Área",
            "Legajo",
            "Tipo de licencia",
            "Estado",
            "Solicitada el",
            "Desde",
            "Hasta",
            "Duración",
            "Comentario",
            "Excepción",
            "Motivo del rechazo",
            "Anulada por",
            "Anulada el",
            "Motivo de la anulación"
        ]
    );
    let mut people: Vec<(&str, &str, &str)> = lines[1..]
        .iter()
        .map(|fields| (fields[0], fields[3], fields[5]))
        .collect();
    people.sort();
    assert_eq!(
        people,
        [
            ("Raúl Prueba", "Activo", "Pendiente"),
            ("Rita Prueba", "Inactivo", "Aprobada"),
            ("Rita Prueba", "Inactivo", "Rechazada"),
        ]
    );
}

#[test]
fn the_list_marks_an_inactive_person_next_to_the_name() {
    use super::team_requests::{ListState, TeamRequestsList};

    let mut gone = row("Ana Ríos", "approved", false);
    gone.inactive = true;
    // Both resolved: the table keeps their order.
    let rows = vec![gone, row("Beto Soto", "rejected", false)];
    let html = Owner::new().with(|| {
        let (state, refresh) = (ListState::new(), RwSignal::new(0));
        view! { <TeamRequestsList rows=rows.clone() state refresh/> }
            .into_view()
            .to_html()
    });
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    let marks = open_tags(&html, r#"data-gestion="inactivo""#);
    assert_eq!(marks.len(), 1, "{html}");
    let (ana, beto) = (
        html.find("Ana Ríos").unwrap(),
        html.find("Beto Soto").unwrap(),
    );
    let at = html.find(r#"data-gestion="inactivo""#).unwrap();
    assert!(ana < at && at < beto, "on Ana's row");
    assert!(html[at..beto].contains(">Inactivo<"), "{html}");
}
