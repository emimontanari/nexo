//! Multiple selection for [`DataTable`](super::table::DataTable)
//! (F0-09, issue #26).
//!
//! - [`Selection`]: the set of selected row keys (a copyable signal).
//! - [`Selection::column`]: a leading, sticky [`Column`] with one checkbox
//!   per row (labelled "Seleccionar <fila>") and a select-all checkbox in
//!   the header that is checked, unchecked or indeterminate
//!   ([`SelectAllState`]) over the rows on screen.
//! - [`Selection::highlight`]: pass it as the table's `highlighted` to
//!   tint the selected rows.
//! - [`BulkActionBar`]: "N seleccionados", the caller's bulk action buttons
//!   and "Limpiar selección"; hidden while nothing is selected (README §2.7
//!   "Acciones masivas", admin.md §9 "Permisos").
//!
//! It composes with the table through its public hooks; `table.rs` does
//! not know about selection:
//!
//! ```ignore
//! let selection = Selection::new();
//! let mut columns = vec![selection.column(rows, |p: &P| p.id.clone(), |p: &P| p.name.clone())];
//! columns.extend(people_columns());
//! view! {
//!     <BulkActionBar selection=selection>
//!         <Button>"Cambiar permisos"</Button>
//!     </BulkActionBar>
//!     <DataTable rows=rows columns=columns row_key=|p: &P| p.id.clone()
//!         highlighted=selection.highlight()/>
//! }
//! ```
//!
//! The checkboxes are native inputs: their live state is set as DOM
//! properties (`checked`, `indeterminate`, which has no HTML attribute);
//! the server render carries the `checked` attribute and `data-state`
//! (`checked`, `unchecked`, `indeterminate`).
//!
//! Styling only uses the design tokens in `style/tailwind.css`.

use std::collections::BTreeSet;

use leptos::prelude::*;

use super::button::{Button, ButtonSize, ButtonVariant};
use super::table::{Align, Column};

/// State of the select-all checkbox over the rows on screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectAllState {
    /// No row selected.
    None,
    /// Some, not all, rows selected (indeterminate).
    Some,
    /// Every row selected (and at least one row).
    All,
}

impl SelectAllState {
    /// Value of `data-state`.
    pub const fn slug(self) -> &'static str {
        match self {
            SelectAllState::None => "unchecked",
            SelectAllState::Some => "indeterminate",
            SelectAllState::All => "checked",
        }
    }
}

/// Selected row keys.
#[derive(Clone, Copy, Debug)]
pub struct Selection {
    keys: RwSignal<BTreeSet<String>>,
}

impl Default for Selection {
    fn default() -> Self {
        Self::new()
    }
}

impl Selection {
    /// Nothing selected.
    pub fn new() -> Self {
        Self {
            keys: RwSignal::new(BTreeSet::new()),
        }
    }

    /// Whether the row `key` is selected (tracked).
    pub fn is_selected(self, key: &str) -> bool {
        self.keys.with(|keys| keys.contains(key))
    }

    /// Selects or unselects one row.
    pub fn toggle(self, key: &str) {
        self.keys.update(|keys| {
            if !keys.remove(key) {
                keys.insert(key.to_owned());
            }
        });
    }

    /// How many rows are selected (tracked).
    pub fn count(self) -> usize {
        self.keys.with(BTreeSet::len)
    }

    /// Selected keys, sorted (tracked).
    pub fn keys(self) -> Vec<String> {
        self.keys.with(|keys| keys.iter().cloned().collect())
    }

    /// Keeps only the selected keys `keep` accepts (for instance, rows that
    /// are still selectable after a re-fetch).
    pub fn retain(self, keep: impl Fn(&str) -> bool) {
        let stale = self
            .keys
            .with_untracked(|keys| keys.iter().any(|key| !keep(key)));
        if stale {
            self.keys.update(|keys| keys.retain(|key| keep(key)));
        }
    }

    /// Unselects everything.
    pub fn clear(self) {
        if self.keys.with_untracked(|keys| !keys.is_empty()) {
            self.keys.update(BTreeSet::clear);
        }
    }

    /// State of the select-all checkbox over `visible` keys (tracked).
    pub fn state_of(self, visible: &[String]) -> SelectAllState {
        let selected = self
            .keys
            .with(|keys| visible.iter().filter(|key| keys.contains(*key)).count());
        match selected {
            0 => SelectAllState::None,
            n if n == visible.len() => SelectAllState::All,
            _ => SelectAllState::Some,
        }
    }

    /// Select-all pressed: selects every `visible` row unless all are
    /// already selected, in which case it unselects them. Rows selected
    /// elsewhere (other pages) are kept.
    pub fn toggle_all(self, visible: &[String]) {
        self.keys.update(|keys| {
            let all = !visible.is_empty() && visible.iter().all(|key| keys.contains(key));
            if all {
                for key in visible {
                    keys.remove(key);
                }
            } else {
                keys.extend(visible.iter().cloned());
            }
        });
    }

    /// The table's `highlighted` hook: true for selected rows.
    pub fn highlight(self) -> Callback<String, bool> {
        Callback::new(move |key: String| self.is_selected(&key))
    }

    /// Leading checkbox column for a [`DataTable`](super::table::DataTable)
    /// over `rows`: `row_key` must match the table's, `row_label` names
    /// each row ("Seleccionar Ana Pérez"). It is sticky and 3 rem wide, so
    /// a sticky first data column stacks right after it.
    pub fn column<T, K, L>(self, rows: Signal<Vec<T>>, row_key: K, row_label: L) -> Column<T>
    where
        T: Send + Sync + 'static,
        K: Fn(&T) -> String + Clone + Send + Sync + 'static,
        L: Fn(&T) -> String + Send + Sync + 'static,
    {
        self.column_when(rows, row_key, row_label, |_: &T| true, "", "")
    }

    /// [`Selection::column`] where only the rows `enabled` accepts can be
    /// selected. The others get a disabled, unchecked checkbox whose
    /// `title` is `disabled_reason` and whose `aria-describedby` points at
    /// one hidden node of the column header (id `reason_id`, unique on the
    /// page) holding it, so the reason is never part of a row's text. The
    /// select-all checkbox reflects and toggles the enabled rows only, and
    /// is disabled when none is on screen. Selected keys of rows that are
    /// not enabled stay in the selection (nothing is written while the
    /// table renders) but never show as checked.
    pub fn column_when<T, K, L, E>(
        self,
        rows: Signal<Vec<T>>,
        row_key: K,
        row_label: L,
        enabled: E,
        disabled_reason: impl Into<String>,
        reason_id: impl Into<String>,
    ) -> Column<T>
    where
        T: Send + Sync + 'static,
        K: Fn(&T) -> String + Clone + Send + Sync + 'static,
        L: Fn(&T) -> String + Send + Sync + 'static,
        E: Fn(&T) -> bool + Clone + Send + Sync + 'static,
    {
        let reason: String = disabled_reason.into();
        let reason_id: String = reason_id.into();
        let header_reason = (!reason.is_empty() && !reason_id.is_empty())
            .then(|| (reason_id.clone(), reason.clone()));
        let described = header_reason.as_ref().map(|(id, _)| id.clone());
        let (visible_key, visible_enabled) = (row_key.clone(), enabled.clone());
        let visible =
            move || rows.with(|rows| selectable_keys(rows, &visible_key, &visible_enabled));
        let header = move || {
            let visible = visible.clone();
            // Plain closures, not arena-stored signals: the effects that
            // read them never outlive what they read.
            let state = {
                let visible = visible.clone();
                move || self.state_of(&visible())
            };
            let (s1, s2, s3) = (state.clone(), state.clone(), state);
            let shared_reason = header_reason.clone().map(|(id, text)| {
                view! { <span id=id hidden>{text}</span> }
            });
            view! {
                <input
                    type="checkbox"
                    aria-label="Seleccionar todas las filas"
                    class=CHECKBOX
                    data-state=move || s1().slug()
                    checked=move || s2() == SelectAllState::All
                    prop:checked=move || s3() == SelectAllState::All
                    prop:indeterminate={
                        let visible = visible.clone();
                        move || self.state_of(&visible()) == SelectAllState::Some
                    }
                    disabled={
                        let visible = visible.clone();
                        move || visible().is_empty()
                    }
                    on:change=move |_| self.toggle_all(&visible())
                />
                {shared_reason}
            }
        };
        let cell = move |row: &T| {
            let key = row_key(row);
            let label = format!("Seleccionar {}", row_label(row));
            let on = enabled(row);
            // Only an enabled row shows as checked.
            let selected = {
                let key = key.clone();
                move || on && self.is_selected(&key)
            };
            let (c1, c2, c3) = (selected.clone(), selected.clone(), selected);
            view! {
                <input
                    type="checkbox"
                    aria-label=label
                    class=CHECKBOX
                    data-state=move || if c1() { "checked" } else { "unchecked" }
                    checked=c2
                    prop:checked=c3
                    disabled=!on
                    title=(!on).then(|| reason.clone())
                    aria-describedby=described.clone().filter(|_| !on)
                    on:change=move |_| {
                        if on {
                            self.toggle(&key);
                        }
                    }
                />
            }
        };
        Column::new("Selección", cell)
            .header_view(header)
            .sticky()
            .width_rem(3.0)
            .align(Align::Center)
    }
}

/// Keys of the `rows` that `enabled` accepts, in order: what the
/// select-all checkbox reflects and toggles.
pub fn selectable_keys<T>(
    rows: &[T],
    row_key: impl Fn(&T) -> String,
    enabled: impl Fn(&T) -> bool,
) -> Vec<String> {
    rows.iter()
        .filter(|row| enabled(row))
        .map(row_key)
        .collect()
}

/// Classes of the native checkboxes (brand accent, focus ring).
const CHECKBOX: &str = "size-4 cursor-pointer align-middle accent-brand-600 \
    focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600 \
    disabled:cursor-not-allowed disabled:opacity-50";

/// Bar with the selection count, bulk actions and "Limpiar selección".
/// Renders nothing while the selection is empty.
#[component]
pub fn BulkActionBar(
    /// The table's selection.
    selection: Selection,
    /// Accessible name of the toolbar.
    #[prop(default = "Acciones masivas".into(), into)]
    label: String,
    /// Text of the clear button.
    #[prop(default = "Limpiar selección".into(), into)]
    clear_label: String,
    /// The count line for a selection size ("3 solicitudes
    /// seleccionadas"); [`selected_text`] when absent.
    #[prop(optional, into)]
    count_text: Option<Callback<usize, String>>,
    /// How many selected rows count (shown, and the bar hides at zero);
    /// every selected key when absent. A caller whose selection may keep
    /// keys of rows that can no longer be chosen passes its own count.
    #[prop(optional, into)]
    count: Option<Signal<usize>>,
    /// Bulk action buttons.
    children: ChildrenFn,
) -> impl IntoView {
    let count = Memo::new(move |_| match count {
        Some(count) => count.get(),
        None => selection.count(),
    });
    let shown = Memo::new(move |_| count.get() > 0);
    move || {
        shown.get().then(|| {
            let clear_label = clear_label.clone();
            let children = children.clone();
            view! {
                <div
                    role="toolbar"
                    aria-label=label.clone()
                    class="flex flex-wrap items-center gap-3 rounded-card border border-brand-100 bg-brand-50 px-4 py-2"
                >
                    <p role="status" class="text-sm font-semibold text-ink">
                        {move || match count_text {
                            Some(text) => text.run(count.get()),
                            None => selected_text(count.get()),
                        }}
                    </p>
                    <div class="flex flex-wrap items-center gap-2">{children()}</div>
                    <Button
                        variant=ButtonVariant::Text
                        size=ButtonSize::Sm
                        class="ml-auto"
                        on:click=move |_| selection.clear()
                    >
                        {clear_label}
                    </Button>
                </div>
            }
        })
    }
}

/// "1 seleccionado", "N seleccionados".
pub fn selected_text(count: usize) -> String {
    if count == 1 {
        "1 seleccionado".to_owned()
    } else {
        format!("{count} seleccionados")
    }
}

#[cfg(test)]
mod tests {
    use super::super::table::DataTable;
    use super::*;

    fn render<V: IntoView>(view: impl FnOnce() -> V) -> String {
        Owner::new().with(|| view().into_view().to_html())
    }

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

    fn has_flag(tag: &str, name: &str) -> bool {
        tag.split(|c: char| c.is_whitespace() || c == '>')
            .any(|part| part == name || part.starts_with(&format!("{name}=")))
    }

    fn assert_has_classes(class: &str, expected: &str) {
        let classes: Vec<&str> = class.split_whitespace().collect();
        for c in expected.split_whitespace() {
            assert!(classes.contains(&c), "missing class {c} in {class:?}");
        }
    }

    #[derive(Clone)]
    struct Persona {
        id: &'static str,
        nombre: &'static str,
    }

    fn personas() -> Vec<Persona> {
        vec![
            Persona {
                id: "p1",
                nombre: "Ana Pérez",
            },
            Persona {
                id: "p2",
                nombre: "Bruno Díaz",
            },
            Persona {
                id: "p3",
                nombre: "Carla Gómez",
            },
        ]
    }

    fn keys(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| (*id).to_owned()).collect()
    }

    /// The table with a selection column, after selecting `selected`.
    fn tabla(selected: &'static [&'static str]) -> String {
        render(move || {
            let selection = Selection::new();
            for key in selected {
                selection.toggle(key);
            }
            let rows = Signal::stored(personas());
            let columns = vec![
                selection.column(
                    rows,
                    |p: &Persona| p.id.to_owned(),
                    |p: &Persona| p.nombre.to_owned(),
                ),
                Column::new("Nombre", |p: &Persona| p.nombre).sticky(),
            ];
            view! {
                <DataTable
                    rows=rows
                    columns=columns
                    row_key=|p: &Persona| p.id.to_owned()
                    highlighted=selection.highlight()
                />
            }
        })
    }

    fn select_all(html: &str) -> &str {
        let all = tags_with(html, r#"aria-label="Seleccionar todas las filas""#);
        assert_eq!(all.len(), 1, "{html}");
        all[0]
    }

    #[test]
    fn select_all_is_unchecked_indeterminate_or_checked() {
        let html = tabla(&[]);
        let all = select_all(&html);
        assert!(all.starts_with(r#"<input type="checkbox""#), "{all}");
        assert_eq!(attr(all, "data-state"), Some("unchecked"));
        assert!(!has_flag(all, "checked"), "{all}");

        let html = tabla(&["p2"]);
        let all = select_all(&html);
        assert_eq!(attr(all, "data-state"), Some("indeterminate"));
        assert!(!has_flag(all, "checked"), "{all}");

        let html = tabla(&["p1", "p2", "p3"]);
        let all = select_all(&html);
        assert_eq!(attr(all, "data-state"), Some("checked"));
        assert!(has_flag(all, "checked"), "{all}");
        // It lives in a column header.
        let th = &html[..html.find(all).unwrap()];
        assert!(th[th.rfind('<').unwrap()..].starts_with("<th "), "{html}");
    }

    #[test]
    fn row_checkboxes_are_labelled_per_row_and_reflect_the_selection() {
        let html = tabla(&["p2"]);

        let boxes = tags_with(&html, r#"aria-label="Seleccionar "#);
        let rows: Vec<&str> = boxes
            .iter()
            .copied()
            .filter(|tag| !tag.contains("todas las filas"))
            .collect();
        assert_eq!(rows.len(), 3, "{html}");
        assert_eq!(attr(rows[0], "aria-label"), Some("Seleccionar Ana Pérez"));
        assert_eq!(attr(rows[1], "aria-label"), Some("Seleccionar Bruno Díaz"));
        assert_eq!(attr(rows[2], "aria-label"), Some("Seleccionar Carla Gómez"));
        for row in &rows {
            assert!(row.starts_with(r#"<input type="checkbox""#), "{row}");
        }
        assert!(!has_flag(rows[0], "checked"), "{}", rows[0]);
        assert!(has_flag(rows[1], "checked"), "{}", rows[1]);
        assert_eq!(attr(rows[1], "data-state"), Some("checked"));
        assert_eq!(attr(rows[0], "data-state"), Some("unchecked"));

        // Selected rows are highlighted.
        let trs = tags_with(&html, "data-row-key");
        assert!(!trs[0].contains("data-selected"), "{}", trs[0]);
        assert!(trs[1].contains("data-selected"), "{}", trs[1]);
    }

    #[test]
    fn checkbox_column_is_a_narrow_sticky_leading_column() {
        let html = tabla(&[]);

        let ths = tags_with(&html, "<th ");
        assert_eq!(ths.len(), 2, "{html}");
        assert_has_classes(attr(ths[0], "class").unwrap(), "sticky text-center");
        assert_eq!(
            attr(ths[0], "style"),
            Some("left:0rem;width:3rem;min-width:3rem;")
        );
        // The name column sticks right after it.
        assert_eq!(attr(ths[1], "style"), Some("left:3rem;"));
        assert!(!html.contains(">Selección<"), "{html}");
    }

    #[test]
    fn select_all_without_rows_is_disabled() {
        let html = render(|| {
            let selection = Selection::new();
            let rows = Signal::stored(Vec::<Persona>::new());
            let columns = vec![selection.column(
                rows,
                |p: &Persona| p.id.to_owned(),
                |p: &Persona| p.nombre.to_owned(),
            )];
            view! { <DataTable rows=rows columns=columns row_key=|p: &Persona| p.id.to_owned()/> }
        });
        let all = select_all(&html);
        assert!(has_flag(all, "disabled"), "{all}");
        assert_eq!(attr(all, "data-state"), Some("unchecked"));
    }

    #[test]
    fn selection_toggles_counts_and_clears() {
        Owner::new().with(|| {
            let selection = Selection::new();
            let visible = keys(&["p1", "p2", "p3"]);
            assert_eq!(selection.state_of(&visible), SelectAllState::None);
            assert_eq!(selection.state_of(&[]), SelectAllState::None);

            selection.toggle("p1");
            assert!(selection.is_selected("p1"));
            assert_eq!(selection.count(), 1);
            assert_eq!(selection.state_of(&visible), SelectAllState::Some);

            // Some → all.
            selection.toggle_all(&visible);
            assert_eq!(selection.count(), 3);
            assert_eq!(selection.state_of(&visible), SelectAllState::All);

            // All → none (of the visible ones); others are kept.
            selection.toggle("otra-pagina");
            selection.toggle_all(&visible);
            assert_eq!(selection.keys(), keys(&["otra-pagina"]));
            assert_eq!(selection.state_of(&visible), SelectAllState::None);

            selection.toggle("p2");
            selection.toggle("p2");
            assert!(!selection.is_selected("p2"));

            selection.toggle_all(&visible);
            assert_eq!(selection.count(), 4);
            selection.clear();
            assert_eq!(selection.count(), 0);
            assert!(selection.keys().is_empty());
        });
    }

    #[test]
    fn bulk_bar_shows_count_actions_and_clear() {
        let html = render(|| {
            let selection = Selection::new();
            selection.toggle("p1");
            selection.toggle("p3");
            view! {
                <BulkActionBar selection=selection>
                    <Button size=ButtonSize::Sm>"Cambiar permisos"</Button>
                </BulkActionBar>
            }
        });

        let bar = tags_with(&html, r#"role="toolbar""#);
        assert_eq!(bar.len(), 1, "{html}");
        assert_eq!(attr(bar[0], "aria-label"), Some("Acciones masivas"));
        assert_has_classes(attr(bar[0], "class").unwrap(), "bg-brand-50");
        let count = tags_with(&html, r#"role="status""#)[0];
        assert!(
            html.contains(&format!("{count}2 seleccionados</")),
            "{html}"
        );
        let buttons = tags_with(&html, "<button");
        assert_eq!(buttons.len(), 2, "{html}");
        assert!(html.contains(">Cambiar permisos</button>"), "{html}");
        assert!(html.contains(">Limpiar selección</button>"), "{html}");
        assert!(html.find("Cambiar permisos").unwrap() < html.find("Limpiar selección").unwrap());
    }

    #[test]
    fn bulk_bar_is_hidden_without_selection_and_singular_with_one() {
        let html = render(|| {
            let selection = Selection::new();
            view! {
                <BulkActionBar selection=selection>
                    <Button>"Cambiar permisos"</Button>
                </BulkActionBar>
            }
        });
        assert!(!html.contains("toolbar"), "{html}");
        assert!(!html.contains("Cambiar permisos"), "{html}");

        assert_eq!(selected_text(1), "1 seleccionado");
        assert_eq!(selected_text(2), "2 seleccionados");
        assert_eq!(selected_text(12), "12 seleccionados");
    }

    /// The table with a selection column where only `p1` and `p3` are
    /// selectable, after selecting `selected`.
    fn tabla_parcial(rows: Vec<Persona>, selected: &'static [&'static str]) -> String {
        render(move || {
            let selection = Selection::new();
            for key in selected {
                selection.toggle(key);
            }
            let rows = Signal::stored(rows);
            let columns = vec![selection.column_when(
                rows,
                |p: &Persona| p.id.to_owned(),
                |p: &Persona| p.nombre.to_owned(),
                |p: &Persona| p.id != "p2",
                "No se puede elegir",
                "personas-motivo",
            )];
            view! { <DataTable rows=rows columns=columns row_key=|p: &Persona| p.id.to_owned()/> }
        })
    }

    #[test]
    fn rows_left_out_by_the_predicate_are_disabled_and_say_why() {
        let html = tabla_parcial(personas(), &[]);
        let bruno = tags_with(&html, r#"aria-label="Seleccionar Bruno Díaz""#)[0];
        assert!(has_flag(bruno, "disabled"), "{bruno}");
        assert_eq!(attr(bruno, "title"), Some("No se puede elegir"));
        assert_eq!(attr(bruno, "aria-describedby"), Some("personas-motivo"));
        // One hidden node in the header, none in the rows.
        let reason = tags_with(&html, r#"id="personas-motivo""#);
        assert_eq!(reason.len(), 1, "{html}");
        assert!(has_flag(reason[0], "hidden"), "{}", reason[0]);
        assert!(html.contains(&format!("{}No se puede elegir</span>", reason[0])));
        let body = &html[html.find("<tbody").unwrap()..];
        assert!(!body.contains("No se puede elegir<"), "{body}");
        for name in ["Ana Pérez", "Carla Gómez"] {
            let tag = tags_with(&html, &format!(r#"aria-label="Seleccionar {name}""#))[0];
            assert!(!has_flag(tag, "disabled"), "{tag}");
            assert_eq!(attr(tag, "title"), None, "{tag}");
        }

        // A selected key of a disabled row never shows as checked.
        let html = tabla_parcial(personas(), &["p2"]);
        let bruno = tags_with(&html, r#"aria-label="Seleccionar Bruno Díaz""#)[0];
        assert_eq!(attr(bruno, "data-state"), Some("unchecked"), "{bruno}");
        assert!(!has_flag(bruno, "checked"), "{bruno}");

        // The default column keeps every row selectable.
        let html = tabla(&[]);
        let boxes = tags_with(&html, r#"type="checkbox""#);
        assert_eq!(boxes.len(), 4, "{html}");
        assert!(boxes.iter().all(|tag| !has_flag(tag, "disabled")), "{html}");
        assert!(!html.contains("aria-describedby"), "{html}");
    }

    #[test]
    fn select_all_counts_only_the_selectable_rows() {
        // Both selectable rows selected: checked, though p2 is not.
        let all_html = tabla_parcial(personas(), &["p1", "p3"]);
        let all = select_all(&all_html);
        assert_eq!(attr(all, "data-state"), Some("checked"));
        let some_html = tabla_parcial(personas(), &["p3"]);
        assert_eq!(
            attr(select_all(&some_html), "data-state"),
            Some("indeterminate")
        );
        // Only the unselectable row on screen: disabled.
        let only = personas().into_iter().filter(|p| p.id == "p2").collect();
        let html = tabla_parcial(only, &[]);
        assert!(has_flag(select_all(&html), "disabled"), "{html}");
    }

    #[test]
    fn select_all_selects_only_the_selectable_rows() {
        Owner::new().with(|| {
            let selection = Selection::new();
            let selectable = selectable_keys(
                &personas(),
                |p: &Persona| p.id.to_owned(),
                |p: &Persona| p.id != "p2",
            );
            assert_eq!(selectable, keys(&["p1", "p3"]));
            selection.toggle_all(&selectable);
            assert_eq!(selection.keys(), keys(&["p1", "p3"]));
            assert_eq!(selection.state_of(&selectable), SelectAllState::All);
            selection.toggle_all(&selectable);
            assert_eq!(selection.count(), 0);
        });
    }

    #[test]
    fn retain_drops_the_keys_the_caller_rejects() {
        Owner::new().with(|| {
            let selection = Selection::new();
            for key in ["p1", "p2", "p3"] {
                selection.toggle(key);
            }
            selection.retain(|key| key != "p2");
            assert_eq!(selection.keys(), keys(&["p1", "p3"]));
            selection.retain(|_| true);
            assert_eq!(selection.count(), 2);
        });
    }

    #[test]
    fn bulk_bar_takes_the_caller_count_text() {
        // The caller's count replaces the number of keys; zero hides it.
        let counted = |count: usize| {
            render(move || {
                let selection = Selection::new();
                selection.toggle("p1");
                selection.toggle("p2");
                view! {
                    <BulkActionBar selection=selection count=Signal::stored(count)>
                        <Button>"Aprobar"</Button>
                    </BulkActionBar>
                }
            })
        };
        assert!(counted(1).contains(">1 seleccionado</p>"), "{}", counted(1));
        assert!(!counted(0).contains("toolbar"), "{}", counted(0));

        let html = render(|| {
            let selection = Selection::new();
            selection.toggle("p2");
            let text = Callback::new(|n: usize| format!("{n} solicitudes elegidas"));
            view! {
                <BulkActionBar selection=selection count_text=text>
                    <Button size=ButtonSize::Sm>"Aprobar"</Button>
                </BulkActionBar>
            }
        });
        let count = tags_with(&html, r#"role="status""#)[0];
        assert!(
            html.contains(&format!("{count}1 solicitudes elegidas</")),
            "{html}"
        );
        assert!(!html.contains("seleccionado"), "{html}");
    }
}
