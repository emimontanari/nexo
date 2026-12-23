//! What the list of `/admin/usuarios` renders on the server for each state
//! of `design/usuarios-roles-ajustes/01-usuarios-lista.html`: `#lista`,
//! `#filtro-estado`, `#filtro-area`, `#info-estado`, `#menu-fila`,
//! `#menu-reactivar`, `#sin-resultados`, `#cargando` and `#descarga`, plus
//! the confirmations of a row action. The data comes in fixed; the server
//! functions are proven in `super::users_tests` and through HTTP in
//! `crate::router` (`users_list`), which also renders the whole page.

use chrono::NaiveDate;
use leptos::prelude::*;
use leptos_router::components::Router;
use leptos_router::hooks::use_query_map;
use leptos_router::location::RequestUrl;
use uuid::Uuid;

use super::access_page::AccessUi;
use super::users::{Facet, FilterOptions, Invitation, UserRow, UserState, UsersPage, UsersQuery};
use super::users_page::{
    download_message, row_actions, Confirmation, Listing, Pending, Popup, Toolbar, Ui,
};
use crate::leaves::offboarding::FutureLeave;
use crate::test_support::{attr, nesting_violations, open_tags};

fn day(text: &str) -> NaiveDate {
    NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
}

fn row(n: u128, first: &str, state: UserState, created: &str, since: &str) -> UserRow {
    UserRow {
        id: Uuid::from_u128(n),
        created_at: chrono::DateTime::parse_from_rfc3339(&format!("{created}T15:00:00Z"))
            .unwrap()
            .with_timezone(&chrono::Utc),
        first_name: first.into(),
        last_name: "Prueba".into(),
        email: format!("{}@nexo.test", first.to_lowercase()),
        area: None,
        position: "Analista".into(),
        hire_date: day("2024-03-01"),
        created_on: day(created),
        state,
        state_since: day(since),
        has_account: state != UserState::Active,
        invitation: None,
    }
}

fn page(total: u64) -> UsersPage {
    UsersPage {
        rows: vec![
            row(
                1,
                "Alba",
                UserState::NotSignedIn,
                "2026-12-12",
                "2026-12-12",
            ),
            row(2, "Bruno", UserState::Active, "2026-12-10", "2026-12-11"),
            row(3, "Elena", UserState::Inactive, "2026-09-02", "2026-11-30"),
        ],
        total,
        today: day("2026-12-14"),
    }
}

fn options() -> FilterOptions {
    let facet = |value: &str, label: &str, count: u64| Facet {
        value: value.into(),
        label: label.into(),
        count,
    };
    FilterOptions {
        areas: vec![
            facet("00000000-0000-0000-0000-000000000007", "Depósito", 19),
            facet("sin-area", "Sin área", 2),
        ],
        positions: vec![facet("Repositor", "Repositor", 4)],
        locations: vec![facet("Sucursal Rosario", "Sucursal Rosario", 7)],
    }
}

/// What the harness opens.
#[derive(Clone, Default)]
struct Setup {
    page: Option<UsersPage>,
    options: Option<FilterOptions>,
    popup: Option<Popup>,
    pending: Option<Pending>,
    leave: Option<(Uuid, Result<FutureLeave, String>)>,
    loading_more: bool,
}

#[component]
fn Harness(setup: Setup) -> impl IntoView {
    let query = use_query_map();
    let url = Memo::new(move |_| query.with(UsersQuery::from_params));
    let input = Memo::new(move |_| url.with(UsersQuery::input));
    let ui = Ui::new(
        input,
        url.with_untracked(|url| url.search.clone()),
        AccessUi::new(),
    );
    ui.popup.set(setup.popup);
    ui.pending.set(setup.pending);
    ui.leave.set(setup.leave);
    ui.loading_more.set(setup.loading_more);
    let options = Signal::stored(setup.options);
    view! {
        <Toolbar url ui options on_download=Callback::new(|()| true)/>
        <Confirmation ui/>
        {setup.page.map(|page| view! { <Listing page url ui/> })}
    }
}

fn render(path: &str, setup: Setup) -> String {
    let path = path.to_owned();
    Owner::new().with(move || {
        provide_context(RequestUrl::new(&path));
        view! {
            <Router>
                <Harness setup/>
            </Router>
        }
        .to_html()
    })
}

/// Asserts that `texts` appear in `html` in this order.
fn in_order(html: &str, texts: &[&str]) {
    let mut at = 0;
    for text in texts {
        let found = html[at..]
            .find(text)
            .unwrap_or_else(|| panic!("{text} after {at}: {html}"));
        at += found + text.len();
    }
}

#[test]
fn the_list_reads_as_the_artboard() {
    let html = render(
        "/admin/usuarios",
        Setup {
            page: Some(page(58)),
            ..Setup::default()
        },
    );
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    in_order(
        &html,
        &[
            ">Filtrar por:<",
            ">Estado<",
            ">Área<",
            ">Puesto<",
            r#"aria-label="Descargar CSV con los filtros aplicados""#,
            "Cantidad total: ",
            ">58<",
            " usuarios",
            ">Nombre<",
            ">Fecha de creación<",
            ", de la más nueva a la más vieja",
            ">Fecha de ingreso<",
            ">Estado<",
            r#"aria-label="Qué significa cada estado""#,
            // Newest first, as the server sent them.
            ">Alba Prueba<",
            ">alba@nexo.test<",
            ">12/12/2026<",
            ">01/03/2024<",
            ">Sin ingresar<",
            "desde el ",
            ">12/12/2026<",
            r#"aria-label="Acciones de Alba Prueba""#,
            ">Bruno Prueba<",
            ">10/12/2026<",
            ">Activo<",
            ">11/12/2026<",
            ">Elena Prueba<",
            ">02/09/2026<",
            ">Desactivado<",
            ">30/11/2026<",
            ">Cargar más<",
            ">3 de 58<",
        ],
    );
    let sorted = open_tags(&html, "aria-sort");
    assert_eq!(sorted.len(), 1, "{html}");
    assert_eq!(attr(sorted[0], "aria-sort"), Some("descending"));
    let pills: Vec<&str> = open_tags(&html, "data-status=")
        .into_iter()
        .filter_map(|tag| attr(tag, "data-status"))
        .collect();
    assert_eq!(pills, ["warning", "success", "neutral"]);
    // The download is a plain link to the CSV the browser downloads (not
    // the router), and the filter popups and the help are closed.
    let download = open_tags(&html, r#"data-usuarios="descargar""#)[0];
    assert_eq!(attr(download, "href"), Some("/admin/usuarios.csv"));
    assert_eq!(attr(download, "download"), Some(""));
    assert!(!html.contains(r#"role="dialog""#), "{html}");
    assert!(!html.contains(r#"role="tooltip""#), "{html}");
    for id in [
        "usuarios-estado",
        "usuarios-area",
        "usuarios-puesto",
        "usuarios-sede",
    ] {
        let button = open_tags(&html, &format!(r#"data-usuarios="{id}""#))[0];
        assert_eq!(attr(button, "aria-expanded"), Some("false"), "{button}");
        assert_eq!(attr(button, "aria-haspopup"), Some("dialog"), "{button}");
    }
    // Only the sorted column's header carries the order; no other header
    // is a control.
    assert!(
        !html.contains(">Puesto</th>"),
        "the table has no puesto column"
    );
}

#[test]
fn the_singular_total_and_the_last_page() {
    let mut one = page(1);
    one.rows.truncate(1);
    let html = render(
        "/admin/usuarios",
        Setup {
            page: Some(one),
            ..Setup::default()
        },
    );
    in_order(&html, &["Cantidad total: ", ">1<", " usuario<", ">1 de 1<"]);
    assert!(!html.contains(">Cargar más<"), "{html}");
    assert!(html.contains("No hay más usuarios"), "{html}");
}

#[test]
fn the_url_marks_its_filters_and_carries_them_to_the_csv() {
    let path = "/admin/usuarios?estado=activo&estado=desactivado&area=sin-area&buscar=sosa";
    let html = render(
        path,
        Setup {
            page: Some(page(3)),
            ..Setup::default()
        },
    );
    let badge = |id: &str| {
        let at = html
            .find(&format!(r#"data-usuarios="{id}""#))
            .unwrap_or_else(|| panic!("{id}"));
        let end = at + html[at..].find("</button>").unwrap();
        html[at..end].to_owned()
    };
    assert!(
        badge("usuarios-estado").contains(">2<"),
        "{}",
        badge("usuarios-estado")
    );
    assert!(badge("usuarios-area").contains(">1<"));
    assert!(!badge("usuarios-puesto").contains("elegido"));
    let download = open_tags(&html, r#"data-usuarios="descargar""#)[0];
    assert_eq!(
        attr(download, "href"),
        Some("/admin/usuarios.csv?estado=activo&amp;estado=desactivado&amp;area=sin-area&amp;buscar=sosa")
    );
}

#[test]
fn the_state_filter_lists_the_three_states() {
    let html = render(
        "/admin/usuarios?estado=desactivado",
        Setup {
            popup: Some(Popup::States),
            ..Setup::default()
        },
    );
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    let dialog = open_tags(&html, r#"role="dialog""#);
    assert_eq!(dialog.len(), 1, "{html}");
    assert_eq!(attr(dialog[0], "aria-label"), Some("Filtrar por estado"));
    let button = open_tags(&html, r#"data-usuarios="usuarios-estado""#)[0];
    assert_eq!(attr(button, "aria-expanded"), Some("true"));
    assert_eq!(open_tags(&html, r#"type="checkbox""#).len(), 3);
    in_order(
        &html,
        &[
            ">Activo<",
            ">Sin ingresar<",
            ">Desactivado<",
            ">Limpiar<",
            ">Aplicar<",
        ],
    );
    // No search inside the state filter.
    assert!(!html.contains(r#"role="searchbox""#), "{html}");
}

#[test]
fn the_area_filter_searches_its_options_with_their_counts() {
    let html = render(
        "/admin/usuarios",
        Setup {
            popup: Some(Popup::Areas),
            options: Some(options()),
            ..Setup::default()
        },
    );
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    let dialog = open_tags(&html, r#"role="dialog""#);
    assert_eq!(attr(dialog[0], "aria-label"), Some("Filtrar por área"));
    let search = open_tags(&html, r#"role="searchbox""#)[0];
    assert_eq!(attr(search, "aria-label"), Some("Buscar área"));
    in_order(
        &html,
        &[
            r#"aria-label="Buscar área""#,
            ">Depósito<",
            ">19<",
            ">Sin área<",
            ">2<",
            ">Limpiar<",
            ">Aplicar<",
        ],
    );
    // While the options load, it says so.
    let html = render(
        "/admin/usuarios",
        Setup {
            popup: Some(Popup::Positions),
            ..Setup::default()
        },
    );
    assert!(html.contains(">Cargando…<"), "{html}");
    let dialog = open_tags(&html, r#"role="dialog""#);
    assert_eq!(attr(dialog[0], "aria-label"), Some("Filtrar por puesto"));
    // The sedes of the catalogue, and how many the URL has on.
    let html = render(
        "/admin/usuarios?sede=Sucursal%20Rosario",
        Setup {
            options: Some(options()),
            popup: Some(Popup::Locations),
            ..Setup::default()
        },
    );
    let dialog = open_tags(&html, r#"role="dialog""#);
    assert_eq!(attr(dialog[0], "aria-label"), Some("Filtrar por sede"));
    in_order(&html, &["Buscar sede", ">Sucursal Rosario<", ">7<"]);
    assert_eq!(open_tags(&html, r#"type="checkbox""#).len(), 1, "{html}");
    let button = html.find(r#"data-usuarios="usuarios-sede""#).unwrap();
    let button = &html[button..button + html[button..].find("</button>").unwrap()];
    assert!(button.contains(">1<"), "{button}");
    assert!(button.contains(" elegido"), "{button}");
}

#[test]
fn the_state_help_explains_the_three_states() {
    let html = render(
        "/admin/usuarios",
        Setup {
            page: Some(page(3)),
            popup: Some(Popup::Help),
            ..Setup::default()
        },
    );
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    let button = open_tags(&html, r#"id="usuarios-estado-ayuda""#)[0];
    assert_eq!(attr(button, "aria-expanded"), Some("true"));
    assert_eq!(
        attr(button, "aria-describedby"),
        Some("usuarios-estado-tip")
    );
    let tip = open_tags(&html, r#"role="tooltip""#)[0];
    assert_eq!(attr(tip, "id"), Some("usuarios-estado-tip"));
    in_order(
        &html,
        &[
            ">Activo:<",
            " ya entró a Nexo, o su legajo no tiene cuenta para entrar.",
            ">Sin ingresar:<",
            " tiene una cuenta creada, pero todavía no entró nunca.",
            ">Desactivado:<",
            " no puede entrar; sus datos y su historial se conservan.",
            "La fecha es la del último cambio de estado.",
        ],
    );
}

#[test]
fn each_row_offers_what_the_server_accepts_for_its_state() {
    let menu = |row: &UserRow, editor: bool| {
        row_actions(row, editor)
            .into_iter()
            .map(|item| (item.key, item.label, item.detail, item.danger))
            .collect::<Vec<_>>()
    };
    let item = |key: &str, label: &str, detail: Option<&str>, danger: bool| {
        (
            key.to_owned(),
            label.to_owned(),
            detail.map(str::to_owned),
            danger,
        )
    };
    let profile = item("perfil", "Ver perfil", None, false);
    let deactivate = item("desactivar", "Desactivar usuario", None, true);
    let mut pending = row(
        1,
        "Alba",
        UserState::NotSignedIn,
        "2026-12-12",
        "2026-12-12",
    );
    let mut active = row(2, "Bruno", UserState::Active, "2026-12-10", "2026-12-11");
    let inactive = row(3, "Elena", UserState::Inactive, "2026-09-02", "2026-11-30");

    // #menu-fila: someone who signed in gets a password-reset link.
    active.has_account = true;
    assert_eq!(
        menu(&active, true),
        vec![
            profile.clone(),
            item("restablecer", "Restablecer contraseña", None, false),
            deactivate.clone(),
        ]
    );
    // A legajo without an account has nothing to reset.
    active.has_account = false;
    assert_eq!(
        menu(&active, true),
        vec![profile.clone(), deactivate.clone()]
    );
    // 03 #sin-ingresar: someone who never signed in gets the invitation
    // link again, with when it expires or expired.
    pending.invitation = Some(Invitation {
        expires_on: day("2026-12-10"),
        expired: true,
    });
    let again = |detail: Option<&str>| item("enlace", "Copiar enlace de nuevo", detail, false);
    assert_eq!(
        menu(&pending, true),
        vec![
            profile.clone(),
            again(Some("Su invitación venció el 10/12/2026.")),
            deactivate.clone(),
        ]
    );
    pending.invitation = Some(Invitation {
        expires_on: day("2026-12-19"),
        expired: false,
    });
    assert_eq!(
        menu(&pending, true)[1],
        again(Some("Su invitación vence el 19/12/2026."))
    );
    pending.invitation = None;
    assert_eq!(menu(&pending, true)[1], again(None));
    // #menu-reactivar: a deactivated person gets no link.
    let reactivate = vec![
        profile.clone(),
        item("reactivar", "Reactivar usuario", None, false),
    ];
    assert_eq!(menu(&inactive, true), reactivate);
    // Without `usuarios.editar`, no link of any kind.
    active.has_account = true;
    assert_eq!(
        menu(&active, false),
        vec![profile.clone(), deactivate.clone()]
    );
    assert_eq!(menu(&pending, false), vec![profile.clone(), deactivate]);
    assert_eq!(menu(&inactive, false), reactivate);
}

#[test]
fn nothing_matches_says_what_and_clears_both() {
    let empty = UsersPage {
        rows: Vec::new(),
        total: 0,
        today: day("2026-12-14"),
    };
    let html = render(
        "/admin/usuarios?area=sin-area&buscar=zapata",
        Setup {
            page: Some(empty.clone()),
            ..Setup::default()
        },
    );
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    in_order(
        &html,
        &[
            "Cantidad total: ",
            ">0<",
            ">No hay usuarios que coincidan con «zapata»<",
            "Revisá cómo está escrito el nombre o el email, o sacá algún filtro para buscar en \
             toda la organización.",
            ">Limpiar búsqueda y filtros<",
        ],
    );
    let clear = open_tags(&html, r#"href="/admin/usuarios""#);
    assert_eq!(clear.len(), 1, "{html}");
    assert!(!html.contains(">Cargar más<"), "{html}");
    assert!(!html.contains(" de 0<"), "no footer without rows: {html}");
    // Filters without a search, and a company with nobody yet.
    let html = render(
        "/admin/usuarios?estado=desactivado",
        Setup {
            page: Some(empty.clone()),
            ..Setup::default()
        },
    );
    assert!(
        html.contains(">No hay usuarios que coincidan con los filtros<"),
        "{html}"
    );
    let html = render(
        "/admin/usuarios",
        Setup {
            page: Some(empty),
            ..Setup::default()
        },
    );
    assert!(html.contains(">Todavía no hay usuarios<"), "{html}");
    assert!(!html.contains("Limpiar búsqueda y filtros"), "{html}");
}

#[test]
fn loading_more_keeps_the_rows_and_disables_the_button() {
    let html = render(
        "/admin/usuarios",
        Setup {
            page: Some(page(58)),
            loading_more: true,
            ..Setup::default()
        },
    );
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    in_order(
        &html,
        &[
            ">Elena Prueba<",
            "Cargando más usuarios…",
            ">Cargar más<",
            ">3 de 58<",
        ],
    );
    let more = html.find(">Cargar más<").unwrap();
    let tag = &html[html[..more].rfind("<button").unwrap()..more];
    assert!(tag.contains(" disabled"), "{tag}");
}

#[test]
fn the_download_names_the_file_and_its_rows() {
    assert_eq!(
        download_message(&page(58)),
        "Descargando usuarios-2026-12-14.csv con 58 usuarios del listado."
    );
    assert_eq!(
        download_message(&page(1)),
        "Descargando usuarios-2026-12-14.csv con 1 usuario del listado."
    );
}

#[test]
fn deactivating_asks_first_with_what_it_cancels() {
    let id = Uuid::from_u128(2);
    let pending = Pending::Deactivate {
        id,
        name: "Bruno Prueba".into(),
    };
    // While the count is on its way the action waits.
    let html = render(
        "/admin/usuarios",
        Setup {
            pending: Some(pending.clone()),
            ..Setup::default()
        },
    );
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    let dialog = open_tags(&html, r#"role="alertdialog""#)[0];
    assert_eq!(
        attr(dialog, "aria-labelledby"),
        Some("usuarios-confirmar-titulo")
    );
    in_order(
        &html,
        &[
            ">¿Desactivar a Bruno Prueba?<",
            ">Revisando sus solicitudes de licencia…<",
            ">Volver<",
            ">Sí, desactivar<",
        ],
    );
    let act = html.find(">Sí, desactivar<").unwrap();
    assert!(html[html[..act].rfind("<button").unwrap()..act].contains(" disabled"));

    // With the count: what happens, and the action is available.
    let leave = FutureLeave {
        pending: 1,
        approved: 1,
    };
    let html = render(
        "/admin/usuarios",
        Setup {
            pending: Some(pending.clone()),
            leave: Some((id, Ok(leave))),
            ..Setup::default()
        },
    );
    assert!(
        html.contains(
            "Deja de poder ingresar a Nexo y se cierran sus sesiones. Se van a cancelar 2 \
             solicitudes de licencia futuras"
        ),
        "{html}"
    );
    let act = html.find(">Sí, desactivar<").unwrap();
    assert!(!html[html[..act].rfind("<button").unwrap()..act].contains(" disabled"));

    // A refusal (the admin's own legajo): said, and the action stays off.
    let html = render(
        "/admin/usuarios",
        Setup {
            pending: Some(pending),
            leave: Some((id, Err("No podés desactivar tu propio legajo.".into()))),
            ..Setup::default()
        },
    );
    assert!(
        html.contains(">No podés desactivar tu propio legajo.<"),
        "{html}"
    );
    let act = html.find(">Sí, desactivar<").unwrap();
    assert!(html[html[..act].rfind("<button").unwrap()..act].contains(" disabled"));
}

#[test]
fn reactivating_asks_first_and_says_what_does_not_come_back() {
    let html = render(
        "/admin/usuarios",
        Setup {
            pending: Some(Pending::Reactivate {
                id: Uuid::from_u128(3),
                name: "Elena Prueba".into(),
            }),
            ..Setup::default()
        },
    );
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    in_order(
        &html,
        &[
            ">¿Reactivar a Elena Prueba?<",
            ">Vuelve a poder ingresar a Nexo. Las solicitudes de licencia que se cancelaron al \
             desactivarlo no se restauran.<",
            ">Volver<",
            ">Sí, reactivar<",
        ],
    );
    let act = html.find(">Sí, reactivar<").unwrap();
    assert!(!html[html[..act].rfind("<button").unwrap()..act].contains(" disabled"));
}
