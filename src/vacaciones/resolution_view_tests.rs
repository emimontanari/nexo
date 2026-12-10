//! Rendering of S4 and S5 of `odd/tasks/vacaciones-cierre.md`: the inline
//! reason forms (row menu, bulk bar, drawer), the annul action, the
//! "Anulada" pill and filter, and the detail cards of a rejection's reason
//! and an annulment.

use chrono::NaiveDate;
use leptos::prelude::*;

use super::detail::RequestDetail;
use super::detail_tests::{cards, sample};
use super::detail_view::{DetailState, RequestDetailDrawer};
use super::gestion_tests::row;
use super::resolution::{Annulment, Resolution};
use super::team_requests::{
    row_action, row_items, status_options, status_pill, ListState, RowAction, TeamRequestsList,
};
use super::tests::region;
use crate::test_support::{has_class, nesting_violations, open_tags};
use crate::ui::StatusTone;

/// The open drawer with `detail` loaded, after `prepare` set its state.
fn drawer_with(detail: RequestDetail, prepare: impl FnOnce(DetailState)) -> String {
    Owner::new().with(move || {
        let state = DetailState::new();
        state.selected.set(Some(detail.id.to_string()));
        state.loaded.set(Some(Ok(detail)));
        prepare(state);
        let refresh = RwSignal::new(0);
        view! { <RequestDetailDrawer state refresh/> }
            .into_view()
            .to_html()
    })
}

fn footer(html: &str) -> &str {
    region(html, "<footer")
}

/// The textarea of a reason form: required, up to 300 characters.
fn assert_reason_field(form: &str, label: &str) {
    let area = open_tags(form, "<textarea");
    assert_eq!(area.len(), 1, "{form}");
    assert!(super::tests::has_flag(area[0], "required"), "{form}");
    assert!(area[0].contains(r#"maxlength="300""#), "{form}");
    assert!(form.contains(label), "{label} in {form}");
}

#[test]
fn rejecting_from_the_drawer_asks_for_the_reason_in_place() {
    // Before: Rechazar and Aprobar, no form.
    let html = drawer_with(sample(true), |_| ());
    let foot = footer(&html);
    assert!(foot.contains(">Rechazar</button>") && foot.contains(">Aprobar</button>"));
    assert!(!foot.contains("<textarea"), "{foot}");

    // Asked (the drawer's Rechazar, or the row menu's): the form replaces
    // the two buttons.
    let html = drawer_with(sample(true), |state| state.rejecting.set(true));
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    let form = region(footer(&html), r#"data-vacaciones="rechazar""#);
    assert!(form.contains(">¿Rechazar esta solicitud?</p>"), "{form}");
    assert_reason_field(form, ">Motivo del rechazo");
    assert!(form.contains(">Rechazar</button>"), "{form}");
    assert!(form.contains(">Volver</button>"), "{form}");
    assert!(!footer(&html).contains(">Aprobar</button>"), "{html}");
}

#[test]
fn the_row_menu_rejects_and_annuls_through_the_drawer_form() {
    let pending = row("Rita Ríos", "pending", true);
    let keys: Vec<String> = row_items(&pending).into_iter().map(|i| i.key).collect();
    assert_eq!(keys, ["ver", "aprobar", "rechazar"]);
    assert_eq!(row_action("aprobar"), RowAction::Decide(true));
    assert_eq!(row_action("rechazar"), RowAction::Reject);
    assert_eq!(row_action("anular"), RowAction::Annul);

    // An approved row the viewer may annul: "Anular", danger.
    let mut approved = row("Rita Ríos", "approved", false);
    approved.can_annul = true;
    let items = row_items(&approved);
    let labels: Vec<(&str, &str, bool)> = items
        .iter()
        .map(|i| (i.key.as_str(), i.label.as_str(), i.danger))
        .collect();
    assert_eq!(
        labels,
        [("ver", "Ver detalle", false), ("anular", "Anular", true)]
    );
    approved.can_annul = false;
    assert_eq!(row_items(&approved).len(), 1, "not theirs to annul");

    // The opened drawer starts on the form, with nothing left behind.
    Owner::new().with(|| {
        let state = DetailState::new();
        state.reason.set("viejo".into());
        state.error.set(Some("viejo".into()));
        state.open_rejecting("a".into());
        assert!(state.rejecting.get_untracked() && !state.annulling.get_untracked());
        assert_eq!(state.reason.get_untracked(), "");
        assert_eq!(state.error.get_untracked(), None);
        state.open_annulling("b".into());
        assert!(state.annulling.get_untracked() && !state.rejecting.get_untracked());
        state.open("c".into());
        assert!(!state.annulling.get_untracked() && !state.rejecting.get_untracked());
    });
}

/// Rita's approved request as her leader sees it, annullable.
fn approved_detail() -> RequestDetail {
    RequestDetail {
        leave_type_unit: "days".to_owned(),
        hours: None,
        hours_bank: None,
        status: "approved".into(),
        can_decide: false,
        can_cancel: false,
        resolution: Resolution {
            can_annul: true,
            ..Resolution::default()
        },
        ..sample(true)
    }
}

#[test]
fn annulling_from_the_drawer_asks_for_the_reason_in_place() {
    let html = drawer_with(approved_detail(), |_| ());
    let foot = footer(&html);
    assert!(foot.contains(">Anular</button>"), "{foot}");
    assert!(!foot.contains("<textarea"), "{foot}");

    let html = drawer_with(approved_detail(), |state| state.annulling.set(true));
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    let form = region(footer(&html), r#"data-vacaciones="anular""#);
    assert!(
        form.contains(">¿Anular esta solicitud aprobada?</p>"),
        "{form}"
    );
    assert!(
        form.contains(">Los días vuelven al saldo y las fechas quedan libres.</p>"),
        "{form}"
    );
    assert_reason_field(form, ">Motivo de la anulación");
    assert!(form.contains(">Sí, anular</button>"), "{form}");
    assert!(form.contains(">Volver</button>"), "{form}");
    assert!(!form.contains(">Anular</button>"), "{form}");

    // Nobody else gets it: the person, or a viewer who may not annul.
    let own = RequestDetail {
        leave_type_unit: "days".to_owned(),
        hours: None,
        hours_bank: None,
        requester: None,
        resolution: Resolution::default(),
        ..approved_detail()
    };
    assert!(!drawer_with(own, |s| s.annulling.set(true)).contains("Anular"));
}

#[test]
fn the_bulk_bar_asks_for_one_reason_for_every_selected_request() {
    let rows = vec![
        row("Ana Ríos", "pending", true),
        row("Beto Soto", "pending", true),
    ];
    let render = |asking: bool| {
        let rows = rows.clone();
        Owner::new().with(move || {
            let state = ListState::new();
            for r in &rows {
                state.selection.toggle(&r.request.id.to_string());
            }
            state.rejecting.set(asking);
            let refresh = RwSignal::new(0);
            view! { <TeamRequestsList rows state refresh/> }
                .into_view()
                .to_html()
        })
    };
    let html = render(false);
    assert!(!html.contains(r#"data-gestion="rechazar""#), "{html}");
    let html = render(true);
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    let form = region(&html, r#"data-gestion="rechazar""#);
    assert!(
        form.contains(">¿Rechazar las 2 solicitudes seleccionadas?</p>"),
        "{form}"
    );
    assert!(form.contains("Un mismo motivo para todas"), "{form}");
    assert_reason_field(form, ">Motivo del rechazo");
    assert!(form.contains(">Rechazar</button>") && form.contains(">Volver</button>"));
}

#[test]
fn annulled_reads_anulada_everywhere_and_sorts_last() {
    assert_eq!(status_pill("annulled"), (StatusTone::Neutral, "Anulada"));
    assert_eq!(
        super::requests::status("annulled"),
        (StatusTone::Neutral, "Anulada")
    );
    assert_eq!(super::team::status_label("annulled"), "Anulada");
    let options: Vec<(String, String)> = status_options()
        .into_iter()
        .map(|o| (o.value, o.label))
        .collect();
    assert_eq!(
        options.last().unwrap(),
        &("annulled".into(), "Anuladas".into())
    );

    let rows: Vec<_> = ["annulled", "cancelled", "rejected", "approved", "pending"]
        .into_iter()
        .map(|status| row(status, status, false))
        .collect();
    let order = |descending: bool| -> Vec<String> {
        let query = super::team::RequestQuery {
            sort: super::team::SORT_STATUS.into(),
            descending,
            ..Default::default()
        };
        super::team::visible(&rows, &query)
            .into_iter()
            .map(|r| r.request.status)
            .collect()
    };
    let ascending = ["pending", "approved", "rejected", "cancelled", "annulled"];
    assert_eq!(order(false), ascending);
    let mut descending = ascending;
    descending.reverse();
    assert_eq!(order(true), descending);
}

fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

#[test]
fn the_detail_shows_the_rejection_reason_and_the_annulment_trail() {
    let rejected = RequestDetail {
        leave_type_unit: "days".to_owned(),
        hours: None,
        hours_bank: None,
        status: "rejected".into(),
        can_decide: false,
        can_cancel: false,
        resolution: Resolution {
            rejection_reason: Some("Cierre de mes".into()),
            ..Resolution::default()
        },
        ..sample(false)
    };
    let html = drawer_with(rejected.clone(), |_| ());
    let card = region(&html, r#"data-detalle="motivo-rechazo""#);
    assert!(card.contains(">Motivo del rechazo</dt>"), "{card}");
    assert!(card.contains(">Cierre de mes<"), "{card}");
    // A rejection stored before reasons were asked: no card.
    let old = RequestDetail {
        leave_type_unit: "days".to_owned(),
        hours: None,
        hours_bank: None,
        resolution: Resolution::default(),
        ..rejected
    };
    assert!(!cards(&drawer_with(old, |_| ())).contains(&"motivo-rechazo"));

    let annulled = RequestDetail {
        leave_type_unit: "days".to_owned(),
        hours: None,
        hours_bank: None,
        status: "annulled".into(),
        resolution: Resolution {
            annulment: Some(Annulment {
                by: "Ada Prueba".into(),
                on: date(2027, 3, 4),
                reason: "Se cargó por error".into(),
            }),
            ..Resolution::default()
        },
        ..approved_detail()
    };
    let html = drawer_with(annulled, |_| ());
    let order = cards(&html);
    let at = |key: &str| order.iter().position(|k| *k == key).expect(key);
    assert!(at("estado") < at("responsable") && at("responsable") < at("anulada"));
    assert_eq!(at("motivo-anulacion"), at("anulada") + 1);
    let state = region(&html, r#"data-detalle="estado""#);
    assert!(state.contains(">Anulada</span>"), "{state}");
    let approved_by = region(&html, r#"data-detalle="responsable""#);
    assert!(approved_by.contains(">Aprobada por</dt>"), "{approved_by}");
    assert!(approved_by.contains(">Lidia Prueba</p>"), "{approved_by}");
    let by = region(&html, r#"data-detalle="anulada""#);
    assert!(by.contains(">Anulada por</dt>"), "{by}");
    assert!(by.contains(">Ada Prueba</p>"), "{by}");
    assert!(by.contains(">04/03/2027</p>"), "{by}");
    let why = region(&html, r#"data-detalle="motivo-anulacion""#);
    assert!(why.contains(">Motivo de la anulación</dt>"), "{why}");
    assert!(why.contains(">Se cargó por error<"), "{why}");
    // Annulled: nothing left to do.
    assert!(!footer(&html).contains("<button"), "{html}");
}

#[test]
fn the_collaborator_list_shows_the_rejection_reason_and_never_annuls() {
    let mut rejected = row("Rita Prueba", "rejected", false).request;
    rejected.rejection_reason = Some("Falta cobertura".into());
    let annulled = row("Rita Prueba", "annulled", false).request;
    let approved = row("Rita Prueba", "approved", false).request;
    for request in [&rejected, &annulled, &approved] {
        let keys: Vec<String> = super::requests::row_items(request)
            .into_iter()
            .map(|i| i.key)
            .collect();
        assert_eq!(keys, ["ver"], "{}", request.status);
    }
    let html = Owner::new().with(|| {
        view! {
            <super::requests::MyRequestsTable
                requests=vec![rejected, annulled]
                refresh=RwSignal::new(0)
            />
        }
        .into_view()
        .to_html()
    });
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    let reason = region(&html, r#"data-vacaciones="motivo-rechazo""#);
    assert!(reason.contains("Falta cobertura"), "{reason}");
    assert!(has_class(
        open_tags(reason, "data-vacaciones")[0],
        "text-ink-muted"
    ));
    assert!(html.contains(">Anulada</span>"), "{html}");
    assert_eq!(
        open_tags(&html, r#"data-vacaciones="motivo-rechazo""#).len(),
        1
    );
}
