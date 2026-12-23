//! What the Áreas and Puestos tabs render on the server for each state of
//! `design/usuarios-roles-ajustes/06-areas-y-puestos.html`: `#areas`,
//! `#area-menu`, `#eliminar-en-uso`, `#eliminar-area`, `#areas-vacio`,
//! `#nueva-area`, `#area-duplicada`, `#editar-area` and `#puestos`. The
//! data comes in fixed; the server functions are proven in
//! `super::catalog_tests` and the whole page, through HTTP, in
//! `crate::router` (`catalog_http`).

use leptos::prelude::*;
use leptos_router::params::ParamsMap;
use uuid::Uuid;

use super::catalog::{Catalog, Entry, Kind};
use super::catalog_page::{
    delete_text, entry_actions, form_href, form_in, list_href, CatalogList, DeleteDialog, Draft,
    EntryForm, ListUi, Target,
};
use crate::test_support::{attr, nesting_violations, open_tags};

fn entry(n: u128, name: &str, description: Option<&str>, people: u64) -> Entry {
    Entry {
        id: Uuid::from_u128(n),
        name: name.into(),
        description: description.map(str::to_owned),
        people,
        rules: 0,
        posts: 0,
    }
}

/// The áreas of the artboard.
fn areas() -> Catalog {
    let mut deposito = entry(
        3,
        "Depósito",
        Some("Recepción, guarda y preparación de pedidos."),
        19,
    );
    deposito.rules = 1;
    Catalog {
        entries: vec![
            entry(
                1,
                "Administración",
                Some("Contabilidad, compras y RR.HH."),
                8,
            ),
            entry(2, "Atención", Some("Mostrador y atención telefónica."), 14),
            deposito,
            entry(
                4,
                "Reparto",
                Some("Entregas en CABA y el Gran Buenos Aires."),
                15,
            ),
            entry(5, "Calidad", Some("Control de la mercadería que entra."), 0),
        ],
        without: 2,
    }
}

/// Renders `view` inside a router (the table's links and menus need it).
fn render<V: IntoView + 'static>(view: impl FnOnce() -> V + Send + Sync + 'static) -> String {
    Owner::new().with(move || {
        use leptos_router::components::Router;
        use leptos_router::location::RequestUrl;
        provide_context(RequestUrl::new("/admin/ajustes?tab=areas"));
        view! { <Router>{view()}</Router> }.to_html()
    })
}

fn list(
    kind: Kind,
    catalog: Catalog,
    setup: impl FnOnce(ListUi) + Send + Sync + 'static,
) -> String {
    render(move || {
        let ui = ListUi::new(kind);
        setup(ui);
        view! {
            <CatalogList catalog ui/>
            <DeleteDialog ui/>
        }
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
fn the_urls_of_the_tabs_and_their_forms() {
    let query = |raw: &str| crate::employees::users::params(raw);
    let area = Uuid::from_u128(3);
    assert_eq!(list_href(Kind::Area), "/admin/ajustes?tab=areas");
    assert_eq!(
        form_href(Kind::Area, None),
        "/admin/ajustes?tab=areas&area=nueva"
    );
    assert_eq!(
        form_href(Kind::Position, Some(area)),
        format!("/admin/ajustes?tab=puestos&puesto={area}")
    );
    assert_eq!(
        form_in(&query("tab=areas&area=nueva"), "areas"),
        Some((Kind::Area, Target::New))
    );
    assert_eq!(
        form_in(&query(&format!("tab=areas&area={area}")), "areas"),
        Some((Kind::Area, Target::Edit(area)))
    );
    assert_eq!(
        form_in(&query("tab=puestos&puesto=nuevo"), "puestos"),
        Some((Kind::Position, Target::New))
    );
    assert_eq!(
        form_in(&query("tab=areas&area=otra"), "areas"),
        Some((Kind::Area, Target::Unknown))
    );
    // Only on its own tab, and only with its key.
    assert_eq!(form_in(&query("tab=areas&puesto=nuevo"), "areas"), None);
    assert_eq!(form_in(&query("tab=general&area=nueva"), "general"), None);
    assert_eq!(form_in(&ParamsMap::new(), "areas"), None);
}

#[test]
fn areas_reads_as_the_artboard() {
    let html = list(Kind::Area, areas(), |_| {});
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    in_order(
        &html,
        &[
            r#"aria-label="Buscar área""#,
            ">5</b>",
            " áreas · 2 personas sin área",
            ">Nombre<",
            ">Personas<",
            ">Administración</b>",
            ">Contabilidad, compras y RR.HH.</small>",
            ">Atención</b>",
            ">Depósito</b>",
            ">Reparto</b>",
            ">Calidad</b>",
        ],
    );
    // The people of each área open the users list filtered by it; none is
    // a plain 0.
    let links = open_tags(&html, r#"aria-label="Ver las personas de Depósito""#);
    assert_eq!(links.len(), 1, "{html}");
    assert_eq!(
        attr(links[0], "href"),
        Some(format!("/admin/usuarios?area={}", Uuid::from_u128(3)).as_str())
    );
    assert!(html.contains(">19</a>"), "{html}");
    assert!(!html.contains("Ver las personas de Calidad"), "{html}");
    assert!(html.contains(">0</span>"), "{html}");
    // One menu per row, named after it.
    let menus = open_tags(&html, r#"aria-label="Acciones del área "#);
    assert_eq!(menus.len(), 5, "{html}");
    assert!(html.contains(r#"aria-label="Acciones del área Depósito""#));
    // No dialog until a row asks.
    assert!(!html.contains("alertdialog"), "{html}");
}

#[test]
fn area_menu_edits_or_deletes() {
    let items: Vec<(String, String, bool)> = entry_actions(Kind::Area)
        .into_iter()
        .map(|item| (item.key, item.label, item.danger))
        .collect();
    assert_eq!(
        items,
        [
            ("editar".into(), "Editar área".into(), false),
            ("eliminar".into(), "Eliminar área".into(), true),
        ]
    );
    let labels: Vec<String> = entry_actions(Kind::Position)
        .into_iter()
        .map(|item| item.label)
        .collect();
    assert_eq!(labels, ["Editar puesto", "Eliminar puesto"]);
}

#[test]
fn eliminar_en_uso_says_what_uses_it() {
    let deposito = areas().entries[2].clone();
    let html = list(Kind::Area, areas(), move |ui| ui.ask(deposito));
    let dialog = open_tags(&html, r#"role="alertdialog""#);
    assert_eq!(dialog.len(), 1, "{html}");
    assert!(html.contains(">No podés eliminar Depósito</h2>"), "{html}");
    assert!(
        html.contains(
            "Tiene 19 personas asignadas. Pasalas a otra área desde su perfil y volvé a \
             intentarlo. Las reglas de aprobación que usan Depósito también tienen que cambiar \
             de área."
        ),
        "{html}"
    );
    // "Ver las 19 personas", then "Entendido" (the focus); no delete.
    let start = html.find(r#"role="alertdialog""#).unwrap();
    let dialog = &html[start..];
    in_order(dialog, &[">Ver las 19 personas<", ">Entendido<"]);
    let link = open_tags(dialog, "<a ")
        .into_iter()
        .find(|tag| tag.contains("/admin/usuarios"))
        .expect("the people");
    assert_eq!(
        attr(link, "href"),
        Some(format!("/admin/usuarios?area={}", Uuid::from_u128(3)).as_str())
    );
    let focus = open_tags(dialog, "data-autofocus");
    assert_eq!(focus.len(), 1, "{dialog}");
    assert!(!dialog.contains(">Eliminar área<"), "{dialog}");
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
}

#[test]
fn eliminar_area_asks_first() {
    let calidad = areas().entries[4].clone();
    let html = list(Kind::Area, areas(), move |ui| ui.ask(calidad));
    assert!(html.contains(">¿Eliminar el área Calidad?</h2>"), "{html}");
    assert!(
        html.contains("No tiene personas asignadas. Se borra de la lista y no se puede deshacer."),
        "{html}"
    );
    let start = html.find(r#"role="alertdialog""#).unwrap();
    let dialog = &html[start..];
    in_order(dialog, &[">Cancelar<", ">Eliminar área<"]);
    // The safe answer has the focus.
    let cancel = open_tags(dialog, "data-autofocus")[0];
    assert!(cancel.starts_with("<button"), "{cancel}");
    assert_eq!(
        delete_text(Kind::Position, &entry(9, "Vacante", None, 0)),
        (
            "¿Eliminar el puesto Vacante?".to_owned(),
            "Nadie tiene este puesto. Se borra de la lista y no se puede deshacer.".to_owned(),
            false
        )
    );
}

#[test]
fn areas_vacio_invites_to_create_the_first() {
    let html = list(Kind::Area, Catalog::default(), |_| {});
    assert!(html.contains("Todavía no hay áreas"), "{html}");
    assert!(
        html.contains(
            "Las áreas agrupan a las personas para los filtros de Usuarios, los reportes y las \
             reglas de aprobación."
        ),
        "{html}"
    );
    let create = open_tags(&html, r#"href="/admin/ajustes?tab=areas&amp;area=nueva""#);
    assert_eq!(create.len(), 1, "{html}");
    assert!(html.contains(">Crear área<"), "{html}");
    // No search, no count, no table.
    assert!(!html.contains("Buscar área"), "{html}");
    assert!(!html.contains("<table"), "{html}");
}

#[test]
fn a_search_keeps_the_names_that_hold_it() {
    let html = list(Kind::Area, areas(), |ui| ui.search.set("  DEP ".into()));
    assert!(html.contains(">Depósito</b>"), "{html}");
    assert!(!html.contains(">Atención</b>"), "{html}");
    // The count is of the whole list.
    assert!(html.contains(" áreas · 2 personas sin área"), "{html}");
    let html = list(Kind::Area, areas(), |ui| ui.search.set("zzz".into()));
    assert!(
        html.contains("No hay áreas que coincidan con «zzz»"),
        "{html}"
    );
}

/// The form of `kind`, for `entry` (none: a new one), after `setup`.
fn form(
    kind: Kind,
    entry: Option<Entry>,
    setup: impl FnOnce(Draft) + Send + Sync + 'static,
) -> String {
    render(move || {
        let draft = Draft::new(entry.as_ref());
        setup(draft);
        view! { <EntryForm kind entry draft/> }
    })
}

fn submit(html: &str) -> &str {
    let tags = open_tags(html, r#"type="submit""#);
    assert_eq!(tags.len(), 1, "{html}");
    tags[0]
}

#[test]
fn nueva_area_asks_for_a_name_and_an_optional_description() {
    let html = form(Kind::Area, None, |_| {});
    assert_eq!(nesting_violations(&html), Vec::<String>::new());
    in_order(
        &html,
        &[
            ">Detalles</h2>",
            "Nombre del área",
            "0/60",
            "Descripción",
            "(opcional)",
            "0/100",
            ">Cancelar<",
            ">Crear área<",
        ],
    );
    let name = open_tags(&html, r#"id="ajustes-area-nombre""#)[0];
    assert_eq!(attr(name, "maxlength"), Some("60"));
    assert!(name.contains(" required"), "{name}");
    let description = open_tags(&html, r#"id="ajustes-area-descripcion""#)[0];
    assert_eq!(attr(description, "maxlength"), Some("100"));
    // Nothing typed: "Crear área" is not usable yet.
    assert!(submit(&html).contains(" disabled"), "{html}");
    let cancel = open_tags(&html, r#"href="/admin/ajustes?tab=areas""#);
    assert_eq!(cancel.len(), 1, "{html}");
    // A name makes it usable.
    let html = form(Kind::Area, None, |draft| draft.name.set("Calidad".into()));
    assert!(!submit(&html).contains(" disabled"), "{html}");
    assert!(html.contains("7/60"), "{html}");
}

#[test]
fn area_duplicada_says_which_one_has_the_name() {
    let html = form(Kind::Area, None, |draft| {
        draft.name.set("depósito".into());
        draft.refused(
            Kind::Area,
            "depósito",
            "Ya existe un área llamada «Depósito».".into(),
        );
    });
    assert!(
        html.contains("Ya existe un área llamada «Depósito»."),
        "{html}"
    );
    let name = open_tags(&html, r#"id="ajustes-area-nombre""#)[0];
    assert_eq!(attr(name, "aria-invalid"), Some("true"), "{name}");
    assert_eq!(attr(name, "value"), Some("depósito"));
    // The taken name cannot be sent again; another one can.
    assert!(submit(&html).contains(" disabled"), "{html}");
    let html = form(Kind::Area, None, |draft| {
        draft.refused(
            Kind::Area,
            "depósito",
            "Ya existe un área llamada «Depósito».".into(),
        );
        draft.name.set("Depósito norte".into());
    });
    assert!(!html.contains("Ya existe"), "{html}");
    assert!(!submit(&html).contains(" disabled"), "{html}");
    // Any other refusal goes above the answers.
    let html = form(Kind::Area, None, |draft| {
        draft.name.set("Calidad".into());
        draft.refused(
            Kind::Area,
            "Calidad",
            crate::leaves::failures::UNEXPECTED_FAILURE.into(),
        );
    });
    assert_eq!(open_tags(&html, r#"role="alert""#).len(), 1, "{html}");
    assert!(html.contains(crate::leaves::failures::UNEXPECTED_FAILURE));
}

#[test]
fn editar_area_shows_it_and_who_sees_the_new_name() {
    let deposito = areas().entries[2].clone();
    let html = form(Kind::Area, Some(deposito), |_| {});
    let name = open_tags(&html, r#"id="ajustes-area-nombre""#)[0];
    assert_eq!(attr(name, "value"), Some("Depósito"));
    assert!(
        html.contains(">Recepción, guarda y preparación de pedidos.</textarea>"),
        "{html}"
    );
    assert!(
        html.contains(
            "19 personas están en esta área. Si le cambiás el nombre, lo ven con el nombre nuevo \
             en su perfil y en los filtros."
        ),
        "{html}"
    );
    in_order(&html, &[">Cancelar<", ">Guardar cambios<"]);
    assert!(!submit(&html).contains(" disabled"), "{html}");
    // Nobody in it: no notice.
    let calidad = areas().entries[4].clone();
    let html = form(Kind::Area, Some(calidad), |_| {});
    assert!(!html.contains("en esta área"), "{html}");
}

#[test]
fn puestos_lists_each_with_its_people() {
    let html = list(
        Kind::Position,
        Catalog {
            entries: vec![
                entry(1, "Analista de RR.HH.", None, 2),
                entry(2, "Cajero, turno tarde", None, 13),
                entry(3, "Vacante", None, 0),
            ],
            without: 3,
        },
        |_| {},
    );
    in_order(
        &html,
        &[
            r#"aria-label="Buscar puesto""#,
            ">3</b>",
            " puestos · 3 personas sin puesto",
            ">Analista de RR.HH.</b>",
            ">Cajero, turno tarde</b>",
            ">Vacante</b>",
        ],
    );
    // A position's people: the users list filtered by its name.
    let link = open_tags(
        &html,
        r#"aria-label="Ver las personas de Cajero, turno tarde""#,
    )[0];
    assert_eq!(
        attr(link, "href"),
        Some("/admin/usuarios?puesto=Cajero%2C%20turno%20tarde")
    );
    assert_eq!(
        open_tags(&html, r#"aria-label="Acciones del puesto "#).len(),
        3,
        "{html}"
    );
    // Its form says "puesto".
    let html = form(Kind::Position, None, |_| {});
    assert!(html.contains("Nombre del puesto"), "{html}");
    assert!(html.contains(">Crear puesto<"), "{html}");
    let held = entry(2, "Cajero", None, 1);
    let html = form(Kind::Position, Some(held), |_| {});
    assert!(html.contains("1 persona tiene este puesto."), "{html}");
}

#[test]
fn sedes_lists_each_with_its_people() {
    let sedes = Catalog {
        entries: vec![
            entry(1, "Casa central", Some("Av. Caseros 3039"), 20),
            entry(2, "Sucursal Rosario", None, 7),
            entry(3, "Vacía", None, 0),
        ],
        without: 2,
    };
    let html = list(Kind::Location, sedes.clone(), |_| {});
    in_order(
        &html,
        &[
            r#"aria-label="Buscar sede""#,
            ">3</b>",
            " sedes · 2 personas sin sede",
            ">Casa central</b>",
            ">Av. Caseros 3039</small>",
            ">Sucursal Rosario</b>",
            ">Vacía</b>",
        ],
    );
    // A sede's people: the users list filtered by its name.
    let link = open_tags(
        &html,
        r#"aria-label="Ver las personas de Sucursal Rosario""#,
    )[0];
    assert_eq!(
        attr(link, "href"),
        Some("/admin/usuarios?sede=Sucursal%20Rosario")
    );
    assert_eq!(
        open_tags(&html, r#"aria-label="Acciones de la sede "#).len(),
        3,
        "{html}"
    );
    // In use: refused, with the link to its people.
    let rosario = sedes.entries[1].clone();
    let html = list(Kind::Location, sedes.clone(), move |ui| ui.ask(rosario));
    let dialog = &html[html.find(r#"role="alertdialog""#).unwrap()..];
    in_order(
        dialog,
        &[
            ">No podés eliminar Sucursal Rosario</h2>",
            "Tiene 7 personas asignadas. Pasalas a otra sede desde su perfil y volvé a \
             intentarlo.",
            ">Ver las 7 personas<",
            ">Entendido<",
        ],
    );
    let people = open_tags(dialog, r#"href="/admin/usuarios?sede=Sucursal%20Rosario""#);
    assert_eq!(people.len(), 1, "{dialog}");
    // Not in use: asked first.
    assert_eq!(
        delete_text(Kind::Location, &sedes.entries[2]),
        (
            "¿Eliminar la sede Vacía?".to_owned(),
            "No tiene personas asignadas. Se borra de la lista y no se puede deshacer.".to_owned(),
            false
        )
    );
    // No sedes yet, and none that match.
    let html = list(Kind::Location, Catalog::default(), |_| {});
    assert!(html.contains("Todavía no hay sedes"), "{html}");
    let html = list(Kind::Location, sedes, |ui| ui.search.set("zzz".into()));
    assert!(
        html.contains("No hay sedes que coincidan con «zzz»"),
        "{html}"
    );
    // Its form says "sede".
    let held = entry(2, "Sucursal Rosario", None, 7);
    let html = form(Kind::Location, Some(held), |_| {});
    assert!(html.contains("Nombre de la sede"), "{html}");
    assert!(html.contains("7 personas están en esta sede."), "{html}");
}
