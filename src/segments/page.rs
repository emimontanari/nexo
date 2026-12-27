//! `/admin/segmentacion` (T4 of `odd/tasks/segmentacion.md`, issue #101;
//! S1, S7 and S8), after `design/segmentacion/01-segmentacion.html` and
//! built with [`crate::ui`]: a card per axis (Área, Puesto and Sede, only
//! read and managed in Ajustes, then the company's own) with its values and
//! how many people have each, the dashed "Nueva segmentación", and the
//! dialogs that create, edit, archive and delete. The people of a value are
//! [`super::people_dialog`], over the page while the URL opens them.
//!
//! The page owns what a refetch must not rebuild ([`PageUi`]: the open
//! dialog and its answer, the cards shown whole, the message), and every
//! resource, created before the first transition: one created after it gets
//! another id in the browser than on the server (defect 7 of L16 in
//! `odd/tasks/personas.md`). For the same reason every control has an id of
//! its own, never a generated one. The grid is rebuilt from each answer and
//! writes nothing when it mounts.

use std::future::Future;

use leptos::prelude::*;
use leptos_router::hooks::use_query_map;

use super::people_dialog::{
    focus_first, focus_if_lost, follow_search, PeopleAnswers, PeopleDialog, PeopleView,
};
use super::{
    archive_value, axis_in_use_text, create_axis, create_value, delete_axis, delete_value,
    is_in_use, is_name_taken, list_axes, rename_value, update_axis, value_candidates,
    value_in_use_text, value_people, Axis, AxisKey, AxisValue, Candidates, ValueKey, ValueUse,
    Visibility,
};
use crate::attendance::clock::refusal_text;
use crate::permissions::roles::DENIED;
use crate::permissions::{held, Permission};
use crate::settings::catalog::{normalize, Kind, MAX_NAME_CHARS};
use crate::settings::catalog_page::list_href;
use crate::ui::{
    Button, ButtonSize, ButtonType, ButtonVariant, Dialog, DialogFooter, Icon, IconButton,
    IconName, KebabMenu, MenuItem, PageActions, PageHeader, SelectField, SelectOption, Skeleton,
    SkeletonKind, StatusPill, StatusTone, TextField,
};

/// The page.
pub const PAGE_HREF: &str = crate::shell::nav::ADMIN_SEGMENTATION_ROUTE;
/// Its subtitle.
pub const SUBTITLE: &str = "Agrupá a las personas para elegir a quién le llega cada publicación.";
/// Whom the number of a value counts ([`AxisValue::people_total`]).
pub const COUNTING: &str = "El número de cada valor cuenta a todas las personas que lo tienen, \
    también a las desactivadas. Una publicación les llega solo a las activas.";

/// The values a card shows before "Ver N más".
const FIRST_VALUES: usize = 6;
const FORM_ID: &str = "seg-form";
/// The dashed card that creates an axis.
const NEW_AXIS_ID: &str = "seg-nueva";
/// A refusal over the page or a card.
const ALERT: &str = "rounded-control bg-danger-subtle px-4 py-3 text-sm text-danger-fg";

/// The dialog somebody opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    NewAxis,
    EditAxis(Axis),
    NewValue { axis: AxisKey, axis_name: String },
    EditValue { axis_name: String, value: AxisValue },
    DeleteValue { axis_name: String, value: AxisValue },
    DeleteAxis(Axis),
}

impl Ask {
    /// Whether it asks for a name (the others ask whether to delete).
    fn is_form(&self) -> bool {
        !matches!(self, Ask::DeleteValue { .. } | Ask::DeleteAxis(_))
    }

    /// Whether it also asks who sees the axis.
    fn has_visibility(&self) -> bool {
        matches!(self, Ask::NewAxis | Ask::EditAxis(_))
    }

    /// The title of the form.
    fn title(&self) -> String {
        match self {
            Ask::NewAxis => "Nueva segmentación".to_owned(),
            Ask::EditAxis(_) => "Editar segmentación".to_owned(),
            Ask::NewValue { axis_name, .. } => format!("Nuevo valor de {axis_name}"),
            Ask::EditValue { axis_name, .. } => format!("Editar valor de {axis_name}"),
            Ask::DeleteValue { .. } | Ask::DeleteAxis(_) => String::new(),
        }
    }

    /// The controls, by id, for the focus once its change is made and the
    /// cards are rebuilt: the one that opened it, or else one of its card.
    fn back(&self) -> Vec<String> {
        match self {
            Ask::NewAxis | Ask::DeleteAxis(_) => vec![NEW_AXIS_ID.to_owned()],
            Ask::EditAxis(axis) => vec![format!("{}-trigger", menu_id(axis.key))],
            Ask::NewValue { axis, .. } => vec![add_id(*axis)],
            Ask::EditValue { value, .. } => vec![edit_id(value.key), add_id(value.key.axis)],
            Ask::DeleteValue { value, .. } => vec![delete_id(value.key), add_id(value.key.axis)],
        }
    }

    /// Who will see a renamed value.
    fn renamed_for(&self) -> Option<String> {
        let Ask::EditValue { value, .. } = self else {
            return None;
        };
        Some(match (value.people_total, value.posts) {
            (0, 0) => return None,
            (0, _) => "Las publicaciones que lo usan pasan a mostrarlo con el nombre nuevo.".into(),
            (1, 0) => "La persona que lo tiene pasa a verlo con el nombre nuevo.".into(),
            (n, 0) => format!("Las {n} personas que lo tienen pasan a verlo con el nombre nuevo."),
            (1, _) => "La persona que lo tiene y las publicaciones que lo usan pasan a verlo con \
                       el nombre nuevo."
                .into(),
            (n, _) => format!(
                "Las {n} personas y las publicaciones que lo usan pasan a verlo con el nombre nuevo."
            ),
        })
    }
}

/// What the page remembers while it is on screen, above the grid a refetch
/// rebuilds.
#[derive(Clone, Copy)]
pub struct PageUi {
    /// The open dialog.
    pub ask: RwSignal<Option<Ask>>,
    /// The name typed in it.
    pub name: RwSignal<String>,
    /// The visibility chosen in it (a [`Visibility::slug`]).
    pub visibility: RwSignal<String>,
    /// A change is on its way: one at a time.
    pub busy: RwSignal<bool>,
    /// The dialog that sent the change on its way (`None`: the page itself,
    /// «Desarchivar»): only that one waits for the answer.
    sender: RwSignal<Option<Ask>>,
    /// Why the last change the open dialog sent did not go through.
    pub failed: RwSignal<Option<String>>,
    /// Why a change with no dialog to say it did not go through: one the
    /// page sent, or one whose dialog was closed meanwhile.
    pub alert: RwSignal<Option<String>>,
    /// The name the last change sent: a taken one is said under the field
    /// while it is the one typed.
    sent: RwSignal<String>,
    /// Bumped after a change: everything is read again.
    pub refresh: RwSignal<u64>,
    /// The axes whose card shows every value.
    pub expanded: RwSignal<Vec<AxisKey>>,
    /// What the last change did.
    pub notice: RwSignal<Option<String>>,
    /// Where the focus goes if the grid the last change rebuilds takes away
    /// the control that had it: the first of these ids on screen.
    pub back: RwSignal<Vec<String>>,
}

impl PageUi {
    pub fn new() -> Self {
        Self {
            ask: RwSignal::new(None),
            name: RwSignal::new(String::new()),
            visibility: RwSignal::new(Visibility::Everyone.slug().to_owned()),
            busy: RwSignal::new(false),
            sender: RwSignal::new(None),
            failed: RwSignal::new(None),
            alert: RwSignal::new(None),
            sent: RwSignal::new(String::new()),
            refresh: RwSignal::new(0),
            expanded: RwSignal::new(Vec::new()),
            notice: RwSignal::new(None),
            back: RwSignal::new(Vec::new()),
        }
    }

    /// Opens `ask` with what it edits as stored, or blank.
    pub fn open(self, ask: Ask) {
        let (name, visibility) = match &ask {
            Ask::EditAxis(axis) => (axis.name.clone(), axis.visibility),
            Ask::EditValue { value, .. } => (value.name.clone(), Visibility::Everyone),
            _ => (String::new(), Visibility::Everyone),
        };
        self.name.set(name);
        self.visibility.set(visibility.slug().to_owned());
        self.failed.set(None);
        self.alert.set(None);
        self.notice.set(None);
        self.ask.set(Some(ask));
    }

    /// Whether the change on its way is the one the open dialog sent.
    fn sending(self) -> bool {
        self.busy.get() && self.sender.with(Option::is_some)
    }

    /// Closes the dialog, unless it waits for its answer.
    pub(super) fn close(self) {
        if !untrack(|| self.sending()) {
            self.failed.set(None);
            self.ask.set(None);
        }
    }

    /// Whether to send a change: nothing on its way; the previous refusal
    /// and message go.
    pub fn begin(self) -> bool {
        if self.busy.get_untracked() {
            return false;
        }
        self.busy.set(true);
        self.sender.set(self.ask.get_untracked());
        self.failed.set(None);
        self.alert.set(None);
        self.notice.set(None);
        self.sent.set(self.name.get_untracked());
        true
    }

    /// The server's `answer`: done, the dialog that sent the change closes,
    /// everything is read again and the message says it; refused, it stays
    /// open and says why. A change the page sent touches no dialog, and the
    /// page says why.
    pub fn answered(self, answer: Result<String, ServerFnError>) {
        self.busy.set(false);
        let sender = self.sender.get_untracked();
        self.sender.set(None);
        match answer {
            Ok(done) => {
                if let Some(sender) = sender {
                    self.ask.set(None);
                    self.back.set(sender.back());
                }
                self.refresh.update(|n| *n += 1);
                self.notice.set(Some(done));
            }
            Err(err) => {
                let says = if sender.is_some() {
                    self.failed
                } else {
                    self.alert
                };
                says.set(Some(refusal_text(&err)));
            }
        }
    }

    /// Sends `change`, unless one is on its way.
    fn run(self, change: impl Future<Output = Result<String, ServerFnError>> + 'static) {
        if !self.begin() {
            return;
        }
        leptos::task::spawn_local(async move {
            let answer = change.await;
            // The page may be gone when the answer arrives.
            if !self.busy.is_disposed() {
                self.answered(answer);
            }
        });
    }

    /// The refusal of the name typed, if it is the one found taken.
    fn name_error(self) -> Option<String> {
        let same = |a: &str, b: &str| normalize(a).to_lowercase() == normalize(b).to_lowercase();
        self.failed.get().filter(|message| {
            is_name_taken(message)
                && self
                    .name
                    .with(|typed| self.sent.with(|sent| same(typed, sent)))
        })
    }
}

impl Default for PageUi {
    fn default() -> Self {
        Self::new()
    }
}

/// Does what `ask` asks, with the `name` and the `visibility` of its form
/// (a deletion reads neither), and answers what it did.
pub async fn send(
    ask: &Ask,
    name: String,
    visibility: Visibility,
) -> Result<String, ServerFnError> {
    Ok(match ask {
        Ask::NewAxis => {
            let axis = create_axis(name, visibility).await?;
            format!("Creaste la segmentación {}.", axis.name)
        }
        Ask::EditAxis(axis) => {
            let axis = update_axis(axis.key, name, visibility).await?;
            format!("Guardaste la segmentación {}.", axis.name)
        }
        Ask::NewValue { axis, axis_name } => {
            let value = create_value(*axis, name).await?;
            format!("Agregaste el valor {} a {axis_name}.", value.name)
        }
        Ask::EditValue { value, .. } => {
            let value = rename_value(value.key, name).await?;
            format!("Guardaste el valor {}.", value.name)
        }
        Ask::DeleteValue { value, .. } => {
            delete_value(value.key).await?;
            format!("Eliminaste el valor {}.", value.name)
        }
        Ask::DeleteAxis(axis) => {
            delete_axis(axis.key).await?;
            format!("Eliminaste la segmentación {}.", axis.name)
        }
    })
}

/// Archives `value` (S8) or offers it again, and answers what it did.
pub async fn archive(value: &AxisValue, archived: bool) -> Result<String, ServerFnError> {
    let value = archive_value(value.key, archived).await?;
    let done = if archived {
        "Archivaste"
    } else {
        "Desarchivaste"
    };
    Ok(format!("{done} el valor {}.", value.name))
}

// ---------------------------------------------------------------------------
// The page
// ---------------------------------------------------------------------------

/// The page: the title, who is counted, the cards and what the URL and the
/// dialogs open over them; without the permission, its refusal.
#[component]
pub fn SegmentationPage() -> impl IntoView {
    let allowed = held().has(Permission::Segmentation);
    let query = use_query_map();
    let view = Memo::new(move |_| query.with(PeopleView::from_params));
    let value = Memo::new(move |_| view.with(|view| view.as_ref().map(|view| view.value)));
    let ui = PageUi::new();
    let search = RwSignal::new(view.with_untracked(|view| {
        view.as_ref()
            .map(|view| view.search.clone())
            .unwrap_or_default()
    }));
    follow_search(view, search);
    // Who may not manage the segmentation is not asked about it.
    let axes = Resource::new(
        move || ui.refresh.get(),
        move |_| async move {
            if allowed {
                list_axes().await
            } else {
                Err(ServerFnError::new(DENIED))
            }
        },
    );
    // The people the dialog lists, and the ones it finds to add: created
    // here, not in the dialog (see the module).
    let asked = move |adding: bool| {
        let view = view.get().filter(|view| allowed && view.adding == adding);
        (view, ui.refresh.get())
    };
    let people = Resource::new(
        move || asked(false),
        |(view, _)| async move {
            let view = view?;
            let answer = value_people(view.value, view.search.clone(), None).await;
            Some((view, answer))
        },
    );
    let candidates = Resource::new(
        move || asked(true),
        |(view, _)| async move {
            let view = view?;
            let answer = if view.search.trim().is_empty() {
                Ok(Candidates::default())
            } else {
                value_candidates(view.value, view.search.clone()).await
            };
            Some((view, answer))
        },
    );
    // Closed, the focus goes back to the count that opened it (found by its
    // id: the grid may have been read again meanwhile) and its message goes.
    Effect::new(move |before: Option<Option<ValueKey>>| {
        let now = value.get();
        if let Some(before) = before.filter(|before| *before != now) {
            ui.notice.set(None);
            if let (Some(was), None) = (before, now) {
                focus_first(vec![count_id(was)]);
            }
        }
        now
    });
    if !allowed {
        return view! {
            <div data-segmentacion="pagina">
                <PageHeader title="Segmentación"/>
                <p role="alert" class=ALERT>{DENIED}</p>
            </div>
        }
        .into_any();
    }
    // While the people dialog is open, it says the message itself.
    let notice = Signal::derive(move || ui.notice.get().filter(|_| value.with(Option::is_none)));
    let answers = PeopleAnswers {
        axes,
        people,
        candidates,
    };
    view! {
        <div data-segmentacion="pagina" class="pb-6">
            <PageHeader title="Segmentación" subtitle=SUBTITLE>
                <PageActions slot>
                    <Button icon=IconName::CirclePlus on:click=move |_| ui.open(Ask::NewAxis)>
                        "Nueva segmentación"
                    </Button>
                </PageActions>
            </PageHeader>
            <NoticeRegion notice class="mb-4"/>
            <PageAlert ui/>
            <p class="mb-4 text-sm text-ink-muted">{COUNTING}</p>
            <Transition fallback=|| view! { <Skeleton kind=SkeletonKind::Card class="h-80"/> }>
                {move || Suspend::new(async move {
                    match axes.await {
                        Ok(axes) => view! { <Grid axes ui/> }.into_any(),
                        Err(err) => view! {
                            <p role="alert" class=ALERT>{refusal_text(&err)}</p>
                        }
                        .into_any(),
                    }
                })}
            </Transition>
        </div>
        <AxisDialogs ui/>
        {move || value.get().map(|value| view! { <PeopleDialog value view search answers ui/> })}
    }
    .into_any()
}

/// What the last change did, in the flow of the page (never over it). The
/// region is there from the start: one added with its message is not
/// announced.
#[component]
pub(super) fn NoticeRegion(
    #[prop(into)] notice: Signal<Option<String>>,
    /// The margins of the message.
    class: &'static str,
) -> impl IntoView {
    view! {
        <div role="status" aria-live="polite" data-segmentacion="aviso">
            {move || notice.get().map(|text| view! {
                <p class=format!("flex items-start gap-2 rounded-control bg-success-subtle px-4 py-3 text-sm font-medium text-success-fg {class}")>
                    <Icon name=IconName::CircleCheck size=16 class="mt-0.5 shrink-0"/>
                    <span class="min-w-0 [overflow-wrap:anywhere]">{text}</span>
                </p>
            })}
        </div>
    }
}

/// [`PageUi::alert`].
#[component]
pub(super) fn PageAlert(ui: PageUi) -> impl IntoView {
    move || {
        ui.alert
            .get()
            .map(|message| view! { <p role="alert" class=format!("{ALERT} mb-4")>{message}</p> })
    }
}

/// The id of the count of `value` in its card (what opens its people).
fn count_id(value: ValueKey) -> String {
    format!("seg-{}", value.slug())
}

/// The ids of what is done with `value`.
fn edit_id(value: ValueKey) -> String {
    format!("{}-editar", count_id(value))
}

fn delete_id(value: ValueKey) -> String {
    format!("{}-eliminar", count_id(value))
}

/// The id of the title of the card of `axis`, and of what is done with it.
fn axis_id(axis: AxisKey) -> String {
    format!("seg-eje-{}", axis.slug())
}

fn menu_id(axis: AxisKey) -> String {
    format!("{}-acciones", axis_id(axis))
}

fn add_id(axis: AxisKey) -> String {
    format!("{}-agregar", axis_id(axis))
}

/// "Ver las 6 personas", "Ver a la persona".
fn see_people(count: u64) -> String {
    if count == 1 {
        "Ver a la persona".to_owned()
    } else {
        format!("Ver las {count} personas")
    }
}

/// ", 2 desactivadas", when some of the people who have `value` are.
pub(super) fn deactivated(value: &AxisValue) -> String {
    match value.people_total.saturating_sub(value.people_active) {
        0 => String::new(),
        1 => ", 1 desactivada".to_owned(),
        n => format!(", {n} desactivadas"),
    }
}

/// The cards of every axis and the dashed one that creates another.
#[component]
pub fn Grid(axes: Vec<Axis>, ui: PageUi) -> impl IntoView {
    // In the browser, when a change rebuilds the cards.
    Effect::new(move |_| {
        let back = ui.back.try_update_untracked(std::mem::take);
        focus_if_lost(back.unwrap_or_default());
    });
    let first = axes.iter().all(|axis| axis.system);
    let cards = axes
        .into_iter()
        .map(|axis| view! { <AxisCard axis ui/> })
        .collect_view();
    view! {
        <div class="grid gap-4 md:grid-cols-2 xl:grid-cols-3">
            {cards}
            <button
                type="button"
                id=NEW_AXIS_ID
                class="flex min-h-48 w-full flex-col items-center justify-center gap-2 rounded-card border-2 border-dashed border-line-strong p-5 font-semibold text-brand-700 transition-colors hover:border-brand-600 hover:bg-brand-50 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600"
                on:click=move |_| ui.open(Ask::NewAxis)
            >
                <Icon name=IconName::Plus size=24/>
                <span>"Nueva segmentación"</span>
                {first.then(|| view! {
                    <small class="max-w-60 text-sm font-normal text-ink-muted">
                        "Sumá las que use tu organización: Turno, Convenio, Proyecto…"
                    </small>
                })}
            </button>
        </div>
    }
}

/// Where the values of an axis of the system are managed.
fn managed_in(axis: AxisKey) -> Option<(Kind, &'static str)> {
    match axis {
        AxisKey::Area => Some((Kind::Area, "Administrar en Ajustes › Áreas")),
        AxisKey::Position => Some((Kind::Position, "Administrar en Ajustes › Puestos")),
        AxisKey::Location => Some((Kind::Location, "Administrar en Ajustes › Sedes")),
        AxisKey::Custom(_) => None,
    }
}

/// One axis: its name, who sees it, its values and what can be done.
#[component]
fn AxisCard(axis: Axis, ui: PageUi) -> impl IntoView {
    let key = axis.key;
    let title_id = axis_id(key);
    let name = axis.name.clone();
    let corner = if axis.system {
        view! { <StatusPill tone=StatusTone::Neutral>"De sistema"</StatusPill> }.into_any()
    } else {
        let axis = axis.clone();
        view! {
            <KebabMenu
                items=vec![
                    MenuItem::new("editar", "Editar").with_icon(IconName::SquarePen),
                    MenuItem::new("eliminar", "Eliminar").with_icon(IconName::Trash).danger(),
                ]
                on_select=move |action: String| match action.as_str() {
                    "editar" => ui.open(Ask::EditAxis(axis.clone())),
                    "eliminar" => ui.open(Ask::DeleteAxis(axis.clone())),
                    _ => {}
                }
                label=format!("Acciones de {name}")
                id=menu_id(key)
            />
        }
        .into_any()
    };
    let foot = match managed_in(key) {
        Some((kind, label)) => view! {
            <Button variant=ButtonVariant::Outline href=list_href(kind) class="w-full">{label}</Button>
        }
        .into_any(),
        None => {
            let axis_name = name.clone();
            view! {
                <Button
                    icon=IconName::CirclePlus
                    class="w-full"
                    attr:id=add_id(key)
                    attr:aria-label=format!("Agregar valor a {name}")
                    on:click=move |_| ui.open(Ask::NewValue { axis: key, axis_name: axis_name.clone() })
                >
                    "Agregar valor"
                </Button>
            }
            .into_any()
        }
    };
    view! {
        <section
            aria-labelledby=title_id.clone()
            class="flex min-w-0 flex-col gap-4 rounded-card border border-line bg-surface p-5 shadow-card"
        >
            <div class="flex items-start gap-2">
                <div class="min-w-0 flex-1">
                    <h2 id=title_id.clone() class="text-lg font-bold text-ink [overflow-wrap:anywhere]">{axis.name}</h2>
                    <p class="text-sm text-ink-muted">{format!("Visibilidad: {}", axis.visibility.label())}</p>
                </div>
                {corner}
            </div>
            <AxisValues axis=key axis_name=name values=axis.values list_id=format!("{title_id}-valores") ui/>
            {foot}
        </section>
    }
}

/// The values of an axis: the first ones and "Ver N más", or all of them.
#[component]
fn AxisValues(
    axis: AxisKey,
    axis_name: String,
    values: Vec<AxisValue>,
    list_id: String,
    ui: PageUi,
) -> impl IntoView {
    if values.is_empty() {
        return view! {
            <p class="flex flex-1 items-center justify-center rounded-control bg-surface-muted p-4 text-center text-sm text-ink-muted">
                "Todavía no tiene valores. Sin valores no aparece al elegir la audiencia."
            </p>
        }
        .into_any();
    }
    let rest = values.len().saturating_sub(FIRST_VALUES);
    let whole = Memo::new(move |_| ui.expanded.with(|expanded| expanded.contains(&axis)));
    let list = move || {
        let shown = if whole.get() {
            usize::MAX
        } else {
            FIRST_VALUES
        };
        values
            .iter()
            .take(shown)
            .map(|value| view! { <ValueLine value=value.clone() axis_name=axis_name.clone() ui/> })
            .collect_view()
    };
    let toggle = move |_| {
        ui.expanded.update(|expanded| {
            if expanded.contains(&axis) {
                expanded.retain(|other| *other != axis);
            } else {
                expanded.push(axis);
            }
        });
    };
    let controls = list_id.clone();
    let more = (rest > 0).then(|| {
        view! {
            <button
                type="button"
                aria-expanded=move || if whole.get() { "true" } else { "false" }
                aria-controls=controls
                class="inline-flex h-8 items-center gap-1.5 self-start rounded-control px-3 text-sm font-semibold text-brand-600 transition-colors hover:bg-brand-50 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600"
                on:click=toggle
            >
                {move || if whole.get() { "Ver menos".to_owned() } else { format!("Ver {rest} más") }}
                {move || {
                    let name = if whole.get() { IconName::ChevronUp } else { IconName::ChevronDown };
                    view! { <Icon name=name size=16 class="shrink-0"/> }
                }}
            </button>
        }
    });
    view! {
        <div class="flex flex-1 flex-col gap-2">
            <ul id=list_id class="flex flex-col gap-2">{list}</ul>
            {more}
        </div>
    }
    .into_any()
}

/// One value: its name, how many people have it (what opens them) and, of
/// the company's own, what can be done with it.
#[component]
fn ValueLine(value: AxisValue, axis_name: String, ui: PageUi) -> impl IntoView {
    let key = value.key;
    let own = matches!(key.axis, AxisKey::Custom(_));
    let name = value.name.clone();
    let count = value.people_total;
    let people = if count > 0 || own {
        let label = match count {
            0 => format!("Agregar personas a {name}"),
            count => format!("{} de {name}{}", see_people(count), deactivated(&value)),
        };
        view! {
            <a
                id=count_id(value.key)
                href=PeopleView::list(value.key).href()
                aria-label=label
                class="inline-flex h-8 min-w-8 shrink-0 items-center justify-center gap-1.5 rounded-pill px-2 text-sm font-semibold tabular-nums text-brand-700 transition-colors hover:bg-surface focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600"
            >
                {count}
                <Icon name=IconName::Users size=16/>
            </a>
        }
        .into_any()
    } else {
        view! {
            <span class="inline-flex h-8 min-w-8 shrink-0 items-center justify-center gap-1.5 px-2 text-sm font-semibold tabular-nums text-ink-muted">
                {count}
                <Icon name=IconName::Users size=16/>
                <span class="sr-only">" personas"</span>
            </span>
        }
        .into_any()
    };
    let archived = value.archived;
    let actions = own.then(|| {
        let restore = archived.then(|| {
            let value = value.clone();
            view! {
                <IconButton
                    icon=IconName::RotateCcw
                    label=format!("Desarchivar {name}")
                    variant=ButtonVariant::Text
                    size=ButtonSize::Sm
                    disabled=ui.busy
                    on:click=move |_| {
                        let value = value.clone();
                        ui.run(async move { archive(&value, false).await });
                    }
                />
            }
        });
        let edit = Ask::EditValue {
            axis_name: axis_name.clone(),
            value: value.clone(),
        };
        let remove = Ask::DeleteValue { axis_name, value };
        view! {
            {restore}
            <IconButton
                icon=IconName::Pencil
                label=format!("Editar {name}")
                variant=ButtonVariant::Text
                size=ButtonSize::Sm
                attr:id=edit_id(key)
                on:click=move |_| ui.open(edit.clone())
            />
            <IconButton
                icon=IconName::Trash
                label=format!("Eliminar {name}")
                variant=ButtonVariant::Text
                size=ButtonSize::Sm
                attr:id=delete_id(key)
                on:click=move |_| ui.open(remove.clone())
            />
        }
    });
    view! {
        <li class="flex min-h-11 items-center gap-0.5 rounded-card border border-line bg-surface-muted py-1 pr-1.5 pl-4">
            <span class="flex min-w-0 flex-1 flex-wrap items-center gap-x-2 gap-y-0.5 text-sm font-medium text-ink">
                <span class="min-w-0 [overflow-wrap:anywhere]">{name}</span>
                {archived.then(|| view! {
                    <StatusPill tone=StatusTone::Neutral>"Archivado"</StatusPill>
                })}
            </span>
            {people}
            {actions}
        </li>
    }
}

// ---------------------------------------------------------------------------
// The dialogs
// ---------------------------------------------------------------------------

/// The dialog [`PageUi::ask`] opens: the form of a name, or whether to
/// delete.
#[component]
pub fn AxisDialogs(ui: PageUi) -> impl IntoView {
    view! {
        <FormDialog ui/>
        <DeleteDialog ui/>
    }
}

/// The name of an axis (and who sees it) or of a value.
#[component]
fn FormDialog(ui: PageUi) -> impl IntoView {
    let form = Memo::new(move |_| ui.ask.get().filter(Ask::is_form));
    let of_axis = move || form.with(|form| form.as_ref().is_some_and(Ask::has_visibility));
    let title =
        Signal::derive(move || form.with(|form| form.as_ref().map(Ask::title).unwrap_or_default()));
    let taken = Memo::new(move |_| ui.name_error());
    let blocked = Signal::derive(move || {
        let length = ui.name.with(|name| normalize(name).chars().count());
        !(1..=MAX_NAME_CHARS).contains(&length) || taken.with(Option::is_some) || ui.busy.get()
    });
    let on_submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(ask) = form.get_untracked() else {
            return;
        };
        // The select only offers the three; anything else is the narrowest.
        let visibility = Visibility::parse(&ui.visibility.get_untracked());
        let visibility = visibility.unwrap_or(Visibility::AdminsOnly);
        if !blocked.get_untracked() {
            let name = ui.name.get_untracked();
            ui.run(async move { send(&ask, name, visibility).await });
        }
    };
    let visibility = move || {
        of_axis().then(|| {
            let options = Visibility::ALL
                .into_iter()
                .map(|v| SelectOption::new(v.slug(), v.label()))
                .collect();
            let detail = move || {
                ui.visibility
                    .with(|slug| Visibility::parse(slug))
                    .map(Visibility::detail)
            };
            view! {
                <div class="flex flex-col gap-1">
                    <SelectField
                        label="Visibilidad"
                        value=ui.visibility
                        options
                        id="seg-visibilidad"
                        help="Quién ve este dato en cada perfil."
                    />
                    <p aria-live="polite" class="text-sm text-ink-muted">{detail}</p>
                </div>
            }
        })
    };
    let body = move || {
        let hint = if untrack(of_axis) {
            "Por ejemplo, Convenio"
        } else {
            ""
        };
        view! {
            <form id=FORM_ID class="flex flex-col gap-5" on:submit=on_submit>
                <div data-autofocus="" class="flex flex-col gap-1.5">
                    <TextField
                        label="Nombre"
                        value=ui.name
                        id="seg-nombre"
                        required=true
                        max_length=MAX_NAME_CHARS
                        autocomplete="off"
                        placeholder=hint
                        error=Signal::derive(move || taken.get())
                    />
                    {move || form.with(|form| form.as_ref().and_then(Ask::renamed_for)).map(|text| view! {
                        <p class="text-sm text-ink-muted">{text}</p>
                    })}
                </div>
                {visibility}
                // A taken name is only said under it, while it is the one typed.
                {move || ui.failed.get().filter(|message| !is_name_taken(message)).map(|message| view! {
                    <p role="alert" class="text-sm text-danger-fg">{message}</p>
                })}
            </form>
        }
    };
    view! {
        <Dialog
            open=Signal::derive(move || form.with(Option::is_some))
            on_close=move |()| ui.close()
            title=title
            id="seg-formulario"
            role="dialog"
        >
            {body}
            <DialogFooter slot>
                <Button variant=ButtonVariant::Text on:click=move |_| ui.close()>"Cancelar"</Button>
                <Button kind=ButtonType::Submit disabled=blocked attr:form=FORM_ID>
                    {move || if ui.sending() { "Guardando…" } else { "Guardar" }}
                </Button>
            </DialogFooter>
        </Dialog>
    }
}

/// What the delete dialog says of its axis or its value.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Deletion {
    title: String,
    text: String,
    /// It cannot go because it is in use: as the page read it, or as the
    /// server refused it. Any other failure is not this.
    refused: bool,
    /// The button that deletes.
    submit: &'static str,
    /// The people who have the value, to go and see them.
    people: Option<(PeopleView, u64)>,
    /// The value to archive instead (S8).
    archivable: Option<AxisValue>,
}

/// The delete dialog of `ask`, when it is one; `in_use` is the server's
/// refusal because something uses it by now ([`is_in_use`]).
fn deletion(ask: &Ask, in_use: Option<String>) -> Option<Deletion> {
    const GONE: &str = "Deja de aparecer en los perfiles y al elegir la audiencia, y no se puede \
        deshacer.";
    let used = |used: ValueUse| used.any().then_some(used);
    let (subject, text, why, submit, value) = match ask {
        Ask::DeleteValue { axis_name, value } => (
            format!("«{}»", value.name),
            format!(
                "Ninguna persona lo tiene y ninguna publicación lo usa. Se borra de {axis_name} \
                 y no se puede deshacer."
            ),
            used(ValueUse {
                people: value.people_total,
                posts: value.posts,
            })
            .map(|used| value_in_use_text(used, value.archived)),
            "Eliminar valor",
            Some(value),
        ),
        Ask::DeleteAxis(axis) => {
            // One value per person: nobody is counted twice.
            let people: u64 = axis.values.iter().map(|value| value.people_total).sum();
            let text = match axis.values.len() {
                0 => format!("No tiene valores. {GONE}"),
                1 => format!("Se borra con su valor, que nadie tiene. {GONE}"),
                n => format!("Se borra con sus {n} valores, que nadie tiene. {GONE}"),
            };
            (
                format!("la segmentación {}", axis.name),
                text,
                used(ValueUse {
                    people,
                    posts: axis.posts,
                })
                .map(|used| axis_in_use_text(&axis.name, used)),
                "Eliminar segmentación",
                None,
            )
        }
        _ => return None,
    };
    let why = in_use.or(why);
    let refused = why.is_some();
    Some(Deletion {
        title: if refused {
            format!("No podés eliminar {subject}")
        } else {
            format!("¿Eliminar {subject}?")
        },
        text: why.unwrap_or(text),
        refused,
        submit,
        people: value
            .filter(|value| value.people_total > 0)
            .map(|value| (PeopleView::list(value.key), value.people_total)),
        archivable: value.filter(|value| refused && !value.archived).cloned(),
    })
}

/// "¿Eliminar …?", or why it cannot go and what can be done instead.
#[component]
fn DeleteDialog(ui: PageUi) -> impl IntoView {
    let shown = Memo::new(move |_| {
        let in_use = ui.failed.get().filter(|why| is_in_use(why));
        ui.ask
            .with(|ask| ask.as_ref().and_then(|ask| deletion(ask, in_use)))
    });
    // Any other failure leaves the question, to try again.
    let failure = move || {
        ui.failed.get().filter(|why| !is_in_use(why)).map(
            |message| view! { <p role="alert" class="mt-3 text-sm text-danger-fg">{message}</p> },
        )
    };
    let title = Signal::derive(move || {
        shown.with(|shown| shown.as_ref().map(|d| d.title.clone()).unwrap_or_default())
    });
    let on_delete = move |_| {
        if let Some(ask) = ui.ask.get_untracked() {
            ui.run(async move { send(&ask, String::new(), Visibility::AdminsOnly).await });
        }
    };
    let answers = move || {
        let deletion = shown.get()?;
        if !deletion.refused {
            return Some(
                view! {
                    <Button
                        variant=ButtonVariant::Text
                        disabled=ui.busy
                        attr:data-autofocus=""
                        on:click=move |_| ui.close()
                    >
                        "Cancelar"
                    </Button>
                    <Button
                        variant=ButtonVariant::Danger
                        icon=IconName::Trash
                        disabled=ui.busy
                        on:click=on_delete
                    >
                        {deletion.submit}
                    </Button>
                }
                .into_any(),
            );
        }
        let people = deletion.people.map(|(view, count)| {
            view! {
                <Button variant=ButtonVariant::Text href=view.href() on:click=move |_| ui.close()>
                    {see_people(count)}
                </Button>
            }
        });
        let archivable = deletion.archivable.map(|value| {
            view! {
                <Button
                    variant=ButtonVariant::Outline
                    disabled=ui.busy
                    on:click=move |_| {
                        let value = value.clone();
                        ui.run(async move { archive(&value, true).await });
                    }
                >
                    "Archivar"
                </Button>
            }
        });
        Some(
            view! {
                {people}
                {archivable}
                <Button attr:data-autofocus="" on:click=move |_| ui.close()>"Entendido"</Button>
            }
            .into_any(),
        )
    };
    view! {
        <Dialog
            open=Signal::derive(move || shown.with(Option::is_some))
            on_close=move |()| ui.close()
            title=title
            id="seg-eliminar"
        >
            <p>{move || shown.with(|shown| shown.as_ref().map(|d| d.text.clone()))}</p>
            {failure}
            <DialogFooter slot>{answers}</DialogFooter>
        </Dialog>
    }
}
