//! RR.HH.'s exception on screen (S9 of `odd/tasks/politicas-empresa.md`):
//! the drawer offers it only to an admin requesting for someone else when
//! something blocks, and sends only with the box and a reason; the detail
//! shows it to everyone who opens it; the Gestión list marks it.

use chrono::NaiveDate;
use leptos::prelude::*;
use uuid::Uuid;

use super::data::{LeaveBalance, MyBalances};
use super::detail_tests::{drawer as detail_drawer, sample};
use super::exception::Exception;
use super::request::{RequestDrawer, RequestForm};
use super::team::{MemberBalances, TeamBalances};
use super::tests::region;
use crate::leaves::rules::{RequestRules, RuleLevel};
use crate::leaves::warnings::WarningRules;
use crate::test_support::{nesting_violations, open_tags};

fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

/// Who opens the drawer.
#[derive(Clone, Copy, Debug)]
enum Viewer {
    /// An admin, for Rita.
    Admin,
    /// An admin, for their own legajo.
    AdminForSelf,
    /// A leader, for Rita.
    Leader,
    /// Anyone, for themselves ("Nueva solicitud").
    Own,
}

/// The drawer with "empezar un lunes" at "impide pedir", asked on Monday
/// May 3 2027 for `start`–`end`, the box `checked` and `reason`.
fn render(viewer: Viewer, (start, end): (&str, &str), checked: bool, reason: &str) -> String {
    let (start, end, reason) = (start.to_owned(), end.to_owned(), reason.to_owned());
    Owner::new().with(move || {
        let warning_rules = WarningRules {
            advice: RequestRules {
                monday: RuleLevel::Block,
                ..RequestRules::default()
            }
            .advice(),
            today: date(2027, 5, 3),
            blocked: Vec::new(),
        };
        let balances = vec![LeaveBalance {
            unit: "days".to_owned(),
            used_minutes: 0,
            pending_minutes: 0,
            bank_minutes: None,
            cap: None,
            cap_blocks: false,
            policy_description: None,
            code: "vacaciones".into(),
            name: "Vacaciones".into(),
            icon: "tree-palm".into(),
            archived: false,
            deducts_balance: true,
            base_days: 14,
            carried_days: 0,
            total_days: 14,
            remaining_days: Some(14),
            carried_left_days: 0,
            carried_older: false,
            used_days: 0,
            pending_days: 0,
        }];
        let form = RequestForm::new();
        form.leave_type.set("vacaciones".into());
        form.start.set(start);
        form.end.set(end);
        form.exception.checked.set(checked);
        form.exception.reason.set(reason);
        let (open, refresh) = (RwSignal::new(true), RwSignal::new(0));
        let data = |balances| MyBalances {
            hours_bank: None,
            period: 2026,
            period_end: date(2027, 9, 30),
            period_start: None,
            projected: None,
            balances,
            warning_rules: warning_rules.clone(),
            approver: None,
        };
        if let Viewer::Own = viewer {
            let data = data(balances);
            return view! { <RequestDrawer open data refresh form/> }
                .into_view()
                .to_html();
        }
        let member = MemberBalances {
            id: Uuid::new_v4(),
            name: "Rita Ríos".into(),
            email: "rita@nexo.test".into(),
            area: "Ventas".into(),
            balances,
        };
        form.person.set(member.id.to_string());
        let team = TeamBalances {
            period: 2026,
            period_end: date(2027, 9, 30),
            viewer_is_admin: !matches!(viewer, Viewer::Leader),
            viewer_legajo: matches!(viewer, Viewer::AdminForSelf).then_some(member.id),
            members: vec![member],
            warning_rules: warning_rules.clone(),
        };
        let data = data(Vec::new());
        view! { <RequestDrawer open data refresh form team/> }
            .into_view()
            .to_html()
    })
}

/// Tuesday to Monday: breaks the Monday rule.
const BLOCKED: (&str, &str) = ("2027-05-04", "2027-05-10");
/// Monday to Sunday: nothing blocks.
const FINE: (&str, &str) = ("2027-05-03", "2027-05-09");

fn submit_disabled(html: &str) -> bool {
    open_tags(html, r#"type="submit""#)[0].contains(" disabled")
}

fn offered(html: &str) -> bool {
    html.contains("Cargar igual como excepción")
}

fn reason_field(html: &str) -> bool {
    !open_tags(html, r#"id="vac-excepcion-motivo""#).is_empty()
}

#[test]
fn an_admin_for_someone_else_may_load_a_blocked_request_with_a_reason() {
    let html = render(Viewer::Admin, BLOCKED, false, "");
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    assert!(offered(&html), "{html}");
    let checkbox = open_tags(&html, r#"id="vac-excepcion""#)[0];
    assert!(checkbox.contains(r#"type="checkbox""#), "{checkbox}");
    assert!(!checkbox.contains(" checked"), "{checkbox}");
    assert!(!reason_field(&html), "no reason before the box");
    assert!(submit_disabled(&html));
    // Under the blocking error, above the submit.
    let order = [
        html.find(r#"data-callout="bloqueos""#).unwrap(),
        html.find(r#"data-vacaciones="excepcion""#).unwrap(),
        html.find(r#"type="submit""#).unwrap(),
    ];
    assert!(order.is_sorted(), "{html}");

    // Checked: the required reason, with its help and counter.
    let html = render(Viewer::Admin, BLOCKED, true, "");
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    let field = open_tags(&html, r#"id="vac-excepcion-motivo""#)[0];
    assert!(field.contains(" required"), "{field}");
    assert!(field.contains(r#"maxlength="300""#), "{field}");
    assert!(html.contains("Motivo de la excepción"), "{html}");
    assert!(
        html.contains(">Queda registrado en la solicitud y lo ve quien la aprueba.</p>"),
        "{html}"
    );
    assert!(html.contains(">0/300</p>"), "{html}");
    assert!(submit_disabled(&html), "a reason is required");
    assert!(submit_disabled(&render(
        Viewer::Admin,
        BLOCKED,
        true,
        "   "
    )));
    // Box and reason: it can be sent.
    let html = render(Viewer::Admin, BLOCKED, true, "Viaje acordado");
    assert!(!submit_disabled(&html), "{html}");
    // A reason without the box is not enough.
    assert!(submit_disabled(&render(
        Viewer::Admin,
        BLOCKED,
        false,
        "Viaje acordado"
    )));
}

#[test]
fn nothing_blocks_or_nobody_else_may_no_exception_is_offered() {
    // Nothing blocks: no box; it is sent as any request.
    let html = render(Viewer::Admin, FINE, false, "");
    assert!(!offered(&html) && !reason_field(&html), "{html}");
    assert!(!submit_disabled(&html));
    // Leader, admin for themselves, own request: refused as before, even
    // with a box and a reason left in the form.
    for viewer in [Viewer::Leader, Viewer::AdminForSelf, Viewer::Own] {
        let html = render(viewer, BLOCKED, true, "Viaje acordado");
        assert!(!offered(&html), "{viewer:?}: {html}");
        assert!(!reason_field(&html), "{viewer:?}");
        assert!(html.contains(r#"data-callout="bloqueos""#), "{viewer:?}");
        assert!(submit_disabled(&html), "{viewer:?}");
    }
}

fn exception() -> Exception {
    Exception {
        by: "Ada Prueba".into(),
        on: date(2026, 12, 8),
        reason: "Viaje acordado\ncon la gerencia".into(),
    }
}

#[test]
fn the_detail_shows_the_exception_to_whoever_opens_it() {
    for approver in [true, false] {
        let detail = super::detail::RequestDetail {
            leave_type_unit: "days".to_owned(),
            hours: None,
            hours_bank: None,
            exception: Some(exception()),
            ..sample(approver)
        };
        let html = detail_drawer(Ok(detail), None);
        assert_eq!(nesting_violations(&html), Vec::<String>::new());
        let card = region(&html, r#"data-detalle="excepcion""#);
        assert!(card.contains(">Excepción</dt>"), "{card}");
        assert!(
            card.contains(">Cargada como excepción por Ada Prueba el 08/12/2026</span>"),
            "{card}"
        );
        assert!(
            card.contains(">Viaje acordado\ncon la gerencia</p>"),
            "{card}"
        );
        // No exception: no card.
        let html = detail_drawer(Ok(sample(approver)), None);
        assert!(open_tags(&html, r#"data-detalle="excepcion""#).is_empty());
    }
}

#[test]
fn the_gestion_list_marks_an_exception_next_to_its_status() {
    use super::team_requests::{ListState, TeamRequestsList};

    let mut marked = super::gestion_tests::row("Ana Ríos", "pending", true);
    marked.exception = Some("Viaje acordado".into());
    let rows = vec![
        marked,
        super::gestion_tests::row("Beto Soto", "pending", true),
    ];
    let html = Owner::new().with(|| {
        let (state, refresh) = (ListState::new(), RwSignal::new(0));
        view! { <TeamRequestsList rows=rows.clone() state refresh/> }
            .into_view()
            .to_html()
    });
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    let badges = open_tags(&html, r#"data-vacaciones="excepcion""#);
    assert_eq!(badges.len(), 1, "{html}");
    let badge = region(&html, r#"data-vacaciones="excepcion""#);
    assert!(badge.contains(">Excepción</span>"), "{badge}");
    let ana = html.find("Ana Ríos").unwrap();
    let beto = html.find("Beto Soto").unwrap();
    let at = html.find(r#"data-vacaciones="excepcion""#).unwrap();
    assert!(ana < at && at < beto, "on Ana's row");
    assert!(
        html[..at].rfind(">Pendiente</span>").unwrap() > ana,
        "after the status"
    );
}
