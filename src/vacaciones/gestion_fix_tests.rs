//! Gestión fixes (S2–S4 of `odd/tasks/gestion-aprobaciones-fixes.md`):
//! only decidable rows are selectable and sent, the outcome line tells
//! apart all / some / none applied, and the screen stays coherent after
//! decisions (selection, tab count, status order, drawer, own cancel).

use leptos::prelude::*;
use uuid::Uuid;

use super::gestion_tests::{row, team};
use super::team::{self, RequestQuery, TeamRequest, SORT_STATUS};
use super::team_requests::{ListState, TeamRequestsList};
use super::tests::{app, day, insert_request, login, page, region, type_id};
use crate::tenant::DEMO_ORG_ID;
use crate::test_support::{attr, nesting_violations, open_tags};

/// The reason a row checkbox is disabled.
const NOT_DECIDABLE: &str = "No se puede decidir esta solicitud";

fn key(r: &TeamRequest) -> String {
    r.request.id.to_string()
}

/// Whether the opening tag carries the boolean attribute `name`.
fn flag(tag: &str, name: &str) -> bool {
    tag.split(|c: char| c.is_whitespace() || c == '>')
        .any(|part| part == name || part.starts_with(&format!("{name}=")))
}

/// The list rendered with `selected` keys chosen beforehand.
fn list(rows: &[TeamRequest], selected: &[String]) -> String {
    let rows = rows.to_vec();
    let selected = selected.to_vec();
    Owner::new().with(move || {
        let state = ListState::new();
        for key in &selected {
            state.selection.toggle(key);
        }
        let refresh = RwSignal::new(0);
        view! { <TeamRequestsList rows state refresh/> }
            .into_view()
            .to_html()
    })
}

/// The checkbox of row `r` in `html`.
fn checkbox<'a>(html: &'a str, r: &TeamRequest) -> &'a str {
    let label = format!(
        r#"aria-label="Seleccionar la solicitud de {}""#,
        r.request.requester_name
    );
    let tags = open_tags(html, &label);
    assert_eq!(tags.len(), 1, "{label}: {html}");
    tags[0]
}

fn select_all(html: &str) -> &str {
    open_tags(html, r#"aria-label="Seleccionar todas las filas""#)[0]
}

/// One decidable row and one of each kind the viewer cannot decide.
fn mixed() -> Vec<TeamRequest> {
    vec![
        row("Ana Ríos", "pending", true),
        row("Beto Soto", "approved", false),
        row("Ciro Paz", "rejected", false),
        row("Dora Gil", "cancelled", false),
        // The viewer's own pending request.
        row("Eva Luna", "pending", false),
    ]
}

// ---------------------------------------------------------------------------
// S2: only decidable rows are selectable
// ---------------------------------------------------------------------------

#[test]
fn rows_the_viewer_cannot_decide_have_a_disabled_checkbox_with_its_reason() {
    let rows = mixed();
    let html = list(&rows, &[]);
    assert_eq!(nesting_violations(&html), Vec::<String>::new());

    let open = checkbox(&html, &rows[0]);
    assert!(!flag(open, "disabled"), "pending and decidable: {open}");
    assert_eq!(attr(open, "title"), None, "{open}");

    for r in &rows[1..] {
        let tag = checkbox(&html, r);
        let who = &r.request.requester_name;
        assert!(flag(tag, "disabled"), "{who}: {tag}");
        assert_eq!(attr(tag, "title"), Some(NOT_DECIDABLE), "{who}: {tag}");
        let described = attr(tag, "aria-describedby").expect("aria-describedby");
        let reason = region(&html, &format!(r#"id="{described}""#));
        assert!(reason.contains(NOT_DECIDABLE), "{who}: {reason}");
    }
}

#[test]
fn select_all_reflects_and_disables_by_the_decidable_rows_only() {
    let rows = mixed();
    // The only decidable row selected: everything selectable is selected.
    let html = list(&rows, &[key(&rows[0])]);
    let all = select_all(&html);
    assert_eq!(attr(all, "data-state"), Some("checked"), "{all}");
    assert!(!flag(all, "disabled"), "{all}");

    let html = list(&rows, &[]);
    let all = select_all(&html);
    assert_eq!(attr(all, "data-state"), Some("unchecked"), "{all}");
    assert!(!flag(all, "disabled"), "{all}");

    // Rows on screen, none decidable: nothing to select.
    let html = list(&rows[1..], &[]);
    let all = select_all(&html);
    assert!(flag(all, "disabled"), "{all}");
    assert_eq!(attr(all, "data-state"), Some("unchecked"), "{all}");
}

#[test]
fn rows_that_are_no_longer_decidable_leave_the_selection() {
    // The selection survives a re-fetch (ListState outlives the list):
    // what was resolved meanwhile must drop out of it.
    let rows = mixed();
    let stale: Vec<String> = rows.iter().map(key).collect();
    let html = list(&rows, &stale);
    let bar = region(&html, r#"role="toolbar""#);
    assert!(bar.contains(">1 solicitud seleccionada</p>"), "{bar}");
    assert_eq!(open_tags(&html, "data-selected").len(), 1, "{html}");

    // Nothing decidable left: no bar at all.
    let html = list(&rows[1..], &stale);
    assert!(!html.contains(r#"role="toolbar""#), "{html}");
}

// ---------------------------------------------------------------------------
// S4: status order, tab count, drawer refusal
// ---------------------------------------------------------------------------

/// `(name, status)` in table order for `descending`.
fn order(rows: &[TeamRequest], descending: bool) -> Vec<(String, String)> {
    let query = RequestQuery {
        sort: SORT_STATUS.into(),
        descending,
        ..RequestQuery::default()
    };
    team::visible(rows, &query)
        .into_iter()
        .map(|r| (r.request.requester_name, r.request.status))
        .collect()
}

fn named(rows: &[(&str, &str)]) -> Vec<(String, String)> {
    rows.iter()
        .map(|(name, status)| ((*name).to_owned(), (*status).to_owned()))
        .collect()
}

#[test]
fn status_order_is_pending_approved_rejected_cancelled_newest_first_inside() {
    // Server order: newest first.
    let rows = vec![
        row("C1", "cancelled", false),
        row("R1", "rejected", false),
        row("P1", "pending", true),
        row("A1", "approved", false),
        row("C2", "cancelled", false),
        row("R2", "rejected", false),
        row("P2", "pending", true),
    ];
    assert_eq!(
        order(&rows, false),
        named(&[
            ("P1", "pending"),
            ("P2", "pending"),
            ("A1", "approved"),
            ("R1", "rejected"),
            ("R2", "rejected"),
            ("C1", "cancelled"),
            ("C2", "cancelled"),
        ])
    );
    // Descending reverses the groups only.
    assert_eq!(
        order(&rows, true),
        named(&[
            ("C1", "cancelled"),
            ("C2", "cancelled"),
            ("R1", "rejected"),
            ("R2", "rejected"),
            ("A1", "approved"),
            ("P1", "pending"),
            ("P2", "pending"),
        ])
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn the_solicitudes_tab_counts_only_what_the_viewer_can_decide(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let vacation = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    for (who, status) in [
        (t.rita, "pending"),
        (t.olga, "pending"),
        (t.raul, "approved"),
        // The admin's own pending request: listed, never theirs to decide.
        (t.admin, "pending"),
    ] {
        insert_request(
            &pool,
            DEMO_ORG_ID,
            who,
            vacation,
            (day(2, 2), day(2, 2)),
            status,
            None,
        )
        .await;
    }
    let app = app(pool.clone());
    let session = login(&app, "admin@nexo.test").await;

    let (_, body) = page(&app, "/panel/aprobaciones", &session).await;
    let at = body.rfind(r#"role="tablist""#).unwrap();
    let open = body[..at].rfind('<').unwrap();
    let tab = region(&body[open..], r#"id="tab-tab-solicitudes""#);
    assert!(tab.contains(">2</span>"), "{tab}");
}

fn decided_detail() -> super::detail::RequestDetail {
    super::detail::RequestDetail {
        id: Uuid::new_v4(),
        leave_type_name: "Vacaciones".into(),
        status: "approved".into(),
        start_date: day(3, 2),
        end_date: day(3, 4),
        days: 3,
        requested_on: day(2, 3),
        reason: None,
        responder: "Lidia Prueba".into(),
        requester: Some(super::detail::Requester {
            id: Uuid::new_v4(),
            name: "Rita Prueba".into(),
            area: "Ventas".into(),
        }),
        available_days: None,
        can_decide: false,
        can_cancel: false,
        as_admin: false,
    }
}

#[test]
fn a_refused_decision_shows_its_reason_over_the_reloaded_detail() {
    // The reloaded detail is resolved: no Aprobar / Rechazar, but the
    // reason of the refusal stays on screen.
    let html = Owner::new().with(|| {
        let state = super::detail_view::DetailState::new();
        let detail = decided_detail();
        state.selected.set(Some(detail.id.to_string()));
        state.loaded.set(Some(Ok(detail)));
        state
            .error
            .set(Some("La solicitud ya fue resuelta.".to_owned()));
        let refresh = RwSignal::new(0);
        view! { <super::detail_view::RequestDetailDrawer state refresh/> }
            .into_view()
            .to_html()
    });
    let alert = region(&html, r#"role="alert""#);
    assert!(alert.contains("La solicitud ya fue resuelta."), "{html}");
    assert!(!html.contains(">Aprobar</button>"), "{html}");
    assert!(!html.contains(">Rechazar</button>"), "{html}");
}

// ---------------------------------------------------------------------------
// S2: what is sent; S3: the outcome line; S4: what a decision keeps
// ---------------------------------------------------------------------------

use super::team::{BulkOutcome, BulkRow};
use super::team_requests::{decidable_ids, outcome_line, sendable, settle, OutcomeLine, Tone};

const RESOLVED: &str = "La solicitud ya fue resuelta.";

fn outcome(approve: bool, errors: &[Option<&str>]) -> BulkOutcome {
    BulkOutcome {
        approve,
        rows: errors
            .iter()
            .map(|error| BulkRow {
                id: Uuid::new_v4(),
                error: error.map(str::to_owned),
            })
            .collect(),
    }
}

#[test]
fn send_never_carries_an_id_the_viewer_cannot_decide() {
    let rows = mixed();
    let all: Vec<String> = rows.iter().map(key).collect();
    let decidable = decidable_ids(&rows);
    assert_eq!(sendable(all.clone(), &decidable), vec![key(&rows[0])]);
    assert_eq!(
        sendable(all[1..].to_vec(), &decidable),
        Vec::<String>::new()
    );
    assert_eq!(sendable(Vec::new(), &decidable), Vec::<String>::new());
}

#[test]
fn the_outcome_line_tells_all_some_and_none_applied_apart() {
    let line = outcome_line(&outcome(true, &[None, None]));
    assert_eq!(line, OutcomeLine::new(Tone::Done, "2 aprobadas"));

    let line = outcome_line(&outcome(false, &[None, Some(RESOLVED)]));
    assert_eq!(
        line,
        OutcomeLine::new(
            Tone::Partial,
            format!("1 rechazada · 1 sin rechazar: {RESOLVED}")
        )
    );

    let line = outcome_line(&outcome(false, &[Some(RESOLVED)]));
    assert_eq!(
        line,
        OutcomeLine::new(
            Tone::Failed,
            format!("No se pudo rechazar ninguna solicitud: {RESOLVED}")
        )
    );
    let denied = "No tenés permisos para esta acción.";
    let line = outcome_line(&outcome(
        true,
        &[Some(RESOLVED), Some(denied), Some(RESOLVED)],
    ));
    assert_eq!(
        line,
        OutcomeLine::new(
            Tone::Failed,
            format!("No se pudo aprobar ninguna solicitud: {RESOLVED} · {denied}")
        )
    );
}

/// The list with the outcome line `line` on screen.
fn with_line(line: OutcomeLine) -> String {
    Owner::new().with(move || {
        let state = ListState::new();
        state.outcome.set(Some(line));
        let refresh = RwSignal::new(0);
        view! { <TeamRequestsList rows=mixed() state refresh/> }
            .into_view()
            .to_html()
    })
}

#[test]
fn the_three_outcomes_have_their_own_style_and_only_failure_alerts() {
    let html = with_line(OutcomeLine::new(Tone::Done, "2 aprobadas"));
    let line = open_tags(&html, r#"data-gestion="resultado""#)[0];
    assert!(
        crate::test_support::has_class(line, "bg-surface-muted"),
        "{line}"
    );
    assert_eq!(attr(line, "data-tono"), Some("ok"));
    assert!(!html.contains(r#"role="alert""#), "{html}");

    let html = with_line(OutcomeLine::new(
        Tone::Partial,
        "1 aprobada · 1 sin aprobar: x",
    ));
    let line = open_tags(&html, r#"data-gestion="resultado""#)[0];
    assert!(
        crate::test_support::has_class(line, "bg-warning-subtle"),
        "{line}"
    );
    assert_eq!(attr(line, "data-tono"), Some("parcial"));
    assert!(!html.contains(r#"role="alert""#), "{html}");

    let text = format!("No se pudo aprobar ninguna solicitud: {RESOLVED}");
    let html = with_line(OutcomeLine::new(Tone::Failed, text.clone()));
    let line = open_tags(&html, r#"data-gestion="resultado""#)[0];
    assert!(
        crate::test_support::has_class(line, "bg-danger-subtle"),
        "{line}"
    );
    assert_eq!(attr(line, "data-tono"), Some("error"));
    assert_eq!(attr(line, "role"), Some("alert"), "{line}");
    assert!(html.contains(&format!("{line}{text}</p>")), "{html}");
}

#[test]
fn a_new_filter_or_search_clears_the_outcome_line_and_the_selection() {
    Owner::new().with(|| {
        let state = ListState::new();
        state.selection.toggle("a");
        state
            .outcome
            .set(Some(OutcomeLine::new(Tone::Done, "1 aprobada")));
        state.query_changed();
        assert_eq!(state.outcome.get_untracked(), None);
        assert_eq!(state.selection.count(), 0);
    });
}

#[test]
fn a_decision_unselects_only_what_it_sent_and_an_error_keeps_the_selection() {
    Owner::new().with(|| {
        let state = ListState::new();
        for key in ["a", "b", "c"] {
            state.selection.toggle(key);
        }
        // A row-menu decision on "b": "a" and "c" stay selected.
        settle(state, &["b".to_owned()], Ok(outcome(true, &[None])));
        assert_eq!(state.selection.keys(), vec!["a".to_owned(), "c".to_owned()]);
        assert_eq!(
            state.outcome.get_untracked(),
            Some(OutcomeLine::new(Tone::Done, "1 aprobada"))
        );

        // Over the maximum: nothing decided, the selection stays.
        let error = leptos::prelude::ServerFnError::new("Elegí hasta 200 solicitudes.");
        settle(state, &["a".to_owned(), "c".to_owned()], Err(error));
        assert_eq!(state.selection.keys(), vec!["a".to_owned(), "c".to_owned()]);
        assert_eq!(
            state.outcome.get_untracked(),
            Some(OutcomeLine::new(
                Tone::Failed,
                "Elegí hasta 200 solicitudes."
            ))
        );
    });
}

#[test]
fn the_drawer_reloads_and_refreshes_after_a_refused_decision() {
    use super::detail_view::{decision_outcome, DecisionOutcome};

    let refused = Ok(BulkOutcome {
        approve: true,
        rows: vec![BulkRow {
            id: Uuid::new_v4(),
            error: Some(RESOLVED.to_owned()),
        }],
    });
    assert_eq!(
        decision_outcome(Some("a"), "a", refused.clone()),
        DecisionOutcome {
            refresh: true,
            close: false,
            reload: true,
            error: Some(RESOLVED.to_owned()),
        }
    );
    // Another request on screen: only the list refreshes.
    assert_eq!(
        decision_outcome(Some("b"), "a", refused),
        DecisionOutcome {
            refresh: true,
            ..DecisionOutcome::default()
        }
    );
    // Accepted: close and refresh.
    let done = Ok(outcome(true, &[None]));
    assert_eq!(
        decision_outcome(Some("a"), "a", done),
        DecisionOutcome {
            refresh: true,
            close: true,
            ..DecisionOutcome::default()
        }
    );
}

// ---------------------------------------------------------------------------
// S4: the viewer's own pending request offers its cancel in Gestión too
// ---------------------------------------------------------------------------

#[test]
fn the_own_pending_row_offers_cancelar_solicitud_in_its_menu() {
    use super::team_requests::{row_action, row_items, RowAction};

    let mut own = row("Ada Prueba", "pending", false);
    own.can_cancel = true;
    let items = row_items(&own);
    let keys: Vec<&str> = items.iter().map(|item| item.key.as_str()).collect();
    assert_eq!(keys, ["ver", "cancelar"]);
    assert_eq!(items[1].label, "Cancelar solicitud");
    assert!(items[1].danger);
    // It opens the drawer's confirmation, like Mis vacaciones.
    assert_eq!(row_action("cancelar"), RowAction::Cancel);
    assert_eq!(row_action("ver"), RowAction::View);
    assert_eq!(row_action("aprobar"), RowAction::Decide(true));
    assert_eq!(row_action("rechazar"), RowAction::Decide(false));

    // Somebody else's row never offers it.
    for status in ["pending", "approved"] {
        let other = row("Rita Ríos", status, status == "pending");
        assert!(!row_items(&other).iter().any(|item| item.key == "cancelar"));
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn only_the_viewer_own_pending_request_is_cancellable_in_the_list(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let vacation = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    let mut ids = Vec::new();
    for (who, status) in [
        (t.admin, "pending"),
        (t.admin, "approved"),
        (t.rita, "pending"),
    ] {
        ids.push(
            insert_request(
                &pool,
                DEMO_ORG_ID,
                who,
                vacation,
                (day(2, 2), day(2, 2)),
                status,
                None,
            )
            .await,
        );
    }
    let admin = super::gestion_tests::auth(&pool, "admin@nexo.test").await;
    let rows = team::ssr::requests(&pool, &admin).await.unwrap();
    let flags = |id: Uuid| {
        let r = rows.iter().find(|r| r.request.id == id).unwrap();
        (r.can_cancel, r.can_decide)
    };
    assert_eq!(flags(ids[0]), (true, false), "own pending");
    assert_eq!(flags(ids[1]), (false, false), "own resolved");
    assert_eq!(flags(ids[2]), (false, true), "someone else's");
}
