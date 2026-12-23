//! What the screens of the segmentation render on the server for the states
//! that are not in the URL (the artboards `01-segmentacion.html` and
//! `04-segmentos-en-el-perfil.html` of `design/segmentacion/`), with fixed
//! data, and their pure rules. The states of the URL are proven through
//! HTTP in `crate::router` (`segmentation_page_http`), and what the dialogs
//! write in `super::tests`.

use leptos_router::components::Router;
use leptos_router::location::RequestUrl;

use super::page::{
    Ask, AxisDialogs, Grid, PageUi, SegmentationPage, COUNTING, PAGE_HREF, SUBTITLE,
};
use super::people_dialog::{HoldersPaging, PeopleView};
use super::profile_card::{PublicSegments, SegmentsCard, SegmentsUi};
use super::*;
use crate::employees::users::params;
use crate::test_support::{attr, nesting_violations, open_tags};

fn render<V: IntoView + 'static>(view: impl FnOnce() -> V + Send + Sync + 'static) -> String {
    let html = Owner::new().with(move || {
        provide_context(RequestUrl::new(PAGE_HREF));
        view! { <Router>{view()}</Router> }.to_html()
    });
    assert_eq!(nesting_violations(&html), Vec::<String>::new(), "{html}");
    html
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

fn value(axis: AxisKey, n: u128, name: &str, total: u64, active: u64) -> AxisValue {
    AxisValue {
        key: ValueKey {
            axis,
            id: Uuid::from_u128(n),
        },
        name: name.into(),
        archived: false,
        people_total: total,
        people_active: active,
        posts: 0,
    }
}

/// Used by `people` persons and `posts` publications.
fn used(people: u64, posts: u64) -> ValueUse {
    ValueUse { people, posts }
}

const PROYECTO: AxisKey = AxisKey::Custom(Uuid::from_u128(0x90));

fn area(values: u128) -> Axis {
    Axis {
        key: AxisKey::Area,
        name: "Área".into(),
        system: true,
        visibility: Visibility::Everyone,
        values: (1..=values)
            .map(|n| value(AxisKey::Area, n, &format!("Área {n}"), n as u64 - 1, 0))
            .collect(),
        posts: 0,
    }
}

/// "Proyecto" of the artboard, with an archived value.
fn proyecto() -> Axis {
    let mut old = value(PROYECTO, 0x13, "Mudanza", 1, 1);
    old.archived = true;
    Axis {
        key: PROYECTO,
        name: "Proyecto".into(),
        system: false,
        visibility: Visibility::SelfAndAdmins,
        values: vec![
            value(PROYECTO, 0x11, "Apertura Rosario", 6, 5),
            value(PROYECTO, 0x12, "Inventario anual", 0, 0),
            old,
        ],
        posts: 0,
    }
}

fn turno() -> Axis {
    Axis {
        key: AxisKey::Custom(Uuid::from_u128(0x91)),
        name: "Turno".into(),
        system: false,
        visibility: Visibility::Everyone,
        values: Vec::new(),
        posts: 0,
    }
}

fn grid(axes: Vec<Axis>, setup: impl FnOnce(PageUi) + Send + Sync + 'static) -> String {
    render(move || {
        let ui = PageUi::new();
        setup(ui);
        view! {
            <Grid axes ui/>
            <AxisDialogs ui/>
        }
    })
}

#[test]
fn a_card_per_axis_and_the_dashed_one() {
    let html = grid(vec![area(2), proyecto(), turno()], |_| {});
    in_order(
        &html,
        &[
            ">Área</h2>",
            "Visibilidad: Todos",
            ">De sistema<",
            ">Área 1</span>",
            ">Área 2</span>",
            ">Administrar en Ajustes › Áreas<",
            ">Proyecto</h2>",
            "Visibilidad: La propia persona y administradores",
            r#"aria-label="Acciones de Proyecto""#,
            ">Apertura Rosario</span>",
            r#"aria-label="Editar Apertura Rosario""#,
            r#"aria-label="Eliminar Apertura Rosario""#,
            ">Inventario anual</span>",
            ">Mudanza</span>",
            ">Archivado<",
            r#"aria-label="Desarchivar Mudanza""#,
            r#"aria-label="Agregar valor a Proyecto""#,
            ">Turno</h2>",
            "Todavía no tiene valores. Sin valores no aparece al elegir la audiencia.",
            r#"aria-label="Agregar valor a Turno""#,
            ">Nueva segmentación<",
        ],
    );
    // A system axis is only read: one mark, no menu, no edits.
    assert_eq!(html.matches(">De sistema<").count(), 1, "{html}");
    assert!(!html.contains("Acciones de Área"), "{html}");
    assert!(!html.contains("Editar Área 1"), "{html}");
    assert_eq!(html.matches(r#"aria-label="Desarchivar "#).count(), 1);
    // Each count opens its people, saying when some are deactivated; a
    // system value nobody has is a plain 0.
    let people = |label: &str| -> String {
        let link = open_tags(&html, &format!(r#"aria-label="{label}""#));
        assert_eq!(link.len(), 1, "{label}: {html}");
        attr(link[0], "href").unwrap().to_owned()
    };
    let rosario = ValueKey {
        axis: PROYECTO,
        id: Uuid::from_u128(0x11),
    };
    assert_eq!(
        people("Ver las 6 personas de Apertura Rosario, 1 desactivada"),
        format!("/admin/segmentacion?ver={}", rosario.slug())
    );
    people("Agregar personas a Inventario anual");
    people("Ver a la persona de Mudanza");
    assert!(!html
        .contains(r#"href="/admin/segmentacion?ver=area.00000000-0000-0000-0000-000000000001"#));
    assert!(
        html.contains(r#"href="/admin/segmentacion?ver=area.00000000-0000-0000-0000-000000000002"#)
    );
    assert!(
        html.contains(r#"href="/admin/ajustes?tab=areas""#),
        "{html}"
    );
    // The hint of the dashed card is only for who has none of their own.
    let hint = "Sumá las que use tu organización: Turno, Convenio, Proyecto…";
    assert!(!html.contains(hint), "{html}");
    assert!(grid(vec![area(2)], |_| {}).contains(hint));
    // Nothing is asked until somebody does.
    assert!(!html.contains("aria-modal"), "{html}");
}

#[test]
fn six_values_then_the_rest() {
    let html = grid(vec![area(8)], |_| {});
    assert!(html.contains(">Área 6</span>"), "{html}");
    assert!(!html.contains(">Área 7</span>"), "{html}");
    let more = open_tags(&html, "aria-expanded");
    assert_eq!(more.len(), 1, "{html}");
    assert_eq!(attr(more[0], "aria-expanded"), Some("false"));
    assert!(html.contains("Ver 2 más"), "{html}");
    let html = grid(vec![area(8)], |ui| ui.expanded.set(vec![AxisKey::Area]));
    assert!(html.contains(">Área 8</span>"), "{html}");
    assert!(html.contains("Ver menos"), "{html}");
    // Six fit: no button.
    assert!(!grid(vec![area(6)], |_| {}).contains("aria-expanded"));
}

#[test]
fn the_dialogs_that_name_an_axis_or_a_value() {
    // A new one: blank, for everyone, not savable yet.
    let html = grid(vec![area(1)], |ui| ui.open(Ask::NewAxis));
    assert_eq!(open_tags(&html, r#"role="dialog""#).len(), 1, "{html}");
    in_order(
        &html,
        &[
            ">Nueva segmentación</h2>",
            ">Nombre",
            r#"placeholder="Por ejemplo, Convenio""#,
            ">Visibilidad",
            ">Todos</option>",
            ">La propia persona y administradores</option>",
            ">Solo administradores</option>",
            "Quién ve este dato en cada perfil.",
            "Cualquiera que pueda ver el perfil.",
            ">Cancelar<",
            ">Guardar<",
        ],
    );
    let submit = |html: &str| open_tags(html, r#"type="submit""#)[0].contains(" disabled");
    assert!(submit(&html), "{html}");
    // Editing: what it has; its button works.
    let html = grid(vec![proyecto()], |ui| ui.open(Ask::EditAxis(proyecto())));
    assert!(html.contains(">Editar segmentación</h2>"), "{html}");
    let name = open_tags(&html, r#"id="seg-nombre""#)[0];
    assert_eq!(attr(name, "value"), Some("Proyecto"));
    assert_eq!(attr(name, "maxlength"), Some("60"));
    let chosen = open_tags(&html, r#"value="propia_y_admin""#)[0];
    assert!(chosen.contains(" selected"), "{html}");
    assert!(html.contains("Sus compañeros no lo ven."), "{html}");
    assert!(!submit(&html), "{html}");
    // A taken name goes under the name; anything else above the answers.
    let html = grid(vec![proyecto()], |ui| {
        ui.open(Ask::NewAxis);
        ui.name.set("proyecto".into());
        assert!(ui.begin());
        assert!(!ui.begin(), "one at a time");
        ui.answered(Err(ServerFnError::new(axis_taken("Proyecto"))));
    });
    assert!(html.contains("Ya existe una segmentación llamada «Proyecto»."));
    assert!(html.contains(r#"aria-invalid="true""#), "{html}");
    let html = grid(vec![proyecto()], |ui| {
        ui.open(Ask::EditAxis(proyecto()));
        ui.begin();
        ui.answered(Err(ServerFnError::new(AXIS_NOT_FOUND)));
    });
    let alert = html.find(r#"role="alert""#).expect("the alert");
    assert!(html[alert..].contains(AXIS_NOT_FOUND), "{html}");

    let new = Ask::NewValue {
        axis: PROYECTO,
        axis_name: "Proyecto".into(),
    };
    let html = grid(vec![proyecto()], |ui| ui.open(new));
    assert!(html.contains(">Nuevo valor de Proyecto</h2>"), "{html}");
    assert!(!html.contains("Visibilidad</"), "{html}");
    let edit = |value: AxisValue| Ask::EditValue {
        axis_name: "Proyecto".into(),
        value,
    };
    let ask = edit(proyecto().values[0].clone());
    let html = grid(vec![proyecto()], |ui| ui.open(ask));
    in_order(
        &html,
        &[
            ">Editar valor de Proyecto</h2>",
            r#"value="Apertura Rosario""#,
            "Las 6 personas que lo tienen pasan a verlo con el nombre nuevo.",
        ],
    );
    let ask = edit(proyecto().values[1].clone());
    let html = grid(vec![proyecto()], |ui| ui.open(ask));
    assert!(!html.contains("pasan a verlo"), "{html}");
    let mut addressed = proyecto().values[0].clone();
    addressed.posts = 1;
    let ask = edit(addressed);
    let html = grid(vec![proyecto()], |ui| ui.open(ask));
    assert!(
        html.contains(
            "Las 6 personas y las publicaciones que lo usan pasan a verlo con el nombre nuevo."
        ),
        "{html}"
    );
}

#[test]
fn a_value_nobody_has_is_asked_and_one_in_use_offers_archiving() {
    let ask = |n: usize| Ask::DeleteValue {
        axis_name: "Proyecto".into(),
        value: proyecto().values[n].clone(),
    };
    let html = grid(vec![proyecto()], move |ui| ui.open(ask(1)));
    assert_eq!(open_tags(&html, r#"role="alertdialog""#).len(), 1);
    in_order(
        &html,
        &[
            ">¿Eliminar «Inventario anual»?</h2>",
            "Ninguna persona lo tiene y ninguna publicación lo usa. Se borra de Proyecto y no se \
             puede deshacer.",
            ">Cancelar<",
            ">Eliminar valor<",
        ],
    );
    assert!(!html.contains(">Archivar<"), "{html}");
    // In use: why, its people, archiving (S8), and no delete.
    let html = grid(vec![proyecto()], move |ui| ui.open(ask(0)));
    let dialog = &html[html.find(r#"role="alertdialog""#).unwrap()..];
    in_order(
        dialog,
        &[
            ">No podés eliminar «Apertura Rosario»</h2>",
            &value_in_use_text(used(6, 0), false),
            ">Ver las 6 personas<",
            ">Archivar<",
            ">Entendido<",
        ],
    );
    assert!(!dialog.contains(">Eliminar valor<"), "{dialog}");
    // Already archived: nothing to archive.
    let html = grid(vec![proyecto()], move |ui| ui.open(ask(2)));
    let dialog = &html[html.find(r#"role="alertdialog""#).unwrap()..];
    assert!(dialog.contains(">Ver a la persona<"), "{dialog}");
    assert!(!dialog.contains(">Archivar<"), "{dialog}");
    assert!(!dialog.contains("archivalo"), "{dialog}");
    // Only a publication uses it (T5): no people to see, and archiving.
    let html = grid(vec![proyecto()], move |ui| {
        let mut value = proyecto().values[1].clone();
        value.posts = 2;
        ui.open(Ask::DeleteValue {
            axis_name: "Proyecto".into(),
            value,
        });
    });
    let dialog = &html[html.find(r#"role="alertdialog""#).unwrap()..];
    in_order(
        dialog,
        &[
            ">No podés eliminar «Inventario anual»</h2>",
            &value_in_use_text(used(0, 2), false),
            ">Archivar<",
            ">Entendido<",
        ],
    );
    assert!(!dialog.contains("Ver las"), "{dialog}");
    // Nobody had it when the page was read, but somebody does now: the
    // server's refusal, and archiving instead of deleting.
    let html = grid(vec![proyecto()], move |ui| {
        ui.open(ask(1));
        ui.begin();
        ui.answered(Err(ServerFnError::new(value_in_use_text(
            used(1, 0),
            false,
        ))));
    });
    let dialog = &html[html.find(r#"role="alertdialog""#).unwrap()..];
    in_order(
        dialog,
        &[
            ">No podés eliminar «Inventario anual»</h2>",
            &value_in_use_text(used(1, 0), false),
            ">Archivar<",
            ">Entendido<",
        ],
    );
    assert!(!dialog.contains(">Eliminar valor<"), "{dialog}");
}

#[test]
fn an_axis_is_deleted_only_when_nobody_has_its_values() {
    let html = grid(vec![turno()], |ui| ui.open(Ask::DeleteAxis(turno())));
    in_order(
        &html,
        &[
            ">¿Eliminar la segmentación Turno?</h2>",
            "No tiene valores. Deja de aparecer en los perfiles y al elegir la audiencia, y no se \
             puede deshacer.",
            ">Cancelar<",
            ">Eliminar segmentación<",
        ],
    );
    let html = grid(vec![proyecto()], |ui| ui.open(Ask::DeleteAxis(proyecto())));
    let dialog = &html[html.find(r#"role="alertdialog""#).unwrap()..];
    in_order(
        dialog,
        &[
            ">No podés eliminar la segmentación Proyecto</h2>",
            &axis_in_use_text("Proyecto", used(7, 0)),
            ">Entendido<",
        ],
    );
    assert!(!dialog.contains(">Eliminar segmentación<"), "{dialog}");
    // Or a publication is addressed to them.
    let mut addressed = proyecto();
    addressed.posts = 2;
    let html = grid(vec![proyecto()], |ui| ui.open(Ask::DeleteAxis(addressed)));
    assert!(
        html.contains(
            "Hay 7 personas con un valor de Proyecto y 2 publicaciones del Muro o de Noticias \
             dirigidas a sus valores."
        ),
        "{html}"
    );
    // With values nobody has, it says that they go too.
    let mut empty = proyecto();
    empty.values.retain(|value| value.people_total == 0);
    let html = grid(vec![proyecto()], |ui| ui.open(Ask::DeleteAxis(empty)));
    assert!(
        html.contains(
            "Se borra con su valor, que nadie tiene. Deja de aparecer en los perfiles y al elegir \
             la audiencia, y no se puede deshacer."
        ),
        "{html}"
    );
}

#[test]
fn an_answer_closes_the_dialog_reads_again_and_says_it() {
    Owner::new().with(|| {
        let ui = PageUi::new();
        ui.open(Ask::NewAxis);
        assert!(ui.begin());
        ui.answered(Ok("Creaste la segmentación Turno.".into()));
        assert_eq!(ui.ask.get_untracked(), None);
        assert_eq!(ui.refresh.get_untracked(), 1);
        assert!(!ui.busy.get_untracked());
        assert_eq!(
            ui.notice.get_untracked().as_deref(),
            Some("Creaste la segmentación Turno.")
        );
        // The next action starts from no message.
        ui.open(Ask::NewAxis);
        assert_eq!(ui.notice.get_untracked(), None);
        assert_eq!(ui.name.get_untracked(), "");
    });
}

#[test]
fn the_people_of_a_value_are_in_the_url() {
    let key = ValueKey {
        axis: PROYECTO,
        id: Uuid::from_u128(0x11),
    };
    let view = |adding: bool, search: &str| PeopleView {
        value: key,
        adding,
        search: search.into(),
    };
    let base = format!("/admin/segmentacion?ver={}", key.slug());
    for (view, href) in [
        (view(false, ""), base.clone()),
        (
            view(false, "ana ríos"),
            format!("{base}&buscar=ana%20r%C3%ADos"),
        ),
        (view(true, ""), format!("{base}&agregar=si")),
        (view(true, "nico"), format!("{base}&agregar=si&buscar=nico")),
    ] {
        assert_eq!(view.href(), href);
        let query = params(href.split_once('?').unwrap().1);
        assert_eq!(PeopleView::from_params(&query), Some(view));
    }
    assert_eq!(PeopleView::from_params(&params("")), None);
    assert_eq!(PeopleView::from_params(&params("ver=otra")), None);
    // Nobody is added to a value of the system: its list.
    let area = ValueKey {
        axis: AxisKey::Area,
        id: Uuid::from_u128(1),
    };
    let query = params(&format!("ver={}&agregar=si", area.slug()));
    assert!(!PeopleView::from_params(&query).unwrap().adding);
}

#[test]
fn load_more_appends_once_and_ends_with_the_server() {
    let holder = |n: u128| Holder {
        id: Uuid::from_u128(n),
        first_name: format!("P{n}"),
        last_name: "Prueba".into(),
        email: format!("p{n}@a.dev"),
        active: true,
    };
    let cursor = |n: u128| HolderCursor {
        first_name: format!("P{n}"),
        last_name: "Prueba".into(),
        id: Uuid::from_u128(n),
    };
    let page = |rows: &[u128], total: u64, next: Option<u128>| HoldersPage {
        rows: rows.iter().map(|n| holder(*n)).collect(),
        total,
        next: next.map(cursor),
    };
    let view = |search: &str| PeopleView {
        value: ValueKey {
            axis: PROYECTO,
            id: Uuid::from_u128(0x11),
        },
        adding: false,
        search: search.into(),
    };
    let ids = |paging: &HoldersPaging| -> Vec<u128> {
        paging.rows().iter().map(|row| row.id.as_u128()).collect()
    };
    let mut paging = HoldersPaging::new(view(""), page(&[1, 2], 5, Some(2)));
    assert_eq!((paging.total(), paging.has_more()), (5, true));
    assert_eq!(paging.ask(), Some(cursor(2)));
    assert!(paging.loading());
    assert_eq!(paging.ask(), None, "one at a time");
    // It fails: the rows stay, and the same page is asked again.
    paging.answered(&cursor(2), Some(&view("")), Err("Sin red.".into()));
    assert_eq!(paging.failed(), Some("Sin red."));
    assert_eq!(ids(&paging), [1, 2]);
    assert_eq!(paging.ask(), Some(cursor(2)));
    // A row already shown is not repeated; the total is the latest.
    paging.answered(&cursor(2), Some(&view("")), Ok(page(&[2, 3], 6, Some(3))));
    assert_eq!((ids(&paging), paging.total()), (vec![1, 2, 3], 6));
    assert_eq!(paging.failed(), None);
    // An answer nobody waits for, or for another search or a closed
    // dialog, changes nothing.
    paging.answered(&cursor(2), Some(&view("")), Ok(page(&[9], 9, None)));
    assert_eq!(ids(&paging), [1, 2, 3]);
    for now in [Some(view("ana")), None] {
        assert_eq!(paging.ask(), Some(cursor(3)));
        paging.answered(&cursor(3), now.as_ref(), Ok(page(&[4], 6, None)));
        assert_eq!(ids(&paging), [1, 2, 3]);
        assert!(!paging.loading());
    }
    // The last page ends the list, whatever the total says.
    paging.ask();
    paging.answered(&cursor(3), Some(&view("")), Ok(page(&[4], 6, None)));
    assert_eq!((ids(&paging), paging.has_more()), (vec![1, 2, 3, 4], false));
    assert_eq!(paging.ask(), None);
}

// ---------------------------------------------------------------------------
// The profiles
// ---------------------------------------------------------------------------

fn named(axis: AxisKey, n: u128, name: &str) -> NamedValue {
    NamedValue {
        key: ValueKey {
            axis,
            id: Uuid::from_u128(n),
        },
        name: name.into(),
    }
}

fn person_axes(assigned: bool) -> Vec<PersonAxis> {
    let system = |key: AxisKey, current: Option<&str>| PersonAxis {
        key,
        name: key.system_name().unwrap().into(),
        visibility: Visibility::Everyone,
        current: current.map(|name| named(key, 1, name)),
        archived: false,
        options: Vec::new(),
    };
    let own = |n: u128, name: &str, visibility, archived: bool| {
        let key = AxisKey::Custom(Uuid::from_u128(n));
        let has = named(key, n + 1, &format!("{name} actual"));
        // What they have is offered like any other, unless it is archived.
        let mut options = vec![named(key, n + 2, &format!("{name} otro"))];
        if !archived {
            options.insert(0, has.clone());
        }
        PersonAxis {
            key,
            name: name.into(),
            visibility,
            current: assigned.then_some(has),
            archived: assigned && archived,
            options,
        }
    };
    vec![
        system(AxisKey::Area, Some("Depósito")),
        system(AxisKey::Position, Some("Jefa de depósito")),
        system(AxisKey::Location, None),
        own(0x100, "Convenio", Visibility::Everyone, false),
        own(0x200, "Proyecto", Visibility::SelfAndAdmins, true),
        own(0x300, "Centro de costos", Visibility::AdminsOnly, false),
    ]
}

fn card(
    axes: Vec<PersonAxis>,
    editing: bool,
    setup: impl FnOnce(SegmentsUi) + Send + Sync + 'static,
) -> String {
    render(move || {
        let ui = SegmentsUi::new();
        setup(ui);
        view! {
            <SegmentsCard
                person=Uuid::from_u128(0x77)
                first_name="Lucía"
                axes
                editing=Signal::stored(editing)
                on_edit=Callback::new(|_| ())
                on_saved=Callback::new(|_| ())
                ui
            />
        }
    })
}

#[test]
fn the_console_profile_shows_every_axis() {
    let html = card(person_axes(true), false, |_| {});
    in_order(
        &html,
        &[
            ">Segmentación</h3>",
            r#"aria-label="Editar segmentación""#,
            ">Área</dt>",
            ">Depósito<",
            ">Puesto</dt>",
            ">Jefa de depósito<",
            ">Sede</dt>",
            ">Sin sede<",
            "Son de sistema: cambian con los datos de su legajo.",
            ">Convenio</dt>",
            "Convenio actual",
            "Visible para todos",
            ">Proyecto</dt>",
            "Proyecto actual",
            ">Archivado<",
            "La propia persona y administradores",
            ">Centro de costos</dt>",
            "Solo administradores",
        ],
    );
    assert!(!html.contains("<select"), "{html}");
    // Nothing assigned: said, never blank.
    let html = card(person_axes(false), false, |_| {});
    assert_eq!(html.matches("Sin asignar").count(), 3, "{html}");
    // No axis of the company's own: where to create one, nothing to edit.
    let system = person_axes(false)[..3].to_vec();
    let html = card(system, true, |_| {});
    assert!(html.contains("No hay otras segmentaciones para asignar."));
    assert!(html.contains(r#"href="/admin/segmentacion""#), "{html}");
    assert!(!html.contains("Editar segmentación"), "{html}");
    assert!(!html.contains("<form"), "{html}");
}

#[test]
fn the_console_profile_edits_one_select_per_own_axis() {
    let html = card(person_axes(true), true, |_| {});
    let form = &html[html.find("<form").expect("the form")..];
    assert_eq!(form.matches("<select").count(), 3, "{form}");
    in_order(
        form,
        &[
            ">Convenio",
            ">Sin asignar</option>",
            ">Convenio actual</option>",
            ">Convenio otro</option>",
            "Visible para todos",
            ">Proyecto",
            // The archived one they have can stay, marked.
            ">Proyecto actual (archivado)</option>",
            ">Proyecto otro</option>",
            ">Centro de costos",
            ">Cancelar<",
            ">Guardar cambios<",
        ],
    );
    let current = NamedValue::clone(person_axes(true)[4].current.as_ref().unwrap());
    let option = open_tags(form, &format!(r#"value="{}""#, current.key.id))[0];
    assert!(option.contains(" selected"), "{form}");
    // The button that opened it is gone (the form has its name).
    let named = open_tags(&html, r#"aria-label="Editar segmentación""#);
    assert_eq!(named.len(), 1, "{html}");
    assert!(named[0].starts_with("<form"), "{html}");
    // A refusal is on its own axis.
    let html = card(person_axes(true), true, |ui| {
        ui.errors
            .set(vec![(person_axes(true)[4].key, VALUE_ARCHIVED.into())]);
    });
    assert_eq!(html.matches(r#"aria-invalid="true""#).count(), 1, "{html}");
    let at = html.find(VALUE_ARCHIVED).expect("the refusal");
    assert!(html.find(">Proyecto").unwrap() < at, "{html}");
    assert!(at < html.find(">Centro de costos").unwrap(), "{html}");
}

#[test]
fn the_public_card_marks_what_not_everybody_sees() {
    let segment = |n: u128, axis: &str, visibility, value: &str| {
        let key = AxisKey::Custom(Uuid::from_u128(n));
        PersonSegment {
            axis: axis.into(),
            visibility,
            value: ValueKey {
                axis: key,
                id: Uuid::from_u128(n + 1),
            },
            value_name: value.into(),
            archived: false,
        }
    };
    let all = vec![
        segment(1, "Convenio", Visibility::Everyone, "Comercio"),
        segment(3, "Proyecto", Visibility::SelfAndAdmins, "Stock"),
        segment(5, "Centro de costos", Visibility::AdminsOnly, "Logística"),
    ];
    let card = |segments: Vec<PersonSegment>, own: bool| {
        render(move || view! { <PublicSegments segments own first_name="Lucía"/> })
    };
    let html = card(all.clone(), false);
    in_order(
        &html,
        &[
            ">Segmentación</h2>",
            ">Convenio</dt>",
            "Comercio",
            ">Proyecto</dt>",
            "Stock",
            "Lo ven Lucía y los administradores",
            ">Centro de costos</dt>",
            "Logística",
            "Lo ven solo los administradores",
        ],
    );
    assert_eq!(open_tags(&html, r#"data-icon="lock""#).len(), 2, "{html}");
    let html = card(all[..2].to_vec(), true);
    assert!(html.contains("Solo lo ven vos y los administradores"));
    // Nothing to show: no card at all.
    assert!(!card(Vec::new(), false).contains("Segmentación"));
}

/// Whoever enters the console holds the permission today (Administrador
/// holds them all), so no request reaches this state.
#[tokio::test]
async fn without_the_permission_the_page_is_only_its_refusal() {
    use crate::permissions::{roles::DENIED, Held, Permission};
    // Listing the routes starts the executor the page's resources need, as
    // the server does.
    leptos_axum::generate_route_list(crate::app::App);
    let html = Owner::new().with(|| {
        provide_context(RequestUrl::new(&format!(
            "{PAGE_HREF}?ver=area.{}",
            Uuid::from_u128(1)
        )));
        provide_context(Held::of(
            Permission::all().filter(|p| *p != Permission::Segmentation),
        ));
        view! { <Router><SegmentationPage/></Router> }.to_html()
    });
    assert_eq!(nesting_violations(&html), Vec::<String>::new(), "{html}");
    in_order(&html, &[">Segmentación</h1>", r#"role="alert""#, DENIED]);
    for absent in ["<button", "<a ", "<h2", "aria-modal", SUBTITLE, COUNTING] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
}

#[test]
fn somebody_who_changed_meanwhile_is_asked_again() {
    use super::people_dialog::{asked_again, Confirm, Head};
    let head = Head {
        axis_name: "Proyecto".into(),
        value: proyecto().values[0].clone(),
    };
    let person = |current: Option<NamedValue>| Candidate {
        id: Uuid::from_u128(0x77),
        first_name: "Nicolás".into(),
        last_name: "Paz".into(),
        email: "nicolas@nexo.dev".into(),
        current,
    };
    // With another value now: the S4 notice, with that one.
    let now = person(Some(named(PROYECTO, 0x12, "Inventario anual")));
    assert_eq!(
        asked_again(head.clone(), now.clone()),
        Ok(Confirm::Move {
            head: head.clone(),
            person: now,
            from: "Inventario anual".into(),
            again: true,
        })
    );
    // With none: there is nothing to ask.
    assert_eq!(
        asked_again(head, person(None)),
        Err(
            "Nicolás Paz ya no tiene otro valor de Proyecto: agregalo de nuevo desde la búsqueda."
                .to_owned()
        )
    );
}

#[test]
fn the_page_says_who_is_counted() {
    assert_eq!(
        COUNTING,
        "El número de cada valor cuenta a todas las personas que lo tienen, también a las \
         desactivadas. Una publicación les llega solo a las activas."
    );
}
