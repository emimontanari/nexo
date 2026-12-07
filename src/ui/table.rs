//! Data table (F0-08, issue #25).
//!
//! - [`DataTable`]: a real `<table>` (README §2.6 "Tabla", admin.md §Shell
//!   "Tabla"): grey header row, sortable headers, rich cells, a kebab of
//!   actions per row ([`RowActions`]), an optional sticky first column with
//!   a separator, horizontal scroll and the actions column fixed at the
//!   right edge. While `loading` it shows a table
//!   [`Skeleton`]; with no rows it keeps the header and shows an
//!   [`EmptyState`] inside the table ([`TableEmpty`] replaces it).
//! - [`Column`]: header, cell renderer, optional sort key, sticky flag,
//!   alignment and width of one column.
//! - [`PersonCell`]: avatar + name + grey subtitle.
//!
//! Sorting is controlled by the caller: the table shows the `sort` state
//! (`aria-sort` on the sorted `<th>`, an arrow in its button) and pressing
//! a sortable header calls `on_sort` with the next state
//! ([`SortState::next`]); the caller sorts the rows (client or server).
//!
//! Two generic hooks let other modules extend the table without changing
//! it: [`Column::header_view`] (a custom header, e.g. a select-all
//! checkbox) and `highlighted` (marks selected rows).
//!
//! Styling only uses the design tokens in `style/tailwind.css`.

use std::sync::Arc;

use leptos::either::{Either, EitherOf3};
use leptos::prelude::*;

use super::avatar::{Avatar, AvatarSize};
use super::button::ButtonSize;
use super::feedback::{EmptyState, Skeleton, SkeletonKind};
use super::form::field_id;
use super::icon::{Icon, IconName};
use super::menu::{KebabMenu, MenuItem};

type CellFn<T> = Arc<dyn Fn(&T) -> AnyView + Send + Sync>;
type HeaderFn = Arc<dyn Fn() -> AnyView + Send + Sync>;
type ItemsFn<T> = Arc<dyn Fn(&T) -> Vec<MenuItem> + Send + Sync>;
type LabelFn<T> = Arc<dyn Fn(&T) -> String + Send + Sync>;

/// Horizontal alignment of a [`Column`] (header and cells).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    /// Left (text).
    #[default]
    Start,
    /// Centered (icons, toggles).
    Center,
    /// Right (numbers, amounts).
    End,
}

impl Align {
    const fn class(self) -> &'static str {
        match self {
            Align::Start => "text-left",
            Align::Center => "text-center",
            Align::End => "text-right",
        }
    }
}

/// Direction of a sorted column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortDirection {
    /// A → Z, oldest first, smallest first.
    Ascending,
    /// Z → A, newest first, largest first.
    Descending,
}

impl SortDirection {
    /// Value of `aria-sort`.
    pub const fn aria(self) -> &'static str {
        match self {
            SortDirection::Ascending => "ascending",
            SortDirection::Descending => "descending",
        }
    }

    /// The other direction.
    pub const fn toggled(self) -> Self {
        match self {
            SortDirection::Ascending => SortDirection::Descending,
            SortDirection::Descending => SortDirection::Ascending,
        }
    }
}

/// Which column the rows are sorted by, and how.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SortState {
    /// Sort key of the column ([`Column::sortable`]).
    pub key: String,
    /// Direction.
    pub direction: SortDirection,
}

impl SortState {
    /// Sorted by `key`, ascending.
    pub fn ascending(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            direction: SortDirection::Ascending,
        }
    }

    /// Sorted by `key`, descending.
    pub fn descending(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            direction: SortDirection::Descending,
        }
    }

    /// State after pressing the header of `key`: the sorted column flips
    /// its direction; any other column starts ascending.
    pub fn next(current: Option<&SortState>, key: &str) -> SortState {
        match current {
            Some(current) if current.key == key => SortState {
                key: key.to_owned(),
                direction: current.direction.toggled(),
            },
            _ => SortState::ascending(key),
        }
    }
}

/// One column of a [`DataTable`] over rows of type `T`.
pub struct Column<T> {
    header: String,
    header_view: Option<HeaderFn>,
    cell: CellFn<T>,
    sort_key: Option<String>,
    sticky: bool,
    align: Align,
    width_rem: Option<f32>,
}

impl<T> Clone for Column<T> {
    fn clone(&self) -> Self {
        Self {
            header: self.header.clone(),
            header_view: self.header_view.clone(),
            cell: Arc::clone(&self.cell),
            sort_key: self.sort_key.clone(),
            sticky: self.sticky,
            align: self.align,
            width_rem: self.width_rem,
        }
    }
}

impl<T: 'static> Column<T> {
    /// A column with its header text and the view of each cell.
    pub fn new<V>(header: impl Into<String>, cell: impl Fn(&T) -> V + Send + Sync + 'static) -> Self
    where
        V: IntoView + 'static,
    {
        Self {
            header: header.into(),
            header_view: None,
            cell: Arc::new(move |row| cell(row).into_any()),
            sort_key: None,
            sticky: false,
            align: Align::Start,
            width_rem: None,
        }
    }

    /// Makes the header a sort button for `key` (passed in [`SortState`]).
    pub fn sortable(mut self, key: impl Into<String>) -> Self {
        self.sort_key = Some(key.into());
        self
    }

    /// Keeps the column fixed at the left while the table scrolls
    /// horizontally. Use it on the leading column(s); the last sticky
    /// column gets the separator.
    pub fn sticky(mut self) -> Self {
        self.sticky = true;
        self
    }

    /// Alignment of the header and cells.
    pub fn align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }

    /// Fixed width in rem (also the offset of the sticky columns after it).
    pub fn width_rem(mut self, rem: f32) -> Self {
        self.width_rem = Some(rem);
        self
    }

    /// Replaces the header text with a custom view (e.g. a checkbox).
    pub fn header_view<V>(mut self, view: impl Fn() -> V + Send + Sync + 'static) -> Self
    where
        V: IntoView + 'static,
    {
        self.header_view = Some(Arc::new(move || view().into_any()));
        self
    }
}

/// Kebab of actions at the end of every row.
pub struct RowActions<T> {
    items: ItemsFn<T>,
    label: LabelFn<T>,
    on_select: Callback<(String, String)>,
}

impl<T> Clone for RowActions<T> {
    fn clone(&self) -> Self {
        Self {
            items: Arc::clone(&self.items),
            label: Arc::clone(&self.label),
            on_select: self.on_select,
        }
    }
}

impl<T: 'static> RowActions<T> {
    /// The menu items of each row; `on_select` gets the row key and the
    /// chosen item key.
    pub fn new(
        items: impl Fn(&T) -> Vec<MenuItem> + Send + Sync + 'static,
        on_select: impl Fn(String, String) + Send + Sync + 'static,
    ) -> Self {
        Self {
            items: Arc::new(items),
            label: Arc::new(|_| "Más acciones".to_owned()),
            on_select: Callback::new(move |(row, action)| on_select(row, action)),
        }
    }

    /// Accessible name of each row's kebab ("Acciones de Ana Pérez").
    pub fn label(mut self, label: impl Fn(&T) -> String + Send + Sync + 'static) -> Self {
        self.label = Arc::new(label);
        self
    }
}

/// Replaces the default empty state, shown inside the table when there
/// are no rows: `<TableEmpty slot>…</TableEmpty>`.
#[slot]
pub struct TableEmpty {
    children: ChildrenFn,
}

/// Replaces the default table skeleton shown while loading:
/// `<TableLoading slot>…</TableLoading>`.
#[slot]
pub struct TableLoading {
    children: ChildrenFn,
}

/// Table of rows of type `T`.
#[component]
pub fn DataTable<T, K>(
    /// The rows, in display order.
    #[prop(into)]
    rows: Signal<Vec<T>>,
    /// The columns, in order.
    columns: Vec<Column<T>>,
    /// Stable, unique key of a row (its id).
    row_key: K,
    /// Accessible name of the table (visually hidden `<caption>`); also
    /// names the scroll region, which then takes keyboard focus.
    #[prop(optional, into)]
    caption: Option<String>,
    /// Current sort, shown in the headers.
    #[prop(optional, into)]
    sort: Signal<Option<SortState>>,
    /// Called with the next sort when a sortable header is pressed.
    #[prop(optional, into)]
    on_sort: Option<Callback<SortState>>,
    /// Kebab of actions at the end of each row.
    #[prop(optional)]
    row_actions: Option<RowActions<T>>,
    /// Marks a row (by key) as selected: brand background and
    /// `data-selected`.
    #[prop(optional, into)]
    highlighted: Option<Callback<String, bool>>,
    /// Shows the loading placeholder instead of the table.
    #[prop(optional, into)]
    loading: Signal<bool>,
    /// Rows of the default skeleton.
    #[prop(default = 5)]
    loading_rows: usize,
    /// Custom empty state.
    #[prop(optional)]
    table_empty: Option<TableEmpty>,
    /// Custom loading placeholder.
    #[prop(optional)]
    table_loading: Option<TableLoading>,
    /// Base of the generated ids (`<id>-caption`); generated when absent.
    #[prop(optional, into)]
    id: Option<String>,
    /// Extra classes for the outer container.
    #[prop(optional, into)]
    class: Option<String>,
) -> impl IntoView
where
    T: Clone + Send + Sync + 'static,
    K: Fn(&T) -> String + Clone + Send + Sync + 'static,
{
    let id = field_id(id);
    let caption_id = format!("{id}-caption");
    let placements: Arc<[Placement]> = placements(&columns).into();
    let columns: Arc<[Column<T>]> = columns.into();
    let col_count = columns.len() + usize::from(row_actions.is_some());
    let body = Body {
        columns: Arc::clone(&columns),
        placements: Arc::clone(&placements),
        row_key,
        actions: row_actions,
        highlighted,
    };
    let is_empty = Memo::new(move |_| rows.with(Vec::is_empty));
    let empty = table_empty.map(|slot| slot.children);
    let skeleton = table_loading.map(|slot| slot.children);
    let container = join_classes(
        "overflow-hidden rounded-card border border-line bg-surface",
        class.as_deref(),
    );
    move || {
        if loading.get() {
            return Either::Left(match skeleton.clone() {
                Some(children) => Either::Left(children()),
                None => Either::Right(view! {
                    <Skeleton kind=SkeletonKind::Table columns=col_count rows=loading_rows/>
                }),
            });
        }
        let header = columns
            .iter()
            .zip(placements.iter())
            .map(|(column, place)| header_cell(column, *place, sort, on_sort))
            .collect_view();
        let actions_header = body.actions.is_some().then(|| {
            view! {
                <th scope="col" class=ACTIONS_TH data-actions-cell="">
                    <span class="sr-only">"Acciones"</span>
                </th>
            }
        });
        let rows_view = {
            let body = body.clone();
            let empty = empty.clone();
            move || {
                if is_empty.get() {
                    let content = match empty.clone() {
                        Some(children) => Either::Left(children()),
                        None => Either::Right(view! {
                            <EmptyState icon=IconName::List title="No hay datos para mostrar"/>
                        }),
                    };
                    Either::Left(view! {
                        <tr>
                            <td colspan=col_count.to_string() class="border-t border-line">
                                {content}
                            </td>
                        </tr>
                    })
                } else {
                    let key = body.row_key.clone();
                    let body = body.clone();
                    Either::Right(view! {
                        <For each=move || rows.get() key=key children=move |row| body.row(row)/>
                    })
                }
            }
        };
        let caption_view = caption.clone().map(|text| {
            view! { <caption id=caption_id.clone() class="sr-only">{text}</caption> }
        });
        let labelled = caption.is_some();
        Either::Right(view! {
            <div class=container.clone()>
                <div
                    role=labelled.then_some("region")
                    aria-labelledby=labelled.then(|| caption_id.clone())
                    tabindex=labelled.then_some("0")
                    class="overflow-x-auto focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600"
                >
                    <table class="w-full border-separate border-spacing-0 text-left text-base">
                        {caption_view}
                        <thead>
                            <tr class="bg-surface-muted">{header} {actions_header}</tr>
                        </thead>
                        <tbody>{rows_view}</tbody>
                    </table>
                </div>
            </div>
        })
    }
}

/// Where a column sits: its sticky offset (rem) and whether it draws the
/// separator after the sticky columns.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Placement {
    left: Option<f32>,
    separator: bool,
}

/// Sticky columns stack from the left: each starts after the widths of
/// the sticky columns before it (give every sticky column but the last a
/// [`Column::width_rem`]).
fn placements<T>(columns: &[Column<T>]) -> Vec<Placement> {
    let last = columns.iter().rposition(|column| column.sticky);
    let mut offset = 0.0_f32;
    columns
        .iter()
        .enumerate()
        .map(|(index, column)| {
            if column.sticky {
                let left = offset;
                offset += column.width_rem.unwrap_or(0.0);
                Placement {
                    left: Some(left),
                    separator: Some(index) == last,
                }
            } else {
                Placement {
                    left: None,
                    separator: false,
                }
            }
        })
        .collect()
}

/// The actions column stays at the right edge while the table scrolls
/// (`bg-inherit`: the row's background, so cells pass under it).
const ACTIONS_TH: &str = "sticky right-0 z-10 h-15 w-14 bg-inherit px-2";
/// An actions cell rises over the next rows' while its menu has the focus
/// (each sticky cell is its own stacking context).
const ACTIONS_TD: &str = "sticky right-0 z-10 h-16 w-14 border-t border-line bg-inherit px-2 py-2 \
    text-right align-middle focus-within:z-30";

/// Classes of a header cell: 60 px tall, 16 px semibold.
const TH: &str = "h-15 px-4 text-base font-semibold whitespace-nowrap text-ink-muted";
/// Classes of a body cell: 64 px rows, 16 px text.
const TD: &str = "h-16 border-t border-line px-4 py-2 align-middle text-ink";

fn cell_class<T>(base: &str, column: &Column<T>, place: Placement) -> String {
    let mut class = format!("{base} {}", column.align.class());
    if place.left.is_some() {
        class.push_str(" sticky z-10 bg-inherit");
    }
    if place.separator {
        class.push_str(" border-r border-line");
    }
    class
}

/// Inline `left` of a sticky cell and the fixed width, if any.
fn cell_style(place: Placement, width_rem: Option<f32>) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(left) = place.left {
        parts.push(format!("left:{left}rem"));
    }
    if let Some(width) = width_rem {
        parts.push(format!("width:{width}rem;min-width:{width}rem"));
    }
    (!parts.is_empty()).then(|| parts.join(";"))
}

fn header_cell<T: 'static>(
    column: &Column<T>,
    place: Placement,
    sort: Signal<Option<SortState>>,
    on_sort: Option<Callback<SortState>>,
) -> impl IntoView {
    let class = cell_class(TH, column, place);
    let style = cell_style(place, column.width_rem);
    let sticky = place.left.map(|_| "");
    let key = column.sort_key.clone();
    let direction = {
        let key = key.clone();
        move || {
            let key = key.as_deref()?;
            sort.with(|sort| {
                sort.as_ref()
                    .filter(|sort| sort.key == key)
                    .map(|sort| sort.direction)
            })
        }
    };
    let aria_sort = {
        let direction = direction.clone();
        move || direction().map(SortDirection::aria)
    };
    let content = match (&column.header_view, key, on_sort) {
        (Some(header), _, _) => EitherOf3::A(header()),
        (None, Some(key), Some(on_sort)) => {
            let icon = move || {
                let name = match direction() {
                    Some(SortDirection::Ascending) => IconName::ChevronUp,
                    Some(SortDirection::Descending) => IconName::ChevronDown,
                    None => IconName::ArrowUpDown,
                };
                view! { <Icon name=name size=14 class="shrink-0"/> }
            };
            EitherOf3::B(view! {
                <button
                    type="button"
                    class="inline-flex items-center gap-1 rounded-control font-semibold hover:text-ink \
                        focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600"
                    on:click=move |_| {
                        on_sort.run(SortState::next(sort.get_untracked().as_ref(), &key));
                    }
                >
                    {column.header.clone()}
                    {icon}
                </button>
            })
        }
        _ => EitherOf3::C(column.header.clone()),
    };
    view! {
        <th scope="col" class=class style=style data-sticky=sticky aria-sort=aria_sort>
            {content}
        </th>
    }
}

/// What every body row needs.
struct Body<T, K> {
    columns: Arc<[Column<T>]>,
    placements: Arc<[Placement]>,
    row_key: K,
    actions: Option<RowActions<T>>,
    highlighted: Option<Callback<String, bool>>,
}

impl<T, K: Clone> Clone for Body<T, K> {
    fn clone(&self) -> Self {
        Self {
            columns: Arc::clone(&self.columns),
            placements: Arc::clone(&self.placements),
            row_key: self.row_key.clone(),
            actions: self.actions.clone(),
            highlighted: self.highlighted,
        }
    }
}

impl<T, K> Body<T, K>
where
    T: Send + Sync + 'static,
    K: Fn(&T) -> String,
{
    fn row(&self, row: T) -> impl IntoView {
        let key = (self.row_key)(&row);
        let selected = {
            let highlighted = self.highlighted;
            let key = key.clone();
            Signal::derive(move || highlighted.is_some_and(|h| h.run(key.clone())))
        };
        let cells = self
            .columns
            .iter()
            .zip(self.placements.iter())
            .map(|(column, place)| {
                view! {
                    <td
                        class=cell_class(TD, column, *place)
                        style=cell_style(*place, column.width_rem)
                        data-sticky=place.left.map(|_| "")
                    >
                        {(column.cell)(&row)}
                    </td>
                }
            })
            .collect_view();
        let actions = self.actions.as_ref().map(|actions| {
            let items = (actions.items)(&row);
            let label = (actions.label)(&row);
            let on_select = actions.on_select;
            let key = key.clone();
            // A row without actions keeps its cell but shows no kebab.
            let menu = (!items.is_empty()).then(|| {
                view! {
                    <KebabMenu
                        items=items
                        label=label
                        size=ButtonSize::Sm
                        on_select=move |action: String| on_select.run((key.clone(), action))
                    />
                }
            });
            view! {
                <td class=ACTIONS_TD data-actions-cell="">
                    {menu}
                </td>
            }
        });
        view! {
            <tr
                data-row-key=key
                data-selected=move || selected.get().then_some("")
                class=move || {
                    if selected.get() {
                        "bg-brand-50"
                    } else {
                        "bg-surface hover:bg-canvas"
                    }
                }
            >
                {cells}
                {actions}
            </tr>
        }
    }
}

/// `base` plus the caller's extra classes, if any.
fn join_classes(base: &str, extra: Option<&str>) -> String {
    match extra.map(str::trim).filter(|e| !e.is_empty()) {
        Some(extra) => format!("{base} {extra}"),
        None => base.to_owned(),
    }
}

/// Avatar, name and grey subtitle (email, position…) of a person.
#[component]
pub fn PersonCell(
    /// Full name (bold).
    #[prop(into)]
    name: String,
    /// Grey line under the name.
    #[prop(optional, into)]
    subtitle: Option<String>,
    /// Photo URL; initials when absent.
    #[prop(optional, into)]
    src: Option<String>,
) -> impl IntoView {
    let subtitle = subtitle
        .filter(|text| !text.trim().is_empty())
        .map(|text| view! { <p class="truncate text-sm text-ink-muted">{text}</p> });
    view! {
        <div class="flex min-w-0 items-center gap-3">
            <Avatar name=name.clone() src=src.unwrap_or_default() size=AvatarSize::Md decorative=true/>
            <div class="min-w-0">
                <p class="truncate font-semibold text-ink">{name}</p>
                {subtitle}
            </div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render<V: IntoView>(view: impl FnOnce() -> V) -> String {
        Owner::new().with(|| view().into_view().to_html())
    }

    /// Opening tags that contain `marker`, in document order.
    fn tags_with<'a>(html: &'a str, marker: &str) -> Vec<&'a str> {
        html.match_indices('<')
            .map(|(at, _)| &html[at..=at + html[at..].find('>').unwrap()])
            .filter(|tag| tag.contains(marker))
            .collect()
    }

    fn attr<'a>(tag: &'a str, attr: &str) -> Option<&'a str> {
        let needle = format!(r#" {attr}=""#);
        let start = tag.find(&needle)? + needle.len();
        let len = tag[start..].find('"').unwrap();
        Some(&tag[start..start + len])
    }

    fn assert_has_classes(class: &str, expected: &str) {
        let classes: Vec<&str> = class.split_whitespace().collect();
        for c in expected.split_whitespace() {
            assert!(classes.contains(&c), "missing class {c} in {class:?}");
        }
    }

    fn classes_of(tag: &str) -> Vec<&str> {
        attr(tag, "class")
            .unwrap_or("")
            .split_whitespace()
            .collect()
    }

    #[derive(Clone)]
    struct Persona {
        id: &'static str,
        nombre: &'static str,
        email: &'static str,
        area: &'static str,
        dias: u32,
    }

    fn personas() -> Vec<Persona> {
        vec![
            Persona {
                id: "p1",
                nombre: "Ana Pérez",
                email: "ana@nexo.test",
                area: "Ventas",
                dias: 12,
            },
            Persona {
                id: "p2",
                nombre: "Bruno Díaz",
                email: "bruno@nexo.test",
                area: "Finanzas",
                dias: 3,
            },
        ]
    }

    fn columnas() -> Vec<Column<Persona>> {
        vec![
            Column::new("Nombre", |p: &Persona| {
                view! { <PersonCell name=p.nombre subtitle=p.email/> }
            })
            .sortable("nombre")
            .sticky(),
            Column::new("Área", |p: &Persona| p.area),
            Column::new("Días", |p: &Persona| p.dias.to_string())
                .sortable("dias")
                .align(Align::End)
                .width_rem(6.0),
        ]
    }

    fn acciones() -> RowActions<Persona> {
        RowActions::new(
            |_: &Persona| {
                vec![
                    MenuItem::new("editar", "Editar"),
                    MenuItem::new("baja", "Dar de baja").danger(),
                ]
            },
            |_, _| {},
        )
        .label(|p: &Persona| format!("Acciones de {}", p.nombre))
    }

    /// The people table, sorted by `sort`, with a kebab per row.
    fn tabla(sort: Option<SortState>) -> String {
        render(move || {
            view! {
                <DataTable
                    rows=personas()
                    columns=columnas()
                    row_key=|p: &Persona| p.id.to_owned()
                    caption="Colaboradores"
                    id="personas"
                    sort=sort
                    on_sort=|_: SortState| {}
                    row_actions=acciones()
                />
            }
        })
    }

    #[test]
    fn renders_table_semantics_with_grey_header() {
        let html = tabla(None);

        assert_eq!(tags_with(&html, "<table").len(), 1, "{html}");
        assert!(
            html.contains(
                r#"<caption id="personas-caption" class="sr-only">Colaboradores</caption>"#
            ),
            "{html}"
        );
        let head = tags_with(&html, "<thead")[0];
        assert!(head.starts_with("<thead"), "{head}");
        let header_row = &html[html.find("<thead").unwrap()..];
        let header_row = tags_with(header_row, "<tr")[0];
        assert_has_classes(attr(header_row, "class").unwrap(), "bg-surface-muted");
        let ths = tags_with(&html, "<th ");
        // Nombre, Área, Días and the actions column.
        assert_eq!(ths.len(), 4, "{html}");
        for th in &ths {
            assert_eq!(attr(th, "scope"), Some("col"), "{th}");
        }
        assert!(
            html.contains(r#"<span class="sr-only">Acciones</span>"#),
            "{html}"
        );
        let rows = tags_with(&html, "data-row-key");
        assert_eq!(rows.len(), 2, "{html}");
        assert!(rows[0].starts_with("<tr"), "{}", rows[0]);
        assert_eq!(attr(rows[0], "data-row-key"), Some("p1"));
        assert_eq!(attr(rows[1], "data-row-key"), Some("p2"));
        assert_eq!(tags_with(&html, "<td").len(), 2 * 4, "{html}");
        let ana = html.find("Ana Pérez").unwrap();
        let bruno = html.find("Bruno Díaz").unwrap();
        assert!(ana < bruno, "{html}");
        assert!(html.contains(">Ventas<") && html.contains(">Finanzas<"));
        assert!(html.contains(">12<") && html.contains(">3<"), "{html}");
    }

    #[test]
    fn header_is_60px_16px_semibold_and_rows_are_64px_16px() {
        let html = tabla(None);

        let table = tags_with(&html, "<table")[0];
        assert_has_classes(attr(table, "class").unwrap(), "text-base");
        assert!(!classes_of(table).contains(&"text-sm"), "{table}");
        let ths = tags_with(&html, "<th ");
        // The kebab column is as tall as the others.
        assert_has_classes(attr(ths[3], "class").unwrap(), "h-15");
        for th in &ths[..3] {
            assert_has_classes(
                attr(th, "class").unwrap(),
                "h-15 px-4 text-base font-semibold",
            );
            assert!(!classes_of(th).contains(&"text-xs"), "{th}");
            assert!(!classes_of(th).contains(&"py-3"), "{th}");
        }
        for td in tags_with(&html, "<td") {
            assert_has_classes(attr(td, "class").unwrap(), "h-16 py-2 border-t border-line");
        }
    }

    #[test]
    fn sorted_header_has_aria_sort_and_sort_buttons() {
        let html = tabla(Some(SortState::ascending("nombre")));

        let ths = tags_with(&html, "<th ");
        assert_eq!(attr(ths[0], "aria-sort"), Some("ascending"), "{}", ths[0]);
        assert_eq!(attr(ths[1], "aria-sort"), None, "{}", ths[1]);
        assert_eq!(attr(ths[2], "aria-sort"), None, "{}", ths[2]);
        // Sortable headers are buttons; "Área" is plain text.
        let header = &html[html.find("<thead").unwrap()..html.find("</thead>").unwrap()];
        let buttons = tags_with(header, "<button");
        assert_eq!(buttons.len(), 2, "{header}");
        for button in &buttons {
            assert_eq!(attr(button, "type"), Some("button"), "{button}");
        }
        assert!(header.contains("Nombre"), "{header}");
        let nombre = &header[..header.find("Área").unwrap()];
        assert!(nombre.contains(r#"data-icon="chevron-up""#), "{nombre}");
        let dias = &header[header.find("Días").unwrap()..];
        assert!(dias.contains(r#"data-icon="arrow-up-down""#), "{dias}");

        let html = tabla(Some(SortState::descending("dias")));
        let ths = tags_with(&html, "<th ");
        assert_eq!(attr(ths[0], "aria-sort"), None, "{}", ths[0]);
        assert_eq!(attr(ths[2], "aria-sort"), Some("descending"), "{}", ths[2]);
        let header = &html[html.find("<thead").unwrap()..html.find("</thead>").unwrap()];
        let dias = &header[header.find("Días").unwrap()..];
        assert!(dias.contains(r#"data-icon="chevron-down""#), "{dias}");
    }

    #[test]
    fn headers_without_on_sort_are_not_buttons() {
        let html = render(|| {
            view! {
                <DataTable
                    rows=personas()
                    columns=columnas()
                    row_key=|p: &Persona| p.id.to_owned()
                    sort=Some(SortState::ascending("nombre"))
                />
            }
        });

        let header = &html[html.find("<thead").unwrap()..html.find("</thead>").unwrap()];
        assert!(!header.contains("<button"), "{header}");
        assert_eq!(
            attr(tags_with(&html, "<th ")[0], "aria-sort"),
            Some("ascending")
        );
        // No kebab column without row actions.
        assert_eq!(tags_with(&html, "<th ").len(), 3, "{html}");
        assert!(!html.contains("aria-haspopup"), "{html}");
    }

    #[test]
    fn rows_without_actions_keep_the_cell_but_no_kebab() {
        let html = render(|| {
            let acciones = RowActions::new(
                |p: &Persona| {
                    if p.id == "p1" {
                        vec![MenuItem::new("editar", "Editar")]
                    } else {
                        Vec::new()
                    }
                },
                |_, _| {},
            );
            view! {
                <DataTable
                    rows=personas()
                    columns=columnas()
                    row_key=|p: &Persona| p.id.to_owned()
                    row_actions=acciones
                />
            }
        });
        let rows = html.matches("data-row-key=").count();
        assert_eq!(html.matches("aria-haspopup").count(), 1, "{html}");
        assert_eq!(html.matches("w-14 border-t").count(), rows, "{html}");
    }

    #[test]
    fn next_sort_flips_the_sorted_column_and_starts_others_ascending() {
        assert_eq!(
            SortState::next(None, "nombre"),
            SortState::ascending("nombre")
        );
        assert_eq!(
            SortState::next(Some(&SortState::ascending("nombre")), "nombre"),
            SortState::descending("nombre")
        );
        assert_eq!(
            SortState::next(Some(&SortState::descending("nombre")), "nombre"),
            SortState::ascending("nombre")
        );
        assert_eq!(
            SortState::next(Some(&SortState::descending("nombre")), "dias"),
            SortState::ascending("dias")
        );
    }

    #[test]
    fn sticky_first_column_and_horizontal_scroll() {
        let html = tabla(None);

        let region = tags_with(&html, "overflow-x-auto")[0];
        assert_eq!(attr(region, "role"), Some("region"), "{region}");
        assert_eq!(attr(region, "tabindex"), Some("0"), "{region}");
        assert_eq!(attr(region, "aria-labelledby"), Some("personas-caption"));
        let sticky = tags_with(&html, "data-sticky");
        // The Nombre header and one cell per row.
        assert_eq!(sticky.len(), 3, "{html}");
        for cell in &sticky {
            assert_has_classes(
                attr(cell, "class").unwrap(),
                "sticky z-10 bg-inherit border-r border-line",
            );
            assert_eq!(attr(cell, "style"), Some("left:0rem;"), "{cell}");
        }
        assert!(sticky[0].starts_with("<th"), "{}", sticky[0]);
        assert!(sticky[1].starts_with("<td"), "{}", sticky[1]);
        let area = tags_with(&html, "<th ")[1];
        assert!(!classes_of(area).contains(&"sticky"), "{area}");
    }

    #[test]
    fn alignment_and_width_apply_to_header_and_cells() {
        let html = tabla(None);

        let ths = tags_with(&html, "<th ");
        assert_has_classes(attr(ths[2], "class").unwrap(), "text-right");
        assert_has_classes(attr(ths[1], "class").unwrap(), "text-left");
        assert_eq!(
            attr(ths[2], "style"),
            Some("width:6rem;min-width:6rem;"),
            "{}",
            ths[2]
        );
        let tds = tags_with(&html, "<td");
        assert_has_classes(attr(tds[2], "class").unwrap(), "text-right");
        assert_eq!(attr(tds[2], "style"), Some("width:6rem;min-width:6rem;"));
        assert_has_classes(attr(tds[1], "class").unwrap(), "border-t border-line");
    }

    #[test]
    fn kebab_per_row_named_after_the_row() {
        let html = tabla(None);

        let triggers = tags_with(&html, r#"aria-haspopup="menu""#);
        assert_eq!(triggers.len(), 2, "{html}");
        assert_eq!(
            attr(triggers[0], "aria-label"),
            Some("Acciones de Ana Pérez")
        );
        assert_eq!(
            attr(triggers[1], "aria-label"),
            Some("Acciones de Bruno Díaz")
        );
        // The kebab is the last cell of its row.
        let first_row = &html[html.find(r#"data-row-key="p1""#).unwrap()..];
        let first_row = &first_row[..first_row.find("</tr>").unwrap()];
        let last_td = first_row.rfind("<td").unwrap();
        assert!(
            first_row[last_td..].contains("aria-haspopup"),
            "{first_row}"
        );
    }

    #[test]
    fn actions_column_sticks_to_the_right_and_rises_while_its_menu_is_open() {
        let html = tabla(None);

        let ths = tags_with(&html, "<th ");
        let actions_th = ths[3];
        assert_has_classes(
            attr(actions_th, "class").unwrap(),
            "sticky right-0 z-10 bg-inherit",
        );
        assert_eq!(
            attr(actions_th, "data-actions-cell"),
            Some(""),
            "{actions_th}"
        );
        let cells = tags_with(&html, "data-actions-cell");
        // The header plus one cell per row.
        assert_eq!(cells.len(), 3, "{html}");
        for cell in &cells[1..] {
            assert!(cell.starts_with("<td"), "{cell}");
            assert_has_classes(
                attr(cell, "class").unwrap(),
                "sticky right-0 z-10 bg-inherit focus-within:z-30",
            );
        }
    }

    #[test]
    fn person_cell_shows_avatar_name_and_subtitle() {
        let html = render(|| {
            view! { <PersonCell name="Ana Pérez" subtitle="ana@nexo.test"/> }
        });

        // Decorative avatar: the name is already visible.
        let avatar = tags_with(&html, r#"aria-hidden="true""#)[0];
        assert_has_classes(attr(avatar, "class").unwrap(), "rounded-pill");
        assert!(html.contains(">AP<"), "{html}");
        assert!(!html.contains(r#"role="img""#), "{html}");
        let name = tags_with(&html, "font-semibold text-ink")[0];
        assert!(html[html.find(name).unwrap()..].starts_with(&format!("{name}Ana Pérez<")));
        assert!(html.contains(">ana@nexo.test<"), "{html}");
        assert!(html.find("Ana Pérez").unwrap() < html.find("ana@nexo.test").unwrap());

        let html = render(|| view! { <PersonCell name="Bruno Díaz"/> });
        assert!(
            html.contains(">BD<") && html.contains("Bruno Díaz"),
            "{html}"
        );
        assert_eq!(html.matches("<p").count(), 1, "{html}");
    }

    #[test]
    fn empty_rows_keep_the_header_and_show_the_empty_state_inside() {
        let html = render(|| {
            view! {
                <DataTable
                    rows={Vec::<Persona>::new()}
                    columns=columnas()
                    row_key=|p: &Persona| p.id.to_owned()
                    row_actions=acciones()
                />
            }
        });

        assert_eq!(tags_with(&html, "<th ").len(), 4, "{html}");
        let tds = tags_with(&html, "<td");
        assert_eq!(tds.len(), 1, "{html}");
        assert_eq!(attr(tds[0], "colspan"), Some("4"), "{}", tds[0]);
        assert!(html.contains(">No hay datos para mostrar<"), "{html}");
        assert!(!html.contains("data-row-key"), "{html}");

        let html = render(|| {
            view! {
                <DataTable
                    rows={Vec::<Persona>::new()}
                    columns=columnas()
                    row_key=|p: &Persona| p.id.to_owned()
                >
                    <TableEmpty slot>
                        <EmptyState icon=IconName::Users title="Todavía no hay colaboradores"/>
                    </TableEmpty>
                </DataTable>
            }
        });
        assert_eq!(attr(tags_with(&html, "<td")[0], "colspan"), Some("3"));
        assert!(html.contains(">Todavía no hay colaboradores<"), "{html}");
        assert!(!html.contains("No hay datos para mostrar"), "{html}");
    }

    #[test]
    fn loading_shows_a_table_skeleton_instead_of_the_table() {
        let html = render(|| {
            view! {
                <DataTable
                    rows=personas()
                    columns=columnas()
                    row_key=|p: &Persona| p.id.to_owned()
                    row_actions=acciones()
                    loading=true
                    loading_rows=3
                />
            }
        });

        assert!(!html.contains("<table"), "{html}");
        assert!(!html.contains("Ana Pérez"), "{html}");
        let skeleton = tags_with(&html, "data-skeleton=")[0];
        assert_eq!(attr(skeleton, "data-skeleton"), Some("table"));
        assert_eq!(attr(skeleton, "aria-busy"), Some("true"));
        assert_eq!(html.matches("data-skeleton-row").count(), 3, "{html}");
        // Header plus three rows of four cells.
        assert_eq!(html.matches("data-skeleton-cell").count(), 4 * 4, "{html}");

        let html = render(|| {
            view! {
                <DataTable
                    rows=personas()
                    columns=columnas()
                    row_key=|p: &Persona| p.id.to_owned()
                    loading=true
                >
                    <TableLoading slot>
                        <p>"Buscando colaboradores…"</p>
                    </TableLoading>
                </DataTable>
            }
        });
        assert!(html.contains(">Buscando colaboradores…<"), "{html}");
        assert!(!html.contains("data-skeleton"), "{html}");
        assert!(!html.contains("<table"), "{html}");
    }

    #[test]
    fn custom_header_view_highlighted_rows_and_stacked_sticky_columns() {
        let html = render(|| {
            let mut columns = vec![Column::new("Marca", |p: &Persona| format!("[{}]", p.id))
                .header_view(|| view! { <input type="checkbox" aria-label="Todas"/> })
                .sticky()
                .width_rem(3.0)];
            columns.extend(columnas());
            view! {
                <DataTable
                    rows=personas()
                    columns=columns
                    row_key=|p: &Persona| p.id.to_owned()
                    highlighted=Callback::new(|key: String| key == "p2")
                />
            }
        });

        let ths = tags_with(&html, "<th ");
        assert_eq!(ths.len(), 4, "{html}");
        let first_header = &html[html.find(ths[0]).unwrap()..html.find(ths[1]).unwrap()];
        assert!(
            first_header.contains(r#"aria-label="Todas""#),
            "{first_header}"
        );
        assert!(!first_header.contains("Marca"), "{first_header}");

        let rows = tags_with(&html, "data-row-key");
        assert_eq!(attr(rows[0], "data-selected"), None, "{}", rows[0]);
        assert_has_classes(attr(rows[0], "class").unwrap(), "bg-surface");
        assert!(rows[1].contains("data-selected"), "{}", rows[1]);
        assert_has_classes(attr(rows[1], "class").unwrap(), "bg-brand-50");

        // The mark column sticks at 0, Nombre right after it, and only the
        // last sticky column draws the separator.
        assert_eq!(
            attr(ths[0], "style"),
            Some("left:0rem;width:3rem;min-width:3rem;")
        );
        assert_eq!(attr(ths[1], "style"), Some("left:3rem;"));
        assert!(!classes_of(ths[0]).contains(&"border-r"), "{}", ths[0]);
        assert_has_classes(attr(ths[1], "class").unwrap(), "sticky border-r");
        assert!(html.contains(">[p1]<"), "{html}");
    }
}
