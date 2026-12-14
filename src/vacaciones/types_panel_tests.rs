//! "Ver más" in "Mis saldos" (S8 of `odd/tasks/licencias-referencia.md`):
//! the button next to "Solicitar" for every role, the "Tipos de
//! solicitudes" panel (one card per visible type in the company's order,
//! with the time used and the time left, "—" without a balance) and its
//! "Administrar" section, only for admins: a switch "Activa" per type
//! (turned-off ones marked "Desactivada"), move up / move down, "Editar"
//! and "Agregar tipo de licencia". Every write goes through the admin
//! server fns, whose refusal of a non-admin is
//! `admin::cards_tests::only_admins_change_cards_and_only_their_own` and
//! `admin::http_tests::every_catalog_server_fn_refuses_non_admins`; a type turned off loses its card and its new
//! requests while keeping the old ones in
//! `admin::cards_tests::a_hidden_type_has_no_card_and_cannot_be_requested_but_keeps_its_requests`.

use axum::http::StatusCode;
use leptos::prelude::*;
use uuid::Uuid;

use super::admin::page::CatalogState;
use super::admin::server::ssr as catalog;
use super::admin::types::{AdminLeaveType, LeaveTypeInput};
use super::balance_panel_tests::day_type;
use super::data::{ssr as data, LeaveBalance};
use super::format::days;
use super::tests::{app, has_flag, login, page, region, user_with_legajo};
use super::types_panel::{manages, ManageList, TypeSummaryList, HELP};
use crate::auth::{AuthUser, Role};
use crate::leaves::hours::hours_text;
use crate::tenant::DEMO_ORG_ID;
use crate::test_support::{attr, nesting_violations, open_tags};

#[sqlx::test(migrations = "./migrations")]
async fn ver_mas_sits_next_to_solicitar_for_every_role(pool: sqlx::PgPool) {
    for (email, role) in [
        ("colab@vermas.test", Role::Employee),
        ("lider@vermas.test", Role::Leader),
        ("admin@vermas.test", Role::Admin),
    ] {
        user_with_legajo(&pool, email, "Ana", role).await;
    }
    let app = app(pool.clone());
    for email in [
        "colab@vermas.test",
        "lider@vermas.test",
        "admin@vermas.test",
    ] {
        let session = login(&app, email).await;
        let (status, body) = page(&app, "/panel/vacaciones", &session).await;
        assert_eq!(status, StatusCode::OK, "{email}");
        assert_eq!(nesting_violations(&body), Vec::<String>::new());
        let more = open_tags(&body, r#"data-vacaciones="ver-mas""#);
        assert_eq!(more.len(), 1, "{email}: {body}");
        assert!(more[0].starts_with("<button"), "{}", more[0]);
        assert_eq!(attr(more[0], "type"), Some("button"));
        assert_eq!(attr(more[0], "aria-haspopup"), Some("dialog"));
        assert_eq!(attr(more[0], "aria-expanded"), Some("false"));
        // Secondary, right before "Solicitar".
        assert!(
            crate::test_support::has_class(more[0], "border-brand-600"),
            "{}",
            more[0]
        );
        let at = body.find(more[0]).unwrap();
        let rest = &body[at..];
        let solicitar = rest.find(r#"data-vacaciones="solicitar""#).unwrap();
        assert!(rest[..solicitar].contains("Ver más</button>"), "{email}");
        // Closed: neither the panel nor its admin controls are in the page.
        assert!(!body.contains("Tipos de solicitudes</h2>"), "{email}");
        assert!(!body.contains("Agregar tipo de licencia"), "{email}");
        assert!(!body.contains(HELP), "{email}");
    }
}

/// `user` with `role`.
fn user(role: Role) -> AuthUser {
    AuthUser {
        id: Uuid::nil(),
        tenant_id: DEMO_ORG_ID,
        email: "x@nexo.test".into(),
        role,
        employee_id: None,
        employee_full_name: None,
    }
}

#[test]
fn only_admins_manage_the_types() {
    assert!(manages(Some(&user(Role::Admin))));
    assert!(!manages(Some(&user(Role::Leader))));
    assert!(!manages(Some(&user(Role::Employee))));
    assert!(!manages(None));
}

fn summary(balances: Vec<LeaveBalance>) -> String {
    Owner::new().with(move || {
        let choose = Callback::new(|_: String| {});
        view! { <TypeSummaryList balances choose/> }
            .into_view()
            .to_html()
    })
}

/// The visible text of the `<button>` of type `code`.
fn card<'a>(html: &'a str, code: &str) -> &'a str {
    region(html, &format!(r#"data-tipo="{code}""#))
}

#[sqlx::test(migrations = "./migrations")]
async fn the_panel_lists_the_visible_types_in_order_with_their_time(pool: sqlx::PgPool) {
    let ana = crate::employees::ssr::save(
        &pool,
        DEMO_ORG_ID,
        None,
        &super::tests::employee_input("Ana", "ana@vermas.test"),
    )
    .await
    .unwrap();
    let maternity = super::tests::type_id(&pool, DEMO_ORG_ID, "maternidad").await;
    catalog::set_visible(&pool, DEMO_ORG_ID, &maternity.to_string(), false)
        .await
        .unwrap();
    let period = crate::leaves::ssr::current_period(&pool, DEMO_ORG_ID)
        .await
        .unwrap();
    let mine = data::balances(&pool, DEMO_ORG_ID, ana, period)
        .await
        .unwrap();
    let vacation = mine
        .balances
        .iter()
        .find(|balance| balance.code == "vacaciones")
        .unwrap()
        .clone();
    let html = summary(mine.balances);
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    let codes: Vec<&str> = open_tags(&html, "data-tipo=")
        .into_iter()
        .map(|tag| attr(tag, "data-tipo").unwrap())
        .collect();
    // The company's order, Vacaciones first; turned off: not listed.
    assert_eq!(
        codes,
        [
            "vacaciones",
            "cumpleanos",
            "estudio",
            "enfermedad",
            "excedencia",
            "paternidad"
        ]
    );
    let vac = card(&html, "vacaciones");
    assert!(vac.contains(">Vacaciones<"), "{vac}");
    assert!(vac.contains(">Tiempo utilizado<"), "{vac}");
    assert!(vac.contains(&format!(">{}<", days(0))), "{vac}");
    assert!(vac.contains(">Tiempo disponible<"), "{vac}");
    let left = days(vacation.remaining_days.unwrap());
    assert!(vac.contains(&format!(">{left}<")), "{vac}");
    // No balance: "—".
    let sick = card(&html, "enfermedad");
    assert!(sick.contains(">Tiempo disponible<"), "{sick}");
    assert!(sick.contains(">—<"), "{sick}");
    for tag in open_tags(&html, "data-tipo=") {
        assert!(tag.starts_with("<button"), "{tag}");
        assert_eq!(attr(tag, "type"), Some("button"));
        assert_eq!(attr(tag, "aria-haspopup"), Some("dialog"));
    }
}

#[test]
fn an_hours_type_reads_in_hours() {
    let bank = LeaveBalance {
        unit: "hours".into(),
        used_minutes: 120,
        bank_minutes: Some(390),
        icon: "clock".into(),
        ..day_type("bolsa_horas", "Bolsa de horas", None, None)
    };
    let html = summary(vec![bank]);
    let card = card(&html, "bolsa_horas");
    assert!(card.contains(&format!(">{}<", hours_text(120))), "{card}");
    assert!(card.contains(&format!(">{}<", hours_text(390))), "{card}");
}

fn kind(code: &str, name: &str, visible: bool, archived: bool) -> AdminLeaveType {
    AdminLeaveType {
        id: Uuid::new_v4(),
        name: name.into(),
        icon: "calendar-days".into(),
        unit: "days".into(),
        deducts_balance: false,
        archived,
        requests: 0,
        approved_requests: 0,
        policy_description: None,
        code: code.into(),
        visible,
        cap_level: "off".into(),
        cap_amount: None,
        no_effect: false,
    }
}

#[test]
fn the_admin_list_turns_types_on_and_off_moves_and_edits_them() {
    let html = Owner::new().with(|| {
        let state = CatalogState::new();
        let edit = Callback::new(|_: AdminLeaveType| {});
        let types = vec![
            kind("vacaciones", "Vacaciones", true, false),
            kind("cumpleanos", "Día de Cumpleaños", false, false),
            kind("estudio", "Días de estudio", true, false),
            kind("permiso", "Permiso especial", true, true),
        ];
        view! { <ManageList types state edit/> }
            .into_view()
            .to_html()
    });
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    // Archived types stay in the console: three rows.
    assert_eq!(open_tags(&html, "data-gestion=").len(), 3, "{html}");
    assert!(!html.contains("Permiso especial"), "{html}");
    let switch = |name: &str| {
        open_tags(&html, r#"role="switch""#)
            .into_iter()
            .find(|tag| attr(tag, "aria-label") == Some(format!("{name} activa").as_str()))
            .unwrap_or_else(|| panic!("{name}: {html}"))
    };
    assert_eq!(attr(switch("Vacaciones"), "aria-checked"), Some("true"));
    assert_eq!(
        attr(switch("Día de Cumpleaños"), "aria-checked"),
        Some("false")
    );
    assert_eq!(html.matches(">Desactivada<").count(), 1, "{html}");
    assert!(html.contains(">Activa<"), "{html}");
    let button = |label: &str| {
        open_tags(&html, "<button")
            .into_iter()
            .find(|tag| attr(tag, "aria-label") == Some(label))
            .unwrap_or_else(|| panic!("{label}: {html}"))
    };
    assert!(has_flag(button("Subir Vacaciones"), "disabled"));
    assert!(!has_flag(button("Bajar Vacaciones"), "disabled"));
    assert!(has_flag(button("Bajar Días de estudio"), "disabled"));
    for name in ["Vacaciones", "Día de Cumpleaños", "Días de estudio"] {
        let edit = button(&format!("Editar {name}"));
        assert_eq!(attr(edit, "type"), Some("button"), "{edit}");
    }
}

/// The admin list of Vacaciones and the hours bank, with the company's
/// hours bank off or on (as the admin list says, `no_effect`).
fn manage_with_bank(bank_off: bool) -> String {
    Owner::new().with(move || {
        let state = CatalogState::new();
        let edit = Callback::new(|_: AdminLeaveType| {});
        let mut bank = kind("bolsa_horas", "Bolsa de horas", true, false);
        bank.no_effect = bank_off;
        let types = vec![kind("vacaciones", "Vacaciones", true, false), bank];
        view! { <ManageList types state edit/> }
            .into_view()
            .to_html()
    })
}

const BANK_OFF_NOTE: &str = "La bolsa de horas está apagada en Políticas";

#[test]
fn the_hours_bank_says_it_has_no_effect_while_the_bank_is_off() {
    let html = manage_with_bank(true);
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    let bank = region(&html, r#"data-gestion="bolsa_horas""#);
    assert!(bank.contains(">Sin efecto<"), "{bank}");
    let note = region(bank, r#"data-tipos="bolsa-apagada""#);
    let text: String = note
        .split('<')
        .filter_map(|part| part.split_once('>').map(|(_, text)| text))
        .collect();
    assert_eq!(text, BANK_OFF_NOTE, "{note}");
    let links = open_tags(note, "<a");
    assert_eq!(links.len(), 1, "{note}");
    assert_eq!(
        attr(links[0], "href"),
        Some("/admin/vacaciones?tab=politicas")
    );
    // The switch keeps working.
    let switch = open_tags(bank, r#"role="switch""#);
    assert_eq!(switch.len(), 1, "{bank}");
    assert_eq!(attr(switch[0], "aria-checked"), Some("true"));
    assert!(!has_flag(switch[0], "disabled"), "{}", switch[0]);
    // Other types are not touched.
    let vacation = region(&html, r#"data-gestion="vacaciones""#);
    assert!(!vacation.contains("Sin efecto"), "{vacation}");
    assert!(!vacation.contains("bolsa-apagada"), "{vacation}");
}

#[test]
fn the_hours_bank_reads_as_usual_while_the_bank_is_on() {
    let html = manage_with_bank(false);
    assert!(!html.contains("Sin efecto"), "{html}");
    assert!(!html.contains("bolsa-apagada"), "{html}");
    assert!(!html.contains("tab=politicas"), "{html}");
}

#[sqlx::test(migrations = "./migrations")]
async fn a_new_type_gets_a_card_and_can_be_requested(pool: sqlx::PgPool) {
    let ana = crate::employees::ssr::save(
        &pool,
        DEMO_ORG_ID,
        None,
        &super::tests::employee_input("Ana", "ana@vermas.test"),
    )
    .await
    .unwrap();
    catalog::create(
        &pool,
        DEMO_ORG_ID,
        &LeaveTypeInput {
            name: "Donación de sangre".into(),
            icon: "heart".into(),
            unit: "days".into(),
            deducts_balance: false,
            ..LeaveTypeInput::default()
        },
    )
    .await
    .unwrap();
    let period = crate::leaves::ssr::current_period(&pool, DEMO_ORG_ID)
        .await
        .unwrap();
    let mine = data::balances(&pool, DEMO_ORG_ID, ana, period)
        .await
        .unwrap();
    let last = mine.balances.last().unwrap();
    assert_eq!(
        (last.code.as_str(), last.name.as_str()),
        ("donacion-de-sangre", "Donación de sangre")
    );
    let html = summary(mine.balances.clone());
    assert!(card(&html, "donacion-de-sangre").contains(">Donación de sangre<"));

    let day = crate::leaves::clock_tests::demo_today();
    let asked = crate::leaves::LeaveRequestInput {
        leave_type_code: "donacion-de-sangre".into(),
        start_date: day.to_string(),
        end_date: day.to_string(),
        reason: None,
        hours: None,
    };
    crate::leaves::ssr::create(&pool, DEMO_ORG_ID, ana, &asked)
        .await
        .unwrap();
    let own = crate::leaves::ssr::list_own(&pool, DEMO_ORG_ID, ana)
        .await
        .unwrap();
    assert_eq!(own.len(), 1);
    assert_eq!(own[0].leave_type_name, "Donación de sangre");
}
