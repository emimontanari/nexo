//! "Cancelar solicitud" tests (S1–S5 of `odd/tasks/vacaciones-cancelar.md`):
//! the owner of a pending request cancels it, nobody else does, a decision
//! that lands first wins, and a cancelled request keeps its row in "Mis
//! vacaciones" while leaving the calendar, the counters and the approval
//! queue.

use leptos::prelude::*;

use crate::tenant::DEMO_ORG_ID;
use uuid::Uuid;

use super::gestion_tests::{auth, org_b_request, status_of, team};
use super::tests::{day, insert_request, pday, type_id};
use crate::leaves::ssr as leaves;

/// The vacation period of `date` (S1 of `odd/tasks/vacaciones-periodo-lct.md`).
fn period_of(date: chrono::NaiveDate) -> i32 {
    crate::leaves::policy::LeavePolicy::default().period_of(date)
}

const CANNOT_CANCEL: &str = "No podés cancelar esta solicitud.";
const NOT_FOUND: &str = "La solicitud no existe.";

fn text(result: Result<(), leptos::prelude::ServerFnError>) -> String {
    match result {
        Ok(()) => "ok".into(),
        Err(err) => super::request::error_text(&err),
    }
}

/// The stored audit fields of a request: status, who resolved it and when.
async fn audit(
    pool: &sqlx::PgPool,
    id: Uuid,
) -> (String, Option<Uuid>, Option<chrono::DateTime<chrono::Utc>>) {
    sqlx::query_as("SELECT status, approver_id, decided_at FROM leave_requests WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn department(pool: &sqlx::PgPool, name: &str) -> Uuid {
    sqlx::query_scalar("INSERT INTO departments (tenant_id, name) VALUES ($1, $2) RETURNING id")
        .bind(DEMO_ORG_ID)
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn set_department(pool: &sqlx::PgPool, employee: Uuid, department: Uuid) {
    sqlx::query("UPDATE employees SET department_id = $2 WHERE id = $1")
        .bind(employee)
        .bind(department)
        .execute(pool)
        .await
        .unwrap();
}

/// A pending vacation of `employee` from 2 March, `days` calendar days.
async fn pending_vacation(pool: &sqlx::PgPool, employee: Uuid, days: u32) -> Uuid {
    let vacation = type_id(pool, DEMO_ORG_ID, "vacaciones").await;
    let start = pday(3, 2);
    let end = start + chrono::Duration::days(i64::from(days) - 1);
    insert_request(
        pool,
        DEMO_ORG_ID,
        employee,
        vacation,
        (start, end),
        "pending",
        None,
    )
    .await
}

// ---------------------------------------------------------------------------
// The owner, and only the owner, cancels a pending request
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn the_owner_cancels_their_pending_request_and_keeps_its_row(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let id = pending_vacation(&pool, t.rita, 3).await;
    let rita = auth(&pool, "rita@nexo.test").await;

    assert_eq!(
        text(leaves::cancel(&pool, &rita, &id.to_string()).await),
        "ok"
    );
    let (status, approver, decided) = audit(&pool, id).await;
    assert_eq!(status, "cancelled");
    // S8 of `odd/tasks/vacaciones-periodo-lct.md`: the cancellation has
    // its own columns; the approval's stay empty.
    assert_eq!((approver, decided), (None, None));
    let (by, at): (Option<Uuid>, Option<chrono::DateTime<chrono::Utc>>) =
        sqlx::query_as("SELECT cancelled_by, cancelled_at FROM leave_requests WHERE id = $1")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(by, Some(rita.id), "who cancelled is stored");
    assert!(at.is_some(), "when it was cancelled is stored");

    // The row stays in "Mis vacaciones", with its own status.
    let own = leaves::list_own(&pool, DEMO_ORG_ID, t.rita).await.unwrap();
    assert_eq!(own.len(), 1);
    assert_eq!(own[0].status, "cancelled");

    // A pending request never consumed balance: nothing is returned or owed.
    let summary = leaves::summary(&pool, DEMO_ORG_ID, t.rita, period_of(pday(3, 5)))
        .await
        .unwrap();
    assert_eq!(
        (
            summary.pending_days,
            summary.used_days,
            summary.remaining_days
        ),
        (0, 0, summary.total_days)
    );
}

#[sqlx::test(migrations = "./migrations")]
async fn nobody_else_cancels_someone_elses_request(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let id = pending_vacation(&pool, t.rita, 3).await;
    let before = audit(&pool, id).await;

    // A colleague, her leader, a leader of another team and an admin.
    for email in [
        "raul@nexo.test",
        "lidia@nexo.test",
        "otto@nexo.test",
        "admin@nexo.test",
    ] {
        let user = auth(&pool, email).await;
        assert_eq!(
            text(leaves::cancel(&pool, &user, &id.to_string()).await),
            CANNOT_CANCEL,
            "{email}"
        );
        assert_eq!(audit(&pool, id).await, before, "{email} wrote nothing");
    }

    // Unknown, malformed and other-tenant ids: the same not-found error.
    let rita = auth(&pool, "rita@nexo.test").await;
    let unknown = Uuid::new_v4().to_string();
    for raw in ["no-es-un-uuid", unknown.as_str()] {
        assert_eq!(
            text(leaves::cancel(&pool, &rita, raw).await),
            NOT_FOUND,
            "{raw}"
        );
    }
    let (_, other_tenant) = org_b_request(&pool).await;
    assert_eq!(
        text(leaves::cancel(&pool, &rita, &other_tenant.to_string()).await),
        NOT_FOUND,
        "another tenant's id never reveals that it exists"
    );
    assert_eq!(audit(&pool, other_tenant).await.0, "pending");
}

#[sqlx::test(migrations = "./migrations")]
async fn approved_and_rejected_requests_cannot_be_cancelled(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let vacation = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    let rita = auth(&pool, "rita@nexo.test").await;
    for status in ["approved", "rejected"] {
        let id = insert_request(
            &pool,
            DEMO_ORG_ID,
            t.rita,
            vacation,
            (pday(3, 2), pday(3, 4)),
            status,
            None,
        )
        .await;
        let before = audit(&pool, id).await;
        assert_eq!(
            text(leaves::cancel(&pool, &rita, &id.to_string()).await),
            CANNOT_CANCEL,
            "{status}"
        );
        assert_eq!(
            audit(&pool, id).await,
            before,
            "{status}: nothing is written"
        );
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_decision_that_landed_first_wins(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let id = pending_vacation(&pool, t.rita, 3).await;
    let lidia = auth(&pool, "lidia@nexo.test").await;
    leaves::decide(&pool, &lidia, id, true).await.unwrap();
    let decided = audit(&pool, id).await;
    assert_eq!(decided.0, "approved");

    let rita = auth(&pool, "rita@nexo.test").await;
    assert_eq!(
        text(leaves::cancel(&pool, &rita, &id.to_string()).await),
        CANNOT_CANCEL
    );
    assert_eq!(audit(&pool, id).await, decided, "the approval stands");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_decision_landing_while_the_cancel_waits_wins(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let id = pending_vacation(&pool, t.rita, 3).await;
    let rita = auth(&pool, "rita@nexo.test").await;

    // The cancel reads the request as pending and then blocks on the write;
    // meanwhile the decision lands. Its conditional UPDATE must write
    // nothing: no silent overwrite of an approved request.
    let raced = crate::leaves::tests::decide_racing_a_resolution(
        &pool,
        "leave_requests",
        id,
        "approved",
        leaves::cancel(&pool, &rita, &id.to_string()),
    )
    .await;
    assert_eq!(text(raced), CANNOT_CANCEL);
    assert_eq!(status_of(&pool, id).await, "approved");
}

// ---------------------------------------------------------------------------
// A cancelled request leaves every count it used to enter
// ---------------------------------------------------------------------------

fn member_pending(team: &super::team::TeamBalances, employee: Uuid, code: &str) -> i64 {
    team.members
        .iter()
        .find(|member| member.id == employee)
        .expect("the person is in the viewer's team")
        .balances
        .iter()
        .find(|balance| balance.code == code)
        .expect("the type is in the tenant catalog")
        .pending_days
}

#[sqlx::test(migrations = "./migrations")]
async fn a_cancelled_request_leaves_the_pending_counters(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let id = pending_vacation(&pool, t.rita, 5).await;
    let period = period_of(pday(3, 2));
    let leader = auth(&pool, "lidia@nexo.test").await;

    let balances = super::data::ssr::balances(&pool, DEMO_ORG_ID, t.rita, period)
        .await
        .unwrap();
    let vacations = balances
        .balances
        .iter()
        .find(|balance| balance.code == "vacaciones")
        .unwrap();
    assert_eq!((vacations.pending_days, vacations.used_days), (5, 0));
    let team_before = super::team::ssr::team_balances(&pool, &leader, period)
        .await
        .unwrap();
    assert_eq!(member_pending(&team_before, t.rita, "vacaciones"), 5);

    leaves::cancel(&pool, &auth(&pool, "rita@nexo.test").await, &id.to_string())
        .await
        .unwrap();

    // "Mis saldos": the days are neither used nor pending any more.
    let balances = super::data::ssr::balances(&pool, DEMO_ORG_ID, t.rita, period)
        .await
        .unwrap();
    let vacations = balances
        .balances
        .iter()
        .find(|balance| balance.code == "vacaciones")
        .unwrap();
    assert_eq!(
        (
            vacations.pending_days,
            vacations.used_days,
            vacations.remaining_days
        ),
        (0, 0, Some(vacations.total_days))
    );
    // "Saldos" of Gestión counts the same person the same way.
    let team_after = super::team::ssr::team_balances(&pool, &leader, period)
        .await
        .unwrap();
    assert_eq!(member_pending(&team_after, t.rita, "vacaciones"), 0);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_cancelled_request_leaves_the_calendar_and_the_area_overlaps(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let ventas = department(&pool, "Ventas").await;
    for employee in [t.rita, t.raul, t.lidia] {
        set_department(&pool, employee, ventas).await;
    }
    let id = pending_vacation(&pool, t.rita, 3).await;
    let raul = auth(&pool, "raul@nexo.test").await;
    let lidia = auth(&pool, "lidia@nexo.test").await;
    let (start, end) = (pday(3, 2).to_string(), pday(3, 4).to_string());

    let calendar = super::absences::ssr::calendar(
        &pool,
        &raul,
        super::absences::ssr::Scope::Area,
        "",
        pday(3, 1),
    )
    .await
    .unwrap();
    let rita = calendar.people.iter().find(|p| p.id == t.rita).unwrap();
    assert_eq!(
        rita.absences.len(),
        1,
        "her pending days are on the calendar"
    );
    let summary = super::absences::ssr::overlaps(&pool, &lidia, "", &start, &end)
        .await
        .unwrap();
    assert_eq!((summary.names.len(), summary.pending), (1, 1));

    leaves::cancel(&pool, &auth(&pool, "rita@nexo.test").await, &id.to_string())
        .await
        .unwrap();

    let calendar = super::absences::ssr::calendar(
        &pool,
        &raul,
        super::absences::ssr::Scope::Area,
        "",
        pday(3, 1),
    )
    .await
    .unwrap();
    let rita = calendar.people.iter().find(|p| p.id == t.rita).unwrap();
    assert!(
        rita.absences.is_empty(),
        "a cancelled request is no absence"
    );
    let summary = super::absences::ssr::overlaps(&pool, &lidia, "", &start, &end)
        .await
        .unwrap();
    assert_eq!((summary.names.len(), summary.pending), (0, 0));
}

#[sqlx::test(migrations = "./migrations")]
async fn gestion_keeps_cancelled_out_of_the_queue_and_lists_it_filtered(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let cancelled = pending_vacation(&pool, t.rita, 3).await;
    let still_pending = pending_vacation(&pool, t.raul, 1).await;
    leaves::cancel(
        &pool,
        &auth(&pool, "rita@nexo.test").await,
        &cancelled.to_string(),
    )
    .await
    .unwrap();
    let leader = auth(&pool, "lidia@nexo.test").await;

    // The approval queue never carries it…
    let grants = crate::permissions::ssr::resolve(&pool, &leader)
        .await
        .unwrap();
    let queue = leaves::team_requests(&pool, &leader, &grants)
        .await
        .unwrap();
    assert_eq!(
        queue
            .iter()
            .filter(|r| r.status == "pending")
            .map(|r| r.id)
            .collect::<Vec<_>>(),
        vec![still_pending]
    );
    // …and the Solicitudes tab counts pending rows only.
    let rows = super::team::ssr::requests(&pool, &leader).await.unwrap();
    let pending_rows = rows
        .iter()
        .filter(|row| row.request.status == "pending")
        .count();
    assert_eq!(pending_rows, 1);

    // The table lists it under "Todos los estados"…
    let all = super::team::visible(&rows, &super::team::RequestQuery::default());
    assert!(all.iter().any(|row| row.request.id == cancelled));
    // …and "Canceladas" filters exactly it (the option of the Gestión select).
    let filter = super::team::RequestQuery {
        status: "cancelled".into(),
        ..Default::default()
    };
    let cancelled_rows = super::team::visible(&rows, &filter);
    assert_eq!(
        cancelled_rows
            .iter()
            .map(|row| row.request.id)
            .collect::<Vec<_>>(),
        vec![cancelled]
    );
    assert!(super::team_requests::status_options()
        .iter()
        .any(|option| option.value == "cancelled" && option.label == "Canceladas"));
    // The labels of the pill, the detail and the CSV.
    assert_eq!(super::team::status_label("cancelled"), "Cancelada");
    assert_eq!(
        super::requests::status("cancelled"),
        (crate::ui::StatusTone::Neutral, "Cancelada")
    );
    assert_eq!(
        super::team_requests::status_pill("cancelled"),
        (crate::ui::StatusTone::Neutral, "Cancelada")
    );
    let csv = super::team::csv(&cancelled_rows);
    assert!(csv.contains(",Cancelada,"), "{csv}");
}

// ---------------------------------------------------------------------------
// The two places that offer it
// ---------------------------------------------------------------------------

fn view(status: &str) -> crate::leaves::LeaveRequestView {
    crate::leaves::LeaveRequestView {
        leave_type_unit: "days".to_owned(),
        hours: None,
        id: Uuid::new_v4(),
        leave_type_code: "vacaciones".into(),
        leave_type_name: "Vacaciones".into(),
        deducts_balance: true,
        start_date: day(3, 2),
        end_date: day(3, 4),
        days: 3,
        reason: Some("Viaje familiar".into()),
        status: status.into(),
        requested_on: day(2, 3),
        requester_id: Uuid::new_v4(),
        requester_name: "Rita Prueba".into(),
        rejection_reason: None,
    }
}

fn keys(items: Vec<crate::ui::MenuItem>) -> Vec<String> {
    items
        .into_iter()
        .map(|crate::ui::MenuItem { key, .. }| key)
        .collect()
}

#[test]
fn the_row_menu_offers_cancel_only_while_the_request_is_pending() {
    let items = super::requests::row_items(&view("pending"));
    assert_eq!(keys(items.clone()), vec!["ver", "cancelar"]);
    let cancel = items.last().unwrap();
    assert_eq!(cancel.label, "Cancelar solicitud");
    assert!(cancel.danger, "it is a destructive action");

    for status in ["approved", "rejected", "cancelled"] {
        assert_eq!(
            keys(super::requests::row_items(&view(status))),
            vec!["ver"],
            "{status}"
        );
    }
}

fn sample(status: &str, owner: bool) -> super::detail::RequestDetail {
    super::detail::RequestDetail {
        leave_type_unit: "days".to_owned(),
        hours: None,
        hours_bank: None,
        id: Uuid::new_v4(),
        leave_type_name: "Vacaciones".into(),
        status: status.into(),
        start_date: day(3, 2),
        end_date: day(3, 4),
        days: 3,
        requested_on: day(2, 3),
        reason: None,
        responder: "Lidia Prueba".into(),
        responder_until: None,
        requester: None,
        balance: None,
        can_decide: !owner && status == "pending",
        as_admin: false,
        can_cancel: owner && status == "pending",
        warnings: Vec::new(),
        cancellation: None,
        exception: None,
        loaded_by: None,
        resolution: Default::default(),
    }
}

/// The drawer with `detail` loaded and, optionally, the cancel confirmation
/// already on screen.
fn drawer(detail: super::detail::RequestDetail, confirming: bool) -> String {
    leptos::prelude::Owner::new().with(move || {
        let state = super::detail_view::DetailState::new();
        state.selected.set(Some(detail.id.to_string()));
        state.loaded.set(Some(Ok(detail)));
        state.confirm.set(confirming);
        let refresh = leptos::prelude::RwSignal::new(0);
        leptos::prelude::view! { <super::detail_view::RequestDetailDrawer state refresh/> }
            .into_view()
            .to_html()
    })
}

#[test]
fn the_drawer_footer_offers_cancel_only_to_the_owner_of_a_pending_request() {
    // The owner: one "Cancelar solicitud" in the footer.
    let html = drawer(sample("pending", true), false);
    let footer = super::tests::region(&html, "<footer");
    assert!(footer.contains(">Cancelar solicitud</button>"), "{footer}");
    assert!(
        !footer.contains("Aprobar</button>"),
        "not theirs to approve"
    );
    assert!(!html.contains("¿Cancelar esta solicitud?"));

    // The approver: Rechazar and Aprobar, never Cancelar.
    let html = drawer(sample("pending", false), false);
    assert!(!html.contains("Cancelar solicitud"), "{html}");
    assert!(html.contains(">Rechazar</button>") && html.contains(">Aprobar</button>"));

    // The owner of a request that is no longer pending: nothing to cancel.
    for status in ["approved", "rejected", "cancelled"] {
        let html = drawer(sample(status, true), false);
        assert!(!html.contains("Cancelar solicitud"), "{status}: {html}");
        assert!(!html.contains("¿Cancelar esta solicitud?"), "{status}");
    }
}

#[test]
fn choosing_cancel_asks_first_and_offers_only_the_two_answers() {
    let html = drawer(sample("pending", true), true);
    assert_eq!(
        crate::test_support::nesting_violations(&html),
        Vec::<String>::new()
    );
    let footer = super::tests::region(&html, "<footer");
    assert!(
        footer.contains(">¿Cancelar esta solicitud?</p>"),
        "{footer}"
    );
    assert!(
        footer.contains(">La solicitud va a quedar cancelada y no se puede deshacer.</p>"),
        "{footer}"
    );
    assert!(footer.contains(">Sí, cancelar</button>"), "{footer}");
    assert!(footer.contains(">Volver</button>"), "{footer}");
    assert!(
        !footer.contains("Cancelar solicitud</button>"),
        "the confirmation replaces the trigger: {footer}"
    );
}

#[test]
fn a_cancel_that_lands_after_the_drawer_closed_still_refreshes_the_list() {
    use super::detail_view::cancel_outcome;

    // The user closed the drawer (or opened another request) while the call
    // was in flight: the request did change, so the list must re-fetch —
    // but the drawer of another request is never closed by this answer.
    for current in [None, Some("b")] {
        let outcome = cancel_outcome(current, "a", Ok(()));
        assert!(outcome.refresh, "{current:?}: the list stays stale");
        assert!(!outcome.close, "{current:?}: another request's drawer");
        assert_eq!(outcome.error, None, "{current:?}");
    }

    // The answer for the request on screen closes it and refreshes.
    let outcome = cancel_outcome(Some("a"), "a", Ok(()));
    assert!(outcome.refresh && outcome.close);
    assert_eq!(outcome.error, None);

    // A failure only shows while its request is on screen, and never
    // refreshes (nothing was written).
    let outcome = cancel_outcome(Some("b"), "a", Err(ServerFnError::new(CANNOT_CANCEL)));
    assert!(!outcome.refresh && !outcome.close);
    assert_eq!(
        outcome.error, None,
        "an answer of another request must not show"
    );
    let outcome = cancel_outcome(Some("a"), "a", Err(ServerFnError::new(CANNOT_CANCEL)));
    assert!(!outcome.refresh && !outcome.close);
    assert_eq!(outcome.error.as_deref(), Some(CANNOT_CANCEL));
}

#[test]
fn a_new_cancel_confirmation_forgets_the_previous_error() {
    Owner::new().with(|| {
        let state = super::detail_view::DetailState::new();
        state.error.set(Some(CANNOT_CANCEL.to_owned()));

        state.open_cancelling("a".into());

        assert_eq!(state.selected.get_untracked().as_deref(), Some("a"));
        assert!(state.confirm.get_untracked());
        assert_eq!(
            state.error.get_untracked(),
            None,
            "the failure of the previous request must not sit above this one"
        );
    });
}

#[test]
fn the_menu_never_offers_a_cancel_the_drawer_would_hide() {
    // The two places decide independently (the row by its status, the
    // drawer by the server's `can_cancel`): a pending request the owner
    // sees in the menu must also offer the cancel in its drawer.
    for status in ["pending", "approved", "rejected", "cancelled"] {
        let offered = super::requests::row_items(&view(status))
            .iter()
            .any(|item| item.label == "Cancelar solicitud");
        assert_eq!(
            offered,
            sample(status, true).can_cancel,
            "{status}: the menu must not offer what the drawer hides"
        );
    }

    // Nobody else's request offers it anywhere: Gestión's menu never does,
    // and the approver's drawer never renders the affordance.
    for status in ["pending", "approved", "rejected", "cancelled"] {
        let row = super::gestion_tests::row("Rita Ríos", status, true);
        assert!(
            !super::team_requests::row_items(&row)
                .iter()
                .any(|item| item.label == "Cancelar solicitud"),
            "{status}: the approver never cancels"
        );
    }
    let html = drawer(sample("pending", false), false);
    assert!(!html.contains("Cancelar solicitud"), "{html}");
}

#[test]
fn a_cancelled_row_stays_in_mis_vacaciones_labelled_cancelada() {
    let html = leptos::prelude::Owner::new().with(|| {
        leptos::prelude::view! {
            <super::requests::MyRequestsTable
                requests=vec![view("cancelled")]
                refresh=leptos::prelude::RwSignal::new(0)
            />
        }
        .into_view()
        .to_html()
    });
    assert!(html.contains(">Cancelada</span>"), "{html}");
    assert!(
        !html.contains("Cancelar solicitud"),
        "resolved: no cancel menu"
    );
    // The detail panel says the same.
    let html = drawer(sample("cancelled", true), false);
    let card = super::tests::region(&html, r#"data-detalle="estado""#);
    assert!(card.contains(">Cancelada</span>"), "{card}");
}
