//! Configurable cards (S5 of `odd/tasks/licencias-referencia.md`): RR.HH.
//! shows or hides each type and moves it up or down; the order applies to
//! the cards, the request drawer and the admin list; a hidden type has no
//! card and cannot be requested, while its requests keep their name; at
//! least one visible active type remains; only admins, only their own
//! company's types. And the cap fields of the type editor (S4).

use axum::http::StatusCode;
use leptos::prelude::*;
use leptos::server_fn::ServerFn;
use uuid::Uuid;

use super::super::data::ssr as data;
use super::super::tests::{
    app, employee_input, form_body, insert_request, login, org_b, post, type_id, user_with_legajo,
};
use super::db_tests::{catalog_rows, input, said};
use super::server::ssr as catalog;
use super::server::{MoveLeaveType, SetLeaveTypeVisible};
use super::types::*;
use crate::auth::Role;
use crate::leaves::caps::{CAP_INVALID, CAP_NOT_HERE};
use crate::leaves::LeaveRequestInput;
use crate::tenant::DEMO_ORG_ID;

/// A demo employee, with the reference catalog untouched.
async fn person(pool: &sqlx::PgPool, email: &str) -> Uuid {
    crate::employees::ssr::save(pool, DEMO_ORG_ID, None, &employee_input("Ana", email))
        .await
        .unwrap()
}

/// The admin list's names, in order.
async fn admin_names(pool: &sqlx::PgPool) -> Vec<String> {
    catalog::list(pool, DEMO_ORG_ID)
        .await
        .unwrap()
        .into_iter()
        .map(|kind| kind.name)
        .collect()
}

/// The codes of the person's cards, in order.
async fn cards(pool: &sqlx::PgPool, employee: Uuid) -> Vec<String> {
    let period = crate::leaves::ssr::current_period(pool, DEMO_ORG_ID)
        .await
        .unwrap();
    data::balances(pool, DEMO_ORG_ID, employee, period)
        .await
        .unwrap()
        .balances
        .into_iter()
        .map(|balance| balance.code)
        .collect()
}

async fn id(pool: &sqlx::PgPool, code: &str) -> String {
    type_id(pool, DEMO_ORG_ID, code).await.to_string()
}

/// The default order (Vacaciones first, then the reference order, S8);
/// the bank's card shows only while it is on.
const CARDS: [&str; 7] = [
    "vacaciones",
    "cumpleanos",
    "estudio",
    "enfermedad",
    "maternidad",
    "excedencia",
    "paternidad",
];

#[sqlx::test(migrations = "./migrations")]
async fn the_order_applies_to_cards_drawer_and_admin(pool: sqlx::PgPool) {
    let ana = person(&pool, "ana@tarjetas.test").await;
    assert_eq!(cards(&pool, ana).await, CARDS);
    assert_eq!(
        admin_names(&pool).await,
        [
            "Vacaciones",
            "Bolsa de horas",
            "Día de Cumpleaños",
            "Días de estudio",
            "Licencia por Enfermedad",
            "Licencia por maternidad",
            "Licencia por Excedencia",
            "Licencia por Paternidad",
            "Permiso especial",
        ],
        "active by position, then archived"
    );

    // Licencia por Enfermedad up twice, Día de Cumpleaños down once.
    let illness = id(&pool, "enfermedad").await;
    for _ in 0..2 {
        catalog::move_type(&pool, DEMO_ORG_ID, &illness, true)
            .await
            .unwrap();
    }
    catalog::move_type(&pool, DEMO_ORG_ID, &id(&pool, "cumpleanos").await, false)
        .await
        .unwrap();
    let wanted = [
        "vacaciones",
        "enfermedad",
        "estudio",
        "cumpleanos",
        "maternidad",
        "excedencia",
        "paternidad",
    ];
    assert_eq!(cards(&pool, ana).await, wanted);
    assert_eq!(
        admin_names(&pool).await[..4],
        [
            "Vacaciones",
            "Bolsa de horas",
            "Licencia por Enfermedad",
            "Días de estudio"
        ]
    );

    // The request drawer lists the types in the same order.
    let period = crate::leaves::ssr::current_period(&pool, DEMO_ORG_ID)
        .await
        .unwrap();
    let mine = data::balances(&pool, DEMO_ORG_ID, ana, period)
        .await
        .unwrap();
    let html = Owner::new().with(move || {
        let open = RwSignal::new(true);
        let refresh = RwSignal::new(0);
        view! { <super::super::request::RequestDrawer open data=mine refresh/> }
            .into_view()
            .to_html()
    });
    let positions: Vec<usize> = wanted
        .iter()
        .map(|code| {
            html.find(&format!(r#"value="{code}""#))
                .unwrap_or_else(|| panic!("{code} offered: {html}"))
        })
        .collect();
    assert!(positions.is_sorted(), "{positions:?}");
}

#[sqlx::test(migrations = "./migrations")]
async fn moving_at_the_ends_does_nothing_and_says_nothing(pool: sqlx::PgPool) {
    let before = admin_names(&pool).await;
    let first = id(&pool, "vacaciones").await;
    let last_active = id(&pool, "paternidad").await;
    let last = id(&pool, "permiso").await;
    catalog::move_type(&pool, DEMO_ORG_ID, &first, true)
        .await
        .unwrap();
    catalog::move_type(&pool, DEMO_ORG_ID, &last_active, false)
        .await
        .unwrap();
    catalog::move_type(&pool, DEMO_ORG_ID, &last, false)
        .await
        .unwrap();
    assert_eq!(admin_names(&pool).await, before);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_hidden_type_has_no_card_and_cannot_be_requested_but_keeps_its_requests(
    pool: sqlx::PgPool,
) {
    let ana = person(&pool, "ana@tarjetas.test").await;
    let birthday = type_id(&pool, DEMO_ORG_ID, "cumpleanos").await;
    let day = crate::leaves::clock_tests::demo_today();
    insert_request(
        &pool,
        DEMO_ORG_ID,
        ana,
        birthday,
        (day, day),
        "approved",
        None,
    )
    .await;

    catalog::set_visible(&pool, DEMO_ORG_ID, &birthday.to_string(), false)
        .await
        .unwrap();
    assert!(!cards(&pool, ana).await.contains(&"cumpleanos".to_owned()));
    // In the next cycle, so the cap of the type leaves room for it.
    let policy = crate::leaves::policy::LeavePolicy::default();
    let start = policy.period_bounds(policy.current_period(day) + 1).0;
    let asked = LeaveRequestInput {
        leave_type_code: "cumpleanos".into(),
        start_date: start.to_string(),
        end_date: start.to_string(),
        reason: None,
        hours: None,
    };
    let refused = crate::leaves::ssr::create(&pool, DEMO_ORG_ID, ana, &asked).await;
    assert_eq!(said(refused), "Ese tipo de licencia no está disponible.");
    assert_eq!(HIDDEN_TYPE, "Ese tipo de licencia no está disponible.");

    // Its request keeps its name; the admin still lists it, marked.
    let own = crate::leaves::ssr::list_own(&pool, DEMO_ORG_ID, ana)
        .await
        .unwrap();
    assert_eq!(own.len(), 1);
    assert_eq!(own[0].leave_type_name, "Día de Cumpleaños");
    let listed = catalog::list(&pool, DEMO_ORG_ID).await.unwrap();
    let hidden = listed.iter().find(|kind| kind.id == birthday).unwrap();
    assert!(!hidden.visible && !hidden.archived);

    // Shown again: back on the cards, where it was.
    catalog::set_visible(&pool, DEMO_ORG_ID, &birthday.to_string(), true)
        .await
        .unwrap();
    assert_eq!(cards(&pool, ana).await, CARDS);
    crate::leaves::ssr::create(&pool, DEMO_ORG_ID, ana, &asked)
        .await
        .unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn the_last_visible_active_type_stays(pool: sqlx::PgPool) {
    let vacation = id(&pool, "vacaciones").await;
    for kind in catalog::list(&pool, DEMO_ORG_ID).await.unwrap() {
        if !kind.archived && kind.id.to_string() != vacation {
            catalog::set_visible(&pool, DEMO_ORG_ID, &kind.id.to_string(), false)
                .await
                .unwrap();
        }
    }
    let before = catalog_rows(&pool).await;
    let hide = catalog::set_visible(&pool, DEMO_ORG_ID, &vacation, false).await;
    assert_eq!(said(hide), LAST_VISIBLE);
    let archive = catalog::set_archived(&pool, DEMO_ORG_ID, &vacation, true).await;
    assert_eq!(said(archive), LAST_VISIBLE);
    assert_eq!(catalog_rows(&pool).await, before);
    let hidden: bool = sqlx::query_scalar("SELECT visible FROM leave_types WHERE id = $1::uuid")
        .bind(&vacation)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!(hidden, "still visible");
    // Showing again is always allowed, and repeating is a no-op.
    let illness = id(&pool, "enfermedad").await;
    catalog::set_visible(&pool, DEMO_ORG_ID, &illness, true)
        .await
        .unwrap();
    catalog::set_visible(&pool, DEMO_ORG_ID, &illness, true)
        .await
        .unwrap();
}

#[sqlx::test(migrations = "./migrations")]
async fn only_admins_change_cards_and_only_their_own(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "lider@tarjetas.test", "Lidia", Role::Leader).await;
    user_with_legajo(&pool, "colab@tarjetas.test", "Rita", Role::Employee).await;
    let app = app(pool.clone());
    let vacation = id(&pool, "vacaciones").await;
    let positions = || async {
        sqlx::query_scalar::<_, String>(
            "SELECT string_agg(code || ':' || COALESCE(position::text, '-') || ':' || visible, ',' \
                               ORDER BY code) FROM leave_types",
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    let before = positions().await;
    for email in ["lider@tarjetas.test", "colab@tarjetas.test"] {
        let session = login(&app, email).await;
        for (path, body) in [
            (
                SetLeaveTypeVisible::PATH,
                form_body(&[("id", &vacation), ("visible", "false")]),
            ),
            (
                MoveLeaveType::PATH,
                form_body(&[("id", &vacation), ("up", "true")]),
            ),
        ] {
            let (status, _, text) = post(&app, path, &body, Some(&session)).await;
            assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{path}: {text}");
            assert!(
                text.contains("No tenés permisos para esta acción."),
                "{text}"
            );
        }
    }
    assert_eq!(positions().await, before, "nothing written");

    // Another company's type reads as unknown.
    let (_, other_vacation, _) = org_b(&pool).await;
    let foreign = other_vacation.to_string();
    let hide = catalog::set_visible(&pool, DEMO_ORG_ID, &foreign, false).await;
    assert_eq!(said(hide), NOT_FOUND);
    let moved = catalog::move_type(&pool, DEMO_ORG_ID, &foreign, true).await;
    assert_eq!(said(moved), NOT_FOUND);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_editor_sets_a_types_cap(pool: sqlx::PgPool) {
    let study = id(&pool, "estudio").await;
    let capped = |level: &str, amount: &str, deducts: bool| LeaveTypeInput {
        cap_level: level.into(),
        cap_amount: amount.into(),
        ..input("Días de estudio", "graduation-cap", deducts)
    };
    let stored = || async {
        sqlx::query_as::<_, (String, Option<i32>, bool)>(
            "SELECT cap_level, cap_amount, deducts_balance FROM leave_types WHERE id = $1::uuid",
        )
        .bind(&study)
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    catalog::update(&pool, DEMO_ORG_ID, &study, &capped("warn", "3", false))
        .await
        .unwrap();
    assert_eq!(stored().await, ("warn".into(), Some(3), false));

    // Refused, nothing written: no amount, a bad one, a capped type that
    // deducts, a cap for Vacaciones.
    for (level, amount, deducts, message) in [
        ("block", "", false, CAP_INVALID),
        ("block", "0", false, CAP_INVALID),
        ("block", "400", false, CAP_INVALID),
        ("block", "5", true, CAP_DEDUCTS),
        ("sometimes", "5", false, CAP_LEVEL_INVALID),
    ] {
        let result =
            catalog::update(&pool, DEMO_ORG_ID, &study, &capped(level, amount, deducts)).await;
        assert_eq!(said(result), message, "{level} {amount} {deducts}");
    }
    assert_eq!(stored().await, ("warn".into(), Some(3), false));
    let vacation = id(&pool, "vacaciones").await;
    let mut asked = capped("block", "5", false);
    asked.name = "Vacaciones".into();
    let refused = catalog::update(&pool, DEMO_ORG_ID, &vacation, &asked).await;
    assert_eq!(said(refused), CAP_NOT_HERE);

    // "No aplica" keeps the amount for next time; the list carries both.
    catalog::update(&pool, DEMO_ORG_ID, &study, &capped("off", "", false))
        .await
        .unwrap();
    assert_eq!(stored().await, ("off".into(), Some(3), false));
    let listed = catalog::list(&pool, DEMO_ORG_ID).await.unwrap();
    let kind = listed.iter().find(|kind| kind.code == "estudio").unwrap();
    assert_eq!((kind.cap_level.as_str(), kind.cap_amount), ("off", Some(3)));

    // A new type may be created capped, and goes last among the active.
    let created = catalog::create(
        &pool,
        DEMO_ORG_ID,
        &LeaveTypeInput {
            cap_level: "block".into(),
            cap_amount: "4".into(),
            ..input("Mudanza", "house", false)
        },
    )
    .await
    .unwrap();
    let listed = catalog::list(&pool, DEMO_ORG_ID).await.unwrap();
    let active: Vec<_> = listed.iter().filter(|kind| !kind.archived).collect();
    assert_eq!(active.last().map(|kind| kind.id), Some(created));
    assert_eq!(
        (
            active.last().unwrap().cap_level.as_str(),
            active.last().unwrap().cap_amount
        ),
        ("block", Some(4))
    );
}
