//! The week or the month of shifts of `/panel/turnos` (S9, S11, S13 and S14
//! of `odd/tasks/asistencia.md`, T5a and T5b): artboards
//! `01-grilla-semanal.html` and `02-grilla-mensual.html` with the menus of
//! `03-menus-de-celda.html`, the detail of `04-detalle-y-edicion.html` and
//! the filters of `07-filtros.html` ([`super::grid_filters`]).
//!
//! One row per person with the hours scheduled that week and one column per
//! day; a cell is a shift (in the shift's colour, with its name and every
//! range), a rest day, a holiday, a pending removal or nothing. What a day
//! holds is resolved on the server ([`super::schedule`]); this page only
//! draws it and calls the server fns of [`super::assignment`].
//!
//! What each profile gets:
//! - RR.HH. (admin) sees every person, the drafts (dashed cells), the draft
//!   chip and the counters "Conflictos (n)" and "Publicar (n)", and every
//!   control that writes: the menu of a filled cell (ver detalle, editar,
//!   publicar turno, eliminar), the panel of an empty cell (asignar turno,
//!   día de descanso or plantilla), the detail's "Editar turno" and the "+"
//!   menu.
//! - A leader sees their direct reports (never their own row), drafts and
//!   counters included, and every control that writes their schedule (S15:
//!   "El líder también, en su equipo"); "Publicar (n)" counts and publishes
//!   their team's changes. The repository stays RR.HH.'s: no link to it, no
//!   shift from scratch, no "Crear plantilla", and "Editar turno" shows the
//!   shift's own fields read-only.
//! - A collaborator sees only their own published week: the server never
//!   sends them a draft, and the page has no counters and no menus.
//!
//! The period and the filters live in the URL ([`super::grid_filters`]):
//! `?semana=AAAA-MM-DD` (any day of it) or `?vista=mensual&mes=AAAA-MM`;
//! without them the server answers the company's current week or month, so
//! "today" and the bounds never come from the browser. The month shows
//! narrow cells (a shift's start and end, the bed of a rest day, the
//! holiday) and the hours of the month per person. "Conflictos (n)" is a
//! switch of the conflict filter, and a conflicting cell says which of the
//! two rules it breaks. Every action re-reads the period through the page's
//! resource (no navigation) and reports itself in a toast; an answer that
//! arrives after the page is gone, or after a newer action, is ignored.
//!
//! Whoever writes also copies a day ("Copiar" of a filled cell) and pastes it on
//! another cell (its menu, or the panel of an empty one) or on every cell
//! chosen with "Seleccionar todo"; "Duplicar planificación" copies the
//! period on screen for the people on screen onto another period after a
//! confirmation that says how many days change ([`super::copy`]).
//!
//! Left out on purpose: sedes and ubicación (decision of 11/12).

use chrono::{Datelike, Days, Months, NaiveDate, Weekday};
use leptos::prelude::*;
use leptos_router::hooks::{use_navigate, use_query_map};
use leptos_router::NavigateOptions;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::assignment::{
    assign_pattern, assign_rest_day, assign_shift_entries, clear_scheduled_day, delete_shift_entry,
    discard_schedule_change, publish_schedule, publish_schedule_change, save_schedule_edit,
    schedule_month, schedule_week,
};
use super::copy::{
    duplicate_schedule, paste_schedule, preview_duplicate, CellRef, DuplicateInput, PasteInput,
};
use super::grid_filters::{grid_href, period_of, FilterForm, FilterPanel, Filters, Period};
use super::grid_panels::{
    AssignPanel, Catalog, Confirmation, DetailPanel, DuplicateForm, DuplicatePanel, EditForm,
    EditPanel, PatternForm, PatternPanel, RestForm, RestPanel, ShiftForm, ShiftPanel,
};
use super::schedule::{
    DayClearInput, DayRule, DaySchedule, Frequency, PatternAssignmentDetails,
    PatternAssignmentInput, RestDayInput, RuleOrigin, ScheduleEdit, SchedulePerson, ScheduleRange,
    ShiftEntryDetails, ShiftEntryInput,
};
use super::server::{admin_shift_patterns, admin_shift_templates};
use super::types::{color_of, error_text};
use crate::shell::ADMIN_SHIFTS_ROUTE;
use crate::ui::{
    Avatar, AvatarSize, Button, ButtonSize, ButtonVariant, Icon, IconButton, IconName, MenuButton,
    MenuItem, PageActions, PageHeader, SearchInput, Skeleton, SkeletonKind, ToastRegion, Toasts,
};

/// Title of the page.
const TITLE: &str = "Turnos laborales";
/// The page.
pub const PAGE_HREF: &str = "/panel/turnos";
/// Query parameter of the week shown (any day of it, `AAAA-MM-DD`).
pub const WEEK_PARAM: &str = "semana";

// ---------------------------------------------------------------------------
// Who is looking
// ---------------------------------------------------------------------------

/// What the signed-in user may see and do here: the permissions of the
/// schedule they hold, as their shell brought them (the server decides the
/// same with the resolver; T9 of `odd/tasks/usuarios-roles-ajustes.md`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Viewer {
    /// `turnos.ver_equipo`: the team, its drafts and the counters.
    team: bool,
    /// `turnos.asignar`: the controls that write the team's schedule.
    assign: bool,
    /// `turnos.publicar`: publishing or discarding the team's changes.
    publish: bool,
    /// `turnos.ver_catalogo`: the repository to choose from.
    catalog: bool,
    /// `turnos.administrar_catalogo`: the repository written from here.
    repository: bool,
}

impl Viewer {
    /// RR.HH.: everybody, drafts included, and every control.
    pub const ADMIN: Viewer = Viewer {
        team: true,
        assign: true,
        publish: true,
        catalog: true,
        repository: true,
    };
    /// A leader with Líder's default permissions: their team, drafts
    /// included, and the controls that write its schedule (S15), not the
    /// repository.
    pub const LEADER: Viewer = Viewer {
        repository: false,
        ..Viewer::ADMIN
    };
    /// A collaborator (or anybody else): their own published week.
    pub const PERSON: Viewer = Viewer {
        team: false,
        assign: false,
        publish: false,
        catalog: false,
        repository: false,
    };

    /// The viewer who holds `held`. One writes or publishes only what one
    /// sees: without the team there is nothing of it on screen.
    pub fn of(held: &crate::permissions::Held) -> Self {
        use crate::permissions::Permission as P;
        let team = held.has(P::ScheduleTeam);
        Viewer {
            team,
            assign: team && held.has(P::ScheduleAssign),
            publish: team && held.has(P::SchedulePublish),
            catalog: held.has(P::ShiftCatalogView),
            repository: held.has(P::ShiftCatalogEdit),
        }
    }

    /// The same viewer on their own row: they read it, they never write
    /// it (the server refuses a leader's own schedule).
    pub fn read_only(self) -> Self {
        Viewer {
            assign: false,
            publish: false,
            ..self
        }
    }

    /// Whether the controls that write the schedule are offered (the
    /// server checks whose: [`super::assignment::ssr::View::confirm_writes`]).
    pub fn writes(self) -> bool {
        self.assign
    }

    /// Whether "Publicar" and "Publicar turno" are offered.
    pub fn publishes(self) -> bool {
        self.publish
    }

    /// Whether the assign panels read the repository to choose from.
    pub fn catalog(self) -> bool {
        self.catalog
    }

    /// Whether the repository is written from here: a shift from scratch,
    /// a shift's own fields, "Crear plantilla" and the repository's link.
    pub fn repository(self) -> bool {
        self.repository
    }

    /// Whether the drafts and the counters are shown.
    pub fn drafts(self) -> bool {
        self.team
    }
}

// ---------------------------------------------------------------------------
// Text of the grid (pure: the server and the browser render the same)
// ---------------------------------------------------------------------------

/// The page showing the week of `day`, without filters.
pub fn week_href(day: NaiveDate) -> String {
    grid_href(Period::Week, day, &Filters::default())
}

/// "07/12/2026 al 13/12/2026".
pub fn range_label(start: NaiveDate, end: NaiveDate) -> String {
    format!("{} al {}", start.format("%d/%m/%Y"), end.format("%d/%m/%Y"))
}

/// "Lun", "Mar", … for a column header.
fn weekday_short(day: NaiveDate) -> &'static str {
    match day.weekday() {
        Weekday::Mon => "Lun",
        Weekday::Tue => "Mar",
        Weekday::Wed => "Mié",
        Weekday::Thu => "Jue",
        Weekday::Fri => "Vie",
        Weekday::Sat => "Sáb",
        Weekday::Sun => "Dom",
    }
}

/// "L", "M", "M", "J", … for a column of the month.
fn weekday_letter(day: NaiveDate) -> &'static str {
    match day.weekday() {
        Weekday::Mon => "L",
        Weekday::Tue | Weekday::Wed => "M",
        Weekday::Thu => "J",
        Weekday::Fri => "V",
        Weekday::Sat => "S",
        Weekday::Sun => "D",
    }
}

/// "lunes", "martes", … inside a sentence.
fn weekday_long(day: NaiveDate) -> &'static str {
    match day.weekday() {
        Weekday::Mon => "lunes",
        Weekday::Tue => "martes",
        Weekday::Wed => "miércoles",
        Weekday::Thu => "jueves",
        Weekday::Fri => "viernes",
        Weekday::Sat => "sábado",
        Weekday::Sun => "domingo",
    }
}

/// "Lun, 07": the header of a day's column.
pub fn day_header(day: NaiveDate) -> String {
    format!("{}, {:02}", weekday_short(day), day.day())
}

/// "lunes 7": a day inside a sentence.
pub fn day_long(day: NaiveDate) -> String {
    format!("{} {}", weekday_long(day), day.day())
}

/// "24h", "00h", "07h 30m": the hours under a person's name.
pub fn hours_label(minutes: i64) -> String {
    let (hours, rest) = (minutes / 60, minutes % 60);
    if rest == 0 {
        format!("{hours:02}h")
    } else {
        format!("{hours:02}h {rest:02}m")
    }
}

/// The days from `start` to `end`, both included.
fn days_between(start: NaiveDate, end: NaiveDate) -> Vec<NaiveDate> {
    start.iter_days().take_while(|day| *day <= end).collect()
}

/// What a cell shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellKind {
    /// One shift or more.
    Shift,
    /// A rest day.
    Rest,
    /// Nothing left but a deletion waiting to be published (RR.HH. and
    /// leaders only).
    Removing,
    /// A company holiday with nothing scheduled.
    Holiday,
    /// Nothing.
    Empty,
}

impl CellKind {
    /// What `day` shows.
    pub fn of(day: &DaySchedule) -> Self {
        if !day.shifts.is_empty() {
            CellKind::Shift
        } else if day.rest {
            CellKind::Rest
        } else if !day.removed.is_empty() {
            CellKind::Removing
        } else if day.holiday.is_some() {
            CellKind::Holiday
        } else {
            CellKind::Empty
        }
    }

    /// Value of `data-kind`.
    pub fn slug(self) -> &'static str {
        match self {
            CellKind::Shift => "shift",
            CellKind::Rest => "rest",
            CellKind::Removing => "removing",
            CellKind::Holiday => "holiday",
            CellKind::Empty => "empty",
        }
    }
}

/// "Mañana + Tarde": the names of a day's shifts.
pub fn shift_names(day: &DaySchedule) -> String {
    day.shifts
        .iter()
        .map(|shift| shift.name.as_str())
        .collect::<Vec<_>>()
        .join(" + ")
}

/// "09:00 - 13:00 · 14:00 - 18:00" for the ranges of one shift (a split
/// shift); the shifts of a day are joined with " / ", as in
/// "09:00 - 13:00 · 14:00 - 18:00 / 22:00 - 06:00".
fn shift_times(day: &DaySchedule) -> String {
    day.shifts
        .iter()
        .map(|shift| shift.ranges.dashed())
        .collect::<Vec<_>>()
        .join(" / ")
}

/// The conflicts of a day, as one line.
pub fn conflict_text(day: &DaySchedule) -> String {
    day.conflicts
        .iter()
        .map(|conflict| conflict.label())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The accessible name of `person`'s cell: who, which day and what it
/// holds ("Ana Prueba, lunes 7: Mañana, 09:00 - 17:00").
pub fn cell_label(person: &str, day: &DaySchedule, drafts: bool) -> String {
    let what = match CellKind::of(day) {
        CellKind::Shift => day
            .shifts
            .iter()
            .map(|shift| format!("{}, {}", shift.name, shift.ranges.dashed()))
            .collect::<Vec<_>>()
            .join(" y "),
        CellKind::Rest => "día de descanso".to_owned(),
        CellKind::Removing => "se quita al publicar".to_owned(),
        CellKind::Holiday => format!("feriado ({})", day.holiday.as_deref().unwrap_or_default()),
        CellKind::Empty => "sin turno".to_owned(),
    };
    let mut label = format!("{person}, {}: {what}", day_long(day.date));
    if drafts && day.draft {
        label.push_str(", borrador");
    }
    if day.conflicts() {
        label.push_str(&format!(". Conflicto: {}", conflict_text(day)));
    }
    if CellKind::of(day) == CellKind::Empty {
        label.push_str(". Asignar");
    }
    label
}

/// Whether `person` matches the search `query`: their name or the name of a
/// shift of their week, ignoring case and the spaces around the query.
pub fn matches(person: &SchedulePerson, days: &[DaySchedule], query: &str) -> bool {
    let query = query.trim().to_lowercase();
    query.is_empty()
        || person.name.to_lowercase().contains(&query)
        || days
            .iter()
            .filter(|day| day.employee_id == person.id)
            .flat_map(|day| day.shifts.iter())
            .any(|shift| shift.name.to_lowercase().contains(&query))
}

/// The pending changes of a day ("Publicar turno", "Descartar"): every
/// draft rule and every pending removal, by the stored row's id.
pub fn pending_ids(day: &DaySchedule) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for id in day
        .rules
        .iter()
        .chain(day.removed.iter())
        .filter(|rule| rule.draft)
        .filter_map(DayRule::id)
    {
        let id = id.to_string();
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}

/// Whether `rule` is a manual entry of that one date.
fn single_entry(rule: &DayRule) -> Option<String> {
    match rule.origin {
        RuleOrigin::Entry {
            id,
            frequency: Frequency::Once,
            ..
        } => Some(id.to_string()),
        _ => None,
    }
}

/// What "Eliminar" does to a day: the manual entries of that date are
/// deleted (`delete_shift_entry`); a day that comes from a repetition, a
/// pattern or a row of the old grid is cleared instead
/// (`clear_scheduled_day`), so only that date goes and the rest of the rule
/// stays.
pub fn removal(day: &DaySchedule) -> Act {
    let single: Vec<String> = day.rules.iter().filter_map(single_entry).collect();
    if !single.is_empty() && single.len() == day.rules.len() {
        Act::Remove {
            deletes: single,
            clear: None,
        }
    } else {
        Act::Remove {
            deletes: Vec::new(),
            clear: Some(DayClearInput {
                employee_ids: vec![day.employee_id.to_string()],
                date: day.date.format("%Y-%m-%d").to_string(),
            }),
        }
    }
}

/// Whether a day's rule repeats (the cell shows the repeat icon).
fn repeats(day: &DaySchedule) -> bool {
    day.rules.iter().any(|rule| match rule.origin {
        RuleOrigin::Entry { frequency, .. } => frequency != Frequency::Once,
        RuleOrigin::Pattern { repeat, .. } => repeat,
        RuleOrigin::Legacy => false,
    })
}

// ---------------------------------------------------------------------------
// The page's state and its actions
// ---------------------------------------------------------------------------

/// One person's day: what a cell, its menu and its panels act on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellKey {
    pub employee: Uuid,
    pub date: NaiveDate,
}

/// The side panel that is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Closed,
    /// "Asignar" of an empty cell: a shift, a rest day or a pattern.
    Assign(CellKey),
    /// "Asignar turno": the repository or a shift from scratch.
    Shift,
    /// "Asignar plantilla".
    Pattern,
    /// "Asignar día de descanso".
    Rest,
    /// "Detalle del turno" of a filled cell.
    Detail(CellKey),
    /// "Editar turno" of a filled cell.
    Edit(CellKey),
    /// "Filtrar por".
    Filters,
    /// "Duplicar planificación": the destination.
    Duplicate,
}

/// What the inline confirmation is about to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Confirm {
    /// "Publicar (n)".
    PublishAll,
    /// "Eliminar" of a cell.
    Remove(CellKey),
    /// "Duplicar planificación", once its preview counted the days.
    Duplicate,
}

/// What an edit changes beside the shift's own fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditDetails {
    /// A manual entry: its date, its repetition and its holidays.
    Entry(ShiftEntryDetails),
    /// A pattern assignment: its repetition and its holidays.
    Pattern(PatternAssignmentDetails),
}

/// A write the page sends to the server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    /// Every pending change of the company.
    PublishAll,
    /// The pending changes of one day ("Publicar turno").
    Publish(Vec<String>),
    /// The pending changes of one day, thrown away.
    Discard(Vec<String>),
    /// "Eliminar": the entries of that date, or the day cleared.
    Remove {
        deletes: Vec<String>,
        clear: Option<DayClearInput>,
    },
    /// "Asignar día de descanso".
    Rest(RestDayInput),
    /// "Asignar turno": one shift, from the repository or from scratch.
    AssignShift(ShiftEntryInput),
    /// "Asignar plantilla".
    AssignPattern(PatternAssignmentInput),
    /// "Pegar": the copied day onto one cell or the chosen ones.
    Paste(PasteInput),
    /// "Duplicar planificación".
    Duplicate(DuplicateInput),
    /// "Editar turno": the shift's own fields when they changed, and the
    /// rule of the day when it changed. Only what changed is written, so an
    /// edit of the shift's name never leaves a spurious draft behind, and
    /// both are saved in one server call: all of it or none.
    Edit {
        /// The entry or pattern assignment edited.
        id: String,
        /// The repository shift, with its new fields, when they changed:
        /// every assignment of it reads them at once (11/12).
        shift: Option<(String, super::types::ShiftInput)>,
        details: Option<EditDetails>,
    },
}

impl Act {
    /// The toast of a success: its title and help line.
    pub fn done(&self) -> (&'static str, Option<&'static str>) {
        match self {
            Act::PublishAll => (
                "Publicaste los cambios",
                Some("Cada colaborador ya ve sus turnos."),
            ),
            Act::Publish(_) => ("Publicaste el turno", Some("El colaborador ya lo ve.")),
            Act::Discard(_) => ("Descartaste el cambio", None),
            Act::Remove { .. } => ("Quitaste el turno del día", None),
            Act::Rest(_) => (
                "Asignaste el día de descanso",
                Some("Queda en borrador hasta que publiques."),
            ),
            Act::AssignShift(_) => (
                "Asignaste el turno",
                Some("Queda en borrador hasta que lo publiques."),
            ),
            Act::Paste(_) => (
                "Pegaste el día",
                Some("Queda en borrador hasta que lo publiques."),
            ),
            Act::Duplicate(_) => (
                "Duplicaste la planificación",
                Some("Queda en borrador hasta que la publiques."),
            ),
            Act::AssignPattern(_) => (
                "Asignaste la plantilla",
                Some("Queda en borrador hasta que la publiques."),
            ),
            // The shift's own fields reach its people at once (11/12); the
            // rule of the day is a draft like any other change.
            Act::Edit { shift, details, .. } => (
                "Guardaste el turno",
                Some(match (shift.is_some(), details.is_some()) {
                    (true, true) => {
                        "Lo que editaste del turno ya lo ven las personas que lo tienen \
                         asignado; el cambio del día queda en borrador hasta que lo publiques."
                    }
                    (false, true) => "El cambio del día queda en borrador hasta que lo publiques.",
                    _ => "Lo que editaste del turno ya lo ven las personas que lo tienen asignado.",
                }),
            ),
        }
    }

    /// Sends it, one server fn after the other.
    async fn send(self) -> Result<(), ServerFnError> {
        match self {
            Act::PublishAll => publish_schedule().await.map(|_| ()),
            Act::Publish(ids) => {
                for id in ids {
                    publish_schedule_change(id).await?;
                }
                Ok(())
            }
            Act::Discard(ids) => {
                for id in ids {
                    discard_schedule_change(id).await?;
                }
                Ok(())
            }
            Act::Remove { deletes, clear } => {
                for id in deletes {
                    delete_shift_entry(id).await?;
                }
                if let Some(clear) = clear {
                    clear_scheduled_day(clear).await?;
                }
                Ok(())
            }
            Act::Rest(input) => assign_rest_day(input).await.map(|_| ()),
            Act::AssignShift(input) => assign_shift_entries(input).await.map(|_| ()),
            Act::AssignPattern(input) => assign_pattern(input).await.map(|_| ()),
            Act::Paste(input) => paste_schedule(input).await.map(|_| ()),
            Act::Duplicate(input) => duplicate_schedule(input).await.map(|_| ()),
            Act::Edit { id, shift, details } => {
                let (shift_id, shift) = match shift {
                    Some((shift_id, input)) => (shift_id, Some(input)),
                    None => (String::new(), None),
                };
                let (entry, pattern) = match details {
                    Some(EditDetails::Entry(details)) => (Some(details), None),
                    Some(EditDetails::Pattern(details)) => (None, Some(details)),
                    None => (None, None),
                };
                save_schedule_edit(ScheduleEdit {
                    id,
                    shift_id,
                    shift,
                    entry,
                    pattern,
                })
                .await
            }
        }
    }
}

/// The page's state: it lives above the resource, so a refresh keeps it.
#[derive(Clone, Copy)]
pub struct GridState {
    /// Bumped after every change: the week is read again.
    pub refresh: RwSignal<u64>,
    /// The search by person or shift.
    pub query: RwSignal<String>,
    pub panel: RwSignal<Panel>,
    pub confirm: RwSignal<Option<Confirm>>,
    /// An action is on its way.
    pub busy: RwSignal<bool>,
    /// The error of the last action.
    pub notice: RwSignal<Option<String>>,
    /// Bumped by every action: only the latest one's answer is used.
    pub generation: RwSignal<u64>,
    /// The grid fills the screen.
    pub fullscreen: RwSignal<bool>,
    pub toasts: Toasts,
    /// The fields of "Asignar día de descanso".
    pub rest: RestForm,
    /// The fields of "Asignar turno".
    pub shift: ShiftForm,
    /// The fields of "Asignar plantilla".
    pub pattern: PatternForm,
    /// The fields of "Editar turno".
    pub edit: EditForm,
    /// The fields of "Filtrar por".
    pub filters: FilterForm,
    /// The day "Copiar" took: the server reads it again when it is pasted.
    pub clipboard: RwSignal<Option<CellKey>>,
    /// The cells "Seleccionar todo" chose, where "Pegar" goes.
    pub selected: RwSignal<Vec<CellKey>>,
    /// "Duplicar planificación": its destination and its preview.
    pub duplicate: DuplicateForm,
}

impl GridState {
    pub fn new() -> Self {
        Self {
            refresh: RwSignal::new(0),
            query: RwSignal::new(String::new()),
            panel: RwSignal::new(Panel::Closed),
            confirm: RwSignal::new(None),
            busy: RwSignal::new(false),
            notice: RwSignal::new(None),
            generation: RwSignal::new(0),
            fullscreen: RwSignal::new(false),
            toasts: Toasts::new(),
            rest: RestForm::new(),
            shift: ShiftForm::new(),
            pattern: PatternForm::new(),
            edit: EditForm::new(),
            filters: FilterForm::new(),
            clipboard: RwSignal::new(None),
            selected: RwSignal::new(Vec::new()),
            duplicate: DuplicateForm::new(),
        }
    }

    /// "Copiar": `key`'s day is what "Pegar" pastes from now on.
    pub fn copy(self, key: CellKey) {
        self.clipboard.set(Some(key));
        self.toasts.push(
            "Copiaste el día",
            Some("Pegalo desde el menú de otro día o en los días que elijas.".to_owned()),
        );
    }

    /// "Seleccionar todo": every cell on screen.
    pub fn select_all(self, cells: Vec<CellKey>) {
        self.selected.set(cells);
    }

    /// "Limpiar selección".
    pub fn clear_selection(self) {
        self.selected.set(Vec::new());
    }

    /// The paste of the copied day onto `targets`; `None` while nothing is
    /// copied or there is nowhere to paste.
    pub fn paste_act(self, targets: Vec<CellKey>) -> Option<Act> {
        let source = self.clipboard.get_untracked()?;
        if targets.is_empty() {
            return None;
        }
        let cell = |key: CellKey| CellRef {
            employee_id: key.employee.to_string(),
            date: key.date.format("%Y-%m-%d").to_string(),
        };
        Some(Act::Paste(PasteInput {
            source: cell(source),
            targets: targets.into_iter().map(cell).collect(),
        }))
    }

    /// Pastes the copied day onto the chosen cells, and chooses none again.
    pub fn paste_selection(self) {
        if let Some(act) = self.paste_act(self.selected.get_untracked()) {
            self.clear_selection();
            self.run(act);
        }
    }

    /// Opens "Duplicar planificación" for `people` and the `period` of
    /// `start`.
    pub fn open_duplicate(self, people: Vec<Uuid>, period: Period, start: NaiveDate) {
        self.duplicate.reset(people, period, start);
        self.open(Panel::Duplicate);
    }

    /// Asks the server how many days `input` changes; the answer opens the
    /// confirmation that says it. Dropped when the page is gone or a newer
    /// action started.
    pub fn preview(self, input: DuplicateInput) {
        if self.busy.get_untracked() {
            return;
        }
        self.generation.update(|n| *n += 1);
        let generation = self.generation.get_untracked();
        self.notice.set(None);
        self.busy.set(true);
        leptos::task::spawn_local(async move {
            let result = preview_duplicate(input.clone()).await;
            if self.generation.try_get_untracked() != Some(generation) {
                return;
            }
            self.busy.set(false);
            match result {
                Ok(count) => {
                    self.duplicate.preview.set(Some((input, count)));
                    self.panel.set(Panel::Closed);
                    self.confirm.set(Some(Confirm::Duplicate));
                }
                Err(err) => self.notice.set(Some(error_text(&err))),
            }
        });
    }

    /// Opens `panel`, with no error from before.
    pub fn open(self, panel: Panel) {
        self.notice.set(None);
        self.confirm.set(None);
        self.panel.set(panel);
    }

    /// Closes the side panel.
    pub fn close(self) {
        self.notice.set(None);
        self.panel.set(Panel::Closed);
    }

    /// Opens "Asignar día de descanso" for `people` on `date`.
    pub fn open_rest(self, people: Vec<Uuid>, date: NaiveDate) {
        self.rest.reset(people, date);
        self.open(Panel::Rest);
    }

    /// Opens "Asignar turno" for `people` on `date`.
    pub fn open_shift(self, people: Vec<Uuid>, date: NaiveDate) {
        self.shift.reset(people, date);
        self.open(Panel::Shift);
    }

    /// Opens "Asignar plantilla" for `people` from `date`.
    pub fn open_pattern(self, people: Vec<Uuid>, date: NaiveDate) {
        self.pattern.reset(people, date);
        self.open(Panel::Pattern);
    }

    /// Opens "Filtrar por" with the filters that are on.
    pub fn open_filters(self, filters: &Filters) {
        self.filters.reset(filters);
        self.open(Panel::Filters);
    }

    /// Opens "Editar turno" of `day`'s one editable rule.
    pub fn open_edit(self, day: &DaySchedule) {
        self.edit.reset(day);
        self.open(Panel::Edit(CellKey {
            employee: day.employee_id,
            date: day.date,
        }));
    }

    /// Sends `act`. Success closes the panel and the confirmation, reads
    /// the week again and says what happened; a failure shows its message.
    /// The answer is dropped when the page is gone or a newer action
    /// started.
    pub fn run(self, act: Act) {
        if self.busy.get_untracked() {
            return;
        }
        self.generation.update(|n| *n += 1);
        let generation = self.generation.get_untracked();
        self.notice.set(None);
        self.busy.set(true);
        leptos::task::spawn_local(async move {
            let (title, help) = act.done();
            let result = act.send().await;
            // Disposed (another page) or replaced by a newer action: the
            // state is not this answer's any more.
            if self.generation.try_get_untracked() != Some(generation) {
                return;
            }
            self.settle(result, title, help);
        });
    }

    /// What the page does with the answer of an action. The week is read
    /// again either way: an action sends one server call after another, so
    /// some of them may have applied before another failed, and the grid
    /// must never keep showing what the server no longer holds.
    fn settle(
        self,
        result: Result<(), ServerFnError>,
        title: &'static str,
        help: Option<&'static str>,
    ) {
        self.busy.set(false);
        self.refresh.update(|n| *n += 1);
        match result {
            Ok(()) => {
                self.panel.set(Panel::Closed);
                self.confirm.set(None);
                self.toasts.push(title, help.map(str::to_owned));
            }
            Err(err) => self.notice.set(Some(error_text(&err))),
        }
    }
}

impl Default for GridState {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// The page
// ---------------------------------------------------------------------------

/// `/panel/turnos`: the week or the month of shifts for every profile.
#[component]
pub fn TurnosPage() -> impl IntoView {
    let query = use_query_map();
    let period = Memo::new(move |_| query.with(period_of));
    let filters = Memo::new(move |_| query.with(Filters::from_query));
    let state = GridState::new();
    // What the user may do here, as their shell brought it.
    let viewer = Viewer::of(&crate::permissions::held());
    // A resource: the server streams the period with the HTML, so the
    // browser hydrates what it received. The filters are not part of its
    // key: they narrow what was already read.
    let data = Resource::new(
        move || (state.refresh.get(), period.get()),
        |(_, (period, raw))| async move {
            let range = match period {
                Period::Week => schedule_week(raw).await,
                Period::Month => schedule_month(raw).await,
            };
            (period, range)
        },
    );
    view! {
        <div data-turnos="pagina" class="pb-6">
            <Transition fallback=|| view! {
                <PageHeader title=TITLE/>
                <Skeleton kind=SkeletonKind::Table rows=6/>
            }>
                {move || Suspend::new(async move {
                    let (period, range) = data.await;
                    match range {
                        Ok(range) => {
                            view! { <ScheduleGrid viewer period range filters state/> }.into_any()
                        }
                        Err(err) => view! {
                            <PageHeader title=TITLE/>
                            <p role="alert" class="rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                                {error_text(&err)}
                            </p>
                        }
                        .into_any(),
                    }
                })}
            </Transition>
            <ToastRegion toasts=state.toasts/>
        </div>
    }
}

/// The header, the toolbar, the grid and the side panels of one week or
/// one month.
#[component]
fn ScheduleGrid(
    viewer: Viewer,
    period: Period,
    range: ScheduleRange,
    /// The filters of the URL.
    filters: Memo<Filters>,
    state: GridState,
) -> impl IntoView {
    let dates = days_between(range.start, range.end);
    let columns = dates.len() + 1;
    let (start, end) = (range.start, range.end);
    let (drafts, conflicts) = (range.drafts, range.conflicts);
    let compact = period == Period::Month;
    let range = StoredValue::new(range);
    let section_class = move || {
        if state.fullscreen.get() {
            "fixed inset-0 z-40 overflow-auto bg-canvas p-6"
        } else {
            "block"
        }
    };
    // "Conflictos (n)" switches the conflict filter on and off.
    let conflict_button = move || {
        viewer.drafts().then(|| {
            let current = filters.get();
            let on = current.conflicts;
            view! {
                <Button
                    variant=ButtonVariant::Outline
                    href=grid_href(period, start, &current.toggled_conflicts())
                    disabled=conflicts == 0 && !on
                    attr:data-turnos="conflictos"
                    attr:aria-current=on.then_some("true")
                    class=if on { "border-brand-600 bg-brand-50 text-brand-700" } else { "" }
                >
                    {format!("Conflictos ({conflicts})")}
                </Button>
            }
        })
    };
    let header = view! {
        <PageHeader title=TITLE>
            <PageActions slot>
                {(viewer.drafts() && drafts > 0).then(|| view! {
                    <span
                        data-turnos="borrador"
                        title="Lo que asignes o edites queda en borrador hasta que lo publiques."
                        class="inline-flex h-8 items-center gap-1.5 rounded-pill border border-line-strong bg-surface px-3 text-sm font-medium text-ink-muted"
                    >
                        <Icon name=IconName::Pencil size=16/>
                        "Borrador"
                    </span>
                })}
                {conflict_button}
                {viewer.publishes().then(|| view! {
                    <Button
                        attr:data-turnos="publicar"
                        disabled=drafts == 0
                        on:click=move |_| state.confirm.set(Some(Confirm::PublishAll))
                    >
                        {format!("Publicar ({drafts})")}
                    </Button>
                })}
            </PageActions>
        </PageHeader>
    };
    // The repository the assign panels offer: the company's shifts and
    // patterns, read only while one of those panels is open and only by
    // who assigns and may read it (`turnos.ver_catalogo`).
    let writes = viewer.writes() && viewer.catalog();
    let catalog = Resource::new(
        move || {
            (
                state.refresh.get(),
                matches!(state.panel.get(), Panel::Shift | Panel::Pattern),
            )
        },
        move |(_, wanted)| async move {
            if !wanted || !writes {
                return Ok(Catalog::default());
            }
            let shifts = admin_shift_templates().await?;
            let patterns = admin_shift_patterns().await?;
            Ok(Catalog { shifts, patterns })
        },
    );
    // The rows the filters and the search keep. A collaborator sees only
    // their own row, which nothing filters away.
    let shown = move || {
        let query = state.query.get();
        let filters = if viewer.drafts() {
            filters.get()
        } else {
            Filters::default()
        };
        range.with_value(|range| {
            range
                .people
                .iter()
                .filter(|person| filters.keeps(person, &range.days))
                .filter(|person| matches(person, &range.days, &query))
                .cloned()
                .collect::<Vec<SchedulePerson>>()
        })
    };
    let rows = move || {
        let shown = shown();
        range.with_value(|range| {
            if shown.is_empty() {
                let query = state.query.get();
                let text = if range.people.is_empty() {
                    "No hay colaboradores para mostrar.".to_owned()
                } else if !query.trim().is_empty() {
                    format!("Nadie coincide con «{}».", query.trim())
                } else {
                    "Nadie coincide con los filtros.".to_owned()
                };
                return view! {
                    <tr>
                        <td colspan=columns class="px-6 py-8 text-center text-sm text-ink-muted">{text}</td>
                    </tr>
                }
                .into_any();
            }
            shown
                .into_iter()
                .map(|person| {
                    let days: Vec<DaySchedule> = range
                        .days
                        .iter()
                        .filter(|day| day.employee_id == person.id)
                        .cloned()
                        .collect();
                    let minutes = range.minutes_of(person.id);
                    // One's own row is read-only.
                    let viewer = if range.own == Some(person.id) {
                        viewer.read_only()
                    } else {
                        viewer
                    };
                    view! { <PersonRow viewer person days minutes compact state/> }
                })
                .collect_view()
                .into_any()
        })
    };
    let people = Signal::derive(move || {
        shown()
            .into_iter()
            .map(|person| person.id)
            .collect::<Vec<Uuid>>()
    });
    // The chosen cells, with what can be done with them.
    let selection = move || {
        let chosen = state.selected.with(Vec::len);
        (viewer.writes() && chosen > 0).then(|| {
            let what = if chosen == 1 {
                "1 día seleccionado".to_owned()
            } else {
                format!("{chosen} días seleccionados")
            };
            let busy = Signal::derive(move || state.busy.get());
            let nothing_copied = Signal::derive(move || state.clipboard.with(Option::is_none));
            view! {
                <div
                    data-turnos="seleccion"
                    role="region"
                    aria-label="Días seleccionados"
                    class="mx-6 mb-4 flex flex-wrap items-center gap-3 rounded-card bg-brand-50 px-4 py-3 text-sm font-semibold text-brand-700"
                >
                    <span aria-live="polite">{what}</span>
                    <span class="flex-1"></span>
                    <Button
                        size=ButtonSize::Sm
                        icon=IconName::Clipboard
                        disabled=Signal::derive(move || busy.get() || nothing_copied.get())
                        on:click=move |_| state.paste_selection()
                    >
                        "Pegar"
                    </Button>
                    <Button
                        variant=ButtonVariant::Text
                        size=ButtonSize::Sm
                        on:click=move |_| state.clear_selection()
                    >
                        "Limpiar selección"
                    </Button>
                </div>
            }
        })
    };
    let people_count = move || {
        let shown = shown().len();
        let total = range.with_value(|range| range.people.len());
        format!("Colaborador ({shown}/{total})")
    };
    let day_columns = dates
        .iter()
        .map(|_| {
            view! { <col class=if compact { "w-17" } else { "" }/> }
        })
        .collect_view();
    let day_headers = dates
        .iter()
        .map(|date| {
            let day = date.format("%Y-%m-%d").to_string();
            if compact {
                view! {
                    <th
                        scope="col"
                        data-day=day
                        class="h-22 border-b border-line px-1 pb-3 align-bottom text-center text-base font-semibold text-ink"
                    >
                        <span aria-hidden="true" class="flex flex-col leading-5">
                            <span>{weekday_letter(*date)}</span>
                            <span class="tabular-nums">{format!("{:02}", date.day())}</span>
                        </span>
                        <span class="sr-only">{day_long(*date)}</span>
                    </th>
                }
                .into_any()
            } else {
                view! {
                    <th
                        scope="col"
                        data-day=day
                        class="h-18 border-b border-line px-1 text-center text-base font-semibold whitespace-nowrap text-ink"
                    >
                        {day_header(*date)}
                    </th>
                }
                .into_any()
            }
        })
        .collect_view();
    let table_class = if compact {
        "w-max min-w-full table-fixed border-collapse text-left"
    } else {
        "w-full min-w-200 table-fixed border-collapse text-left"
    };
    view! {
        <section data-turnos="grilla" aria-label="Planificación" class=section_class>
            {header}
            {move || (state.panel.get() == Panel::Closed)
                .then(|| state.notice.get())
                .flatten()
                .map(|text| view! {
                    <p role="alert" class="mb-4 rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                        {text}
                    </p>
                })}
            <Confirmation range state/>
            <div class="rounded-card border border-line bg-surface shadow-card">
                <Toolbar viewer period start end filters people state/>
                {selection}
                <div class="px-6 pb-4">
                    <SearchInput
                        value=state.query
                        label="Buscar colaborador o turno"
                        placeholder="Buscar colaborador o turno…"
                    />
                </div>
                <div class="overflow-x-auto border-t border-line xl:overflow-visible">
                    <table class=table_class>
                        <colgroup>
                            <col class="w-60"/>
                            {day_columns}
                        </colgroup>
                        <thead>
                            <tr class="bg-surface-muted">
                                <th
                                    scope="col"
                                    class="sticky left-0 z-10 h-18 border-r-3 border-line-strong bg-surface-muted px-6 text-base font-semibold text-ink"
                                >
                                    {people_count}
                                </th>
                                {day_headers}
                            </tr>
                        </thead>
                        <tbody>{rows}</tbody>
                    </table>
                </div>
            </div>
        </section>
        <AssignPanel viewer range state/>
        <ShiftPanel viewer range state catalog/>
        <PatternPanel viewer range state catalog/>
        <RestPanel range state/>
        <DetailPanel viewer range state/>
        <EditPanel viewer range state/>
        {viewer.drafts().then(|| view! { <FilterPanel range state period anchor=start/> })}
        {viewer.writes().then(|| view! { <DuplicatePanel state/> })}
    }
}

/// The filter, the view, the period with its arrows, the "+" menu, the
/// repository and full screen.
#[component]
fn Toolbar(
    viewer: Viewer,
    period: Period,
    start: NaiveDate,
    end: NaiveDate,
    filters: Memo<Filters>,
    /// The people on screen (filters and search applied), in order.
    people: Signal<Vec<Uuid>>,
    state: GridState,
) -> impl IntoView {
    let (previous, next) = match period {
        Period::Week => (
            start.checked_sub_days(Days::new(7)).unwrap_or(start),
            start.checked_add_days(Days::new(7)).unwrap_or(start),
        ),
        Period::Month => (
            start.checked_sub_months(Months::new(1)).unwrap_or(start),
            start.checked_add_months(Months::new(1)).unwrap_or(start),
        ),
    };
    let (what, label) = match period {
        Period::Week => ("semana", range_label(start, end)),
        Period::Month => ("mes", crate::ui::calendar::month_title(start)),
    };
    let (previous_label, next_label) = match period {
        Period::Week => ("Semana anterior", "Semana siguiente"),
        Period::Month => ("Mes anterior", "Mes siguiente"),
    };
    // Only who sees more than themselves filters.
    let filter = viewer.drafts().then(|| {
        let count = move || filters.with(Filters::count);
        let label = move || match count() {
            0 => "Filtrar".to_owned(),
            1 => "Filtrar, 1 filtro activo".to_owned(),
            n => format!("Filtrar, {n} filtros activos"),
        };
        view! {
            <span class="relative inline-flex">
                <button
                    type="button"
                    data-turnos="filtrar"
                    aria-haspopup="dialog"
                    aria-label=label
                    title=label
                    class="inline-flex size-10 items-center justify-center rounded-control border border-line-strong bg-surface text-ink transition-colors hover:bg-surface-muted focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600"
                    on:click=move |_| state.open_filters(&filters.get_untracked())
                >
                    <Icon name=IconName::Funnel size=20/>
                </button>
                {move || (count() > 0).then(|| view! {
                    <span
                        aria-hidden="true"
                        class="absolute -top-1.5 -right-1.5 inline-flex min-w-5 justify-center rounded-pill bg-brand-600 px-1.5 text-xs font-semibold tabular-nums text-on-brand"
                    >
                        {count()}
                    </span>
                })}
            </span>
        }
    });
    let navigate = use_navigate();
    let switch = Callback::new(move |key: String| {
        let target = if key == "mensual" {
            Period::Month
        } else {
            Period::Week
        };
        if target != period {
            navigate(
                &grid_href(target, start, &filters.get_untracked()),
                NavigateOptions {
                    scroll: false,
                    ..Default::default()
                },
            );
        }
    });
    let views = vec![
        MenuItem::new("semanal", Period::Week.label()),
        MenuItem::new("mensual", Period::Month.label()),
    ];
    let assign = viewer.writes().then(|| {
        let items = assign_items(viewer);
        let on_select = Callback::new(move |key: String| match key.as_str() {
            "turno" => state.open_shift(Vec::new(), start),
            "descanso" => state.open_rest(Vec::new(), start),
            "plantilla" => state.open_pattern(Vec::new(), start),
            _ => {}
        });
        view! {
            <MenuButton
                items
                on_select
                label="Asignar"
                id="turnos-asignar"
                class=TOOLBAR_ICON
            >
                <Icon name=IconName::CirclePlus size=20/>
            </MenuButton>
        }
    });
    // "Más acciones": paste on the chosen cells, choose every cell on
    // screen, duplicate the period on screen.
    let batch = viewer.writes().then(|| {
        let dates = days_between(start, end);
        let on_select = Callback::new(move |key: String| match key.as_str() {
            "pegar" => state.paste_selection(),
            "seleccionar" => {
                let cells = people
                    .get_untracked()
                    .into_iter()
                    .flat_map(|employee| {
                        dates.iter().map(move |date| CellKey {
                            employee,
                            date: *date,
                        })
                    })
                    .collect();
                state.select_all(cells);
            }
            "duplicar" => state.open_duplicate(people.get_untracked(), period, start),
            _ => {}
        });
        move || {
            let items = batch_menu(
                state.clipboard.with(Option::is_some),
                state.selected.with(Vec::len),
            );
            view! {
                <MenuButton
                    items
                    on_select
                    label="Más acciones"
                    id="turnos-lote"
                    class=TOOLBAR_ICON
                >
                    <Icon name=IconName::Ellipsis size=20/>
                </MenuButton>
            }
        }
    });
    let repository = viewer.repository().then(|| {
        view! {
            <Button variant=ButtonVariant::Outline icon=IconName::Calendar href=ADMIN_SHIFTS_ROUTE>
                "Repositorio de turnos"
            </Button>
        }
    });
    view! {
        <div class="flex flex-wrap items-center gap-2 px-6 pt-6 pb-4">
            {filter}
            <div data-turnos="vista" class="contents">
                <MenuButton
                    items=views
                    on_select=switch
                    label=format!("Vista: {}", period.label())
                    id="turnos-vista"
                    class="inline-flex h-10 items-center gap-2 rounded-control border border-line-strong bg-surface px-4 text-sm font-semibold text-ink transition-colors hover:bg-surface-muted focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600"
                >
                    {period.label()}
                    <Icon name=IconName::ChevronDown size=16/>
                </MenuButton>
            </div>
            <div
                role="group"
                aria-label=format!("Cambiar de {what}")
                class="flex h-10 items-center gap-2 rounded-control border border-line-strong bg-surface md:ml-4"
            >
                {move || {
                    let filters = filters.get();
                    view! {
                        <IconButton
                            icon=IconName::ChevronLeft
                            label=previous_label
                            variant=ButtonVariant::Text
                            href=grid_href(period, previous, &filters)
                        />
                    }
                }}
                <span data-turnos="rango" aria-live="polite" class="text-base tabular-nums text-ink">
                    {label}
                </span>
                {move || {
                    let filters = filters.get();
                    view! {
                        <IconButton
                            icon=IconName::ChevronRight
                            label=next_label
                            variant=ButtonVariant::Text
                            href=grid_href(period, next, &filters)
                        />
                    }
                }}
            </div>
            <span class="flex-1"></span>
            {assign}
            {batch}
            {repository}
            <IconButton
                icon=IconName::Maximize
                label="Pantalla completa"
                variant=ButtonVariant::Text
                attr:aria-pressed=move || if state.fullscreen.get() { "true" } else { "false" }
                on:click=move |_| state.fullscreen.update(|on| *on = !*on)
            />
        </div>
    }
}

/// The "Asignar" menu: a shift and a pattern come from the repository
/// (`turnos.ver_catalogo`), a rest day does not.
pub(crate) fn assign_items(viewer: Viewer) -> Vec<MenuItem> {
    let mut items = Vec::new();
    if viewer.catalog() {
        items.push(MenuItem::new("turno", "Asignar turno").with_icon(IconName::CalendarDays));
    }
    items.push(MenuItem::new("descanso", "Asignar descanso").with_icon(IconName::Bed));
    if viewer.catalog() {
        items.push(MenuItem::new("plantilla", "Asignar plantilla").with_icon(IconName::LayoutList));
    }
    items
}

/// Classes of an icon-only control of the toolbar.
const TOOLBAR_ICON: &str = "inline-flex size-10 items-center justify-center rounded-control border border-line-strong bg-surface text-ink transition-colors hover:bg-surface-muted focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600";

/// One person: their name and hours, and a cell per day.
#[component]
fn PersonRow(
    viewer: Viewer,
    person: SchedulePerson,
    days: Vec<DaySchedule>,
    minutes: i64,
    /// The month's narrow cells.
    compact: bool,
    state: GridState,
) -> impl IntoView {
    let cells = days
        .into_iter()
        .map(|day| view! { <DayCell viewer name=person.name.clone() day compact state/> })
        .collect_view();
    let height = if compact { "h-21" } else { "h-19" };
    view! {
        <tr>
            <th
                scope="row"
                data-person=person.id.to_string()
                class=format!("sticky left-0 z-10 {height} border-r-3 border-b border-line border-r-line-strong bg-surface px-6 text-left font-normal")
            >
                <div class="flex items-center gap-3">
                    <Avatar name=person.name.clone() size=AvatarSize::Sm decorative=true/>
                    <span class="flex min-w-0 flex-col">
                        <span class="truncate text-sm font-semibold text-ink">{person.name.clone()}</span>
                        <span class="text-xs text-ink-muted">
                            {format!("Horas programadas: {}", hours_label(minutes))}
                        </span>
                    </span>
                </div>
            </th>
            {cells}
        </tr>
    }
}

/// Classes of a filled cell's face: the shift's colour, dashed while it is
/// a draft; the month's are narrower and centred.
fn face_class(kind: CellKind, day: &DaySchedule, draft: bool, compact: bool) -> String {
    let line = if draft {
        "border-dashed"
    } else {
        "border-solid"
    };
    match kind {
        CellKind::Shift => {
            let color = day
                .shifts
                .first()
                .map(|shift| color_of(&shift.color))
                .unwrap_or_else(|| color_of(""));
            let layout = if compact {
                "items-center px-0.5 text-center font-medium tabular-nums"
            } else {
                "px-2 text-left font-semibold"
            };
            format!(
                "flex h-13 w-full min-w-0 flex-col justify-center gap-0.5 rounded-control border {line} text-xs {layout} {} {}",
                color.border, color.cell
            )
        }
        CellKind::Rest => format!(
            "flex h-13 w-full items-center justify-center rounded-control border {line} border-line-strong bg-surface text-ink"
        ),
        CellKind::Removing => "flex h-13 w-full items-center justify-center rounded-control border border-dashed border-line-strong bg-surface px-1 text-center text-xs text-ink-muted".to_owned(),
        CellKind::Holiday => "flex h-13 w-full items-center justify-center rounded-control border border-dashed border-line-strong bg-surface-muted px-2 text-center text-xs text-ink".to_owned(),
        CellKind::Empty => "flex h-13 w-full items-center justify-center rounded-control px-2".to_owned(),
    }
}

/// The earliest start and the latest end of a day's shifts, as the month's
/// narrow cell shows them ("09:00", "18:00"); a range that ends the next
/// day ends after every other one. The order of the shifts does not matter.
pub fn compact_times(day: &DaySchedule) -> Option<(String, String)> {
    let ranges = || day.shifts.iter().flat_map(|shift| shift.ranges.0.iter());
    let start = ranges().map(|range| range.start).min()?;
    let end = ranges()
        .max_by_key(|range| (range.end <= range.start, range.end))?
        .end;
    Some((
        start.format("%H:%M").to_string(),
        end.format("%H:%M").to_string(),
    ))
}

/// What a filled cell shows inside its face.
fn face(kind: CellKind, day: &DaySchedule, compact: bool) -> AnyView {
    let conflict = || {
        day.conflicts().then(|| {
            let text = conflict_text(day);
            view! {
                <Icon name=IconName::TriangleAlert size=14 class="shrink-0 text-danger-fg"/>
                <span class="sr-only">{text}</span>
            }
        })
    };
    match kind {
        CellKind::Shift if compact => {
            let (from, to) = compact_times(day).unwrap_or_default();
            view! {
                {conflict()}
                <span>{from}</span>
                <span>{to}</span>
            }
            .into_any()
        }
        CellKind::Shift => {
            let time_icon = if repeats(day) {
                IconName::Repeat
            } else {
                IconName::Clock
            };
            view! {
                <span class="flex min-w-0 items-center gap-1">
                    <Icon name=IconName::LayoutList size=14 class="shrink-0"/>
                    <span class="truncate">{shift_names(day)}</span>
                    {conflict()}
                </span>
                <span class="flex min-w-0 items-center gap-1 font-medium">
                    <Icon name=time_icon size=14 class="shrink-0"/>
                    <span class="truncate tabular-nums">{shift_times(day)}</span>
                </span>
            }
            .into_any()
        }
        CellKind::Rest => view! { <Icon name=IconName::Bed size=20/> }.into_any(),
        CellKind::Removing if compact => view! { <span>"Se quita"</span> }.into_any(),
        CellKind::Removing => view! { <span>"Se quita al publicar"</span> }.into_any(),
        CellKind::Holiday => view! { <span>"Feriado"</span> }.into_any(),
        CellKind::Empty => ().into_any(),
    }
}

/// The menu of a filled cell (who writes): ver detalle, editar its one shift,
/// publicar turno while something is pending, and eliminar while something
/// is scheduled.
fn cell_menu(viewer: Viewer, day: &DaySchedule, can_paste: bool) -> Vec<MenuItem> {
    let mut items = vec![MenuItem::new("detalle", "Ver detalle").with_icon(IconName::Eye)];
    let writes = viewer.writes();
    if writes && super::grid_panels::editable_rule(day).is_some() {
        items.push(MenuItem::new("editar", "Editar").with_icon(IconName::Pencil));
    }
    if viewer.publishes() && !pending_ids(day).is_empty() {
        items.push(MenuItem::new("publicar", "Publicar turno").with_icon(IconName::CalendarCheck));
    }
    if writes && !day.is_empty() {
        items.push(MenuItem::new("copiar", "Copiar").with_icon(IconName::Copy));
    }
    if writes && can_paste {
        items.push(MenuItem::new("pegar", "Pegar").with_icon(IconName::Clipboard));
    }
    if writes && !day.rules.is_empty() {
        items.push(
            MenuItem::new("eliminar", "Eliminar")
                .with_icon(IconName::Trash)
                .danger(),
        );
    }
    items
}

/// The "Más acciones" menu of the toolbar (who writes): "Pegar" only with a
/// day copied and cells chosen.
fn batch_menu(copied: bool, chosen: usize) -> Vec<MenuItem> {
    let paste = MenuItem::new("pegar", "Pegar").with_icon(IconName::Clipboard);
    vec![
        if copied && chosen > 0 {
            paste
        } else {
            paste.disabled()
        },
        MenuItem::new("seleccionar", "Seleccionar todo").with_icon(IconName::SquareDashed),
        MenuItem::new("duplicar", "Duplicar planificación"),
    ]
}

/// What a cell's tooltip says: the holiday's name, or the conflict.
fn cell_title(kind: CellKind, day: &DaySchedule) -> Option<String> {
    if kind == CellKind::Holiday {
        day.holiday.clone()
    } else if day.conflicts() {
        Some(format!("Conflicto: {}", conflict_text(day)))
    } else {
        None
    }
}

/// One person's day.
#[component]
fn DayCell(
    viewer: Viewer,
    name: String,
    day: DaySchedule,
    /// The month's narrow cell.
    #[prop(optional)]
    compact: bool,
    state: GridState,
) -> impl IntoView {
    let kind = CellKind::of(&day);
    let key = CellKey {
        employee: day.employee_id,
        date: day.date,
    };
    let draft = viewer.drafts() && day.draft;
    let label = cell_label(&name, &day, viewer.drafts());
    let cell = format!("{}:{}", day.employee_id, day.date);
    let conflict = day.conflicts();
    let title = cell_title(kind, &day);
    let content = match kind {
        CellKind::Holiday => "Feriado".into_any(),
        CellKind::Empty if viewer.writes() => view! {
            <button
                type="button"
                aria-haspopup="dialog"
                aria-label=label
                class="block h-13 w-full rounded-control transition-colors hover:bg-surface-muted focus-visible:outline-2 focus-visible:outline-brand-600"
                on:click=move |_| state.open(Panel::Assign(key))
            ></button>
        }
        .into_any(),
        CellKind::Empty => ().into_any(),
        _ if viewer.writes() || viewer.publishes() => {
            let pending = pending_ids(&day);
            let editable = day.clone();
            let on_select = Callback::new(move |item: String| match item.as_str() {
                "detalle" => state.open(Panel::Detail(key)),
                "editar" => state.open_edit(&editable),
                "publicar" => state.run(Act::Publish(pending.clone())),
                "copiar" => state.copy(key),
                "pegar" => {
                    if let Some(act) = state.paste_act(vec![key]) {
                        state.run(act);
                    }
                }
                "eliminar" => {
                    state.notice.set(None);
                    state.confirm.set(Some(Confirm::Remove(key)));
                }
                _ => {}
            });
            // The menu offers "Pegar" once a day is copied.
            let day = day.clone();
            (move || {
                let can_paste = state.clipboard.with(Option::is_some);
                let inside = face(kind, &day, compact);
                view! {
                    <MenuButton
                        items=cell_menu(viewer, &day, can_paste)
                        on_select
                        label=label.clone()
                        id=format!("celda-{}-{}", day.employee_id, day.date)
                        wrapper_class="flex w-full"
                        class=face_class(kind, &day, draft, compact)
                    >
                        {inside}
                    </MenuButton>
                }
            })
            .into_any()
        }
        _ => view! {
            <div title=label class=face_class(kind, &day, draft, compact)>{face(kind, &day, compact)}</div>
        }
        .into_any(),
    };
    let height = if compact { "h-21 px-1" } else { "h-19 px-1.5" };
    let class = if kind == CellKind::Holiday {
        format!("{height} border-r border-b border-line bg-surface-muted text-center text-xs font-semibold text-ink")
    } else {
        format!("{height} border-r border-b border-line")
    };
    // A cell chosen by "Seleccionar todo" is marked until the paste.
    let selected = move || state.selected.with(|cells| cells.contains(&key));
    let class = move || {
        if selected() {
            format!("{class} outline-2 -outline-offset-2 outline-brand-600")
        } else {
            class.clone()
        }
    };
    view! {
        <td
            data-cell=cell
            data-kind=kind.slug()
            data-draft=draft.then_some("true")
            data-conflict=conflict.then_some("true")
            data-selected=move || selected().then_some("true")
            title=title
            class=class
        >
            {content}
        </td>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::turnos::schedule::{Conflict, EntryKind, ScheduleShift, Source};
    use crate::turnos::types::{ShiftRange, ShiftRanges};
    use chrono::NaiveTime;

    fn date(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
    }

    fn shift(name: &str, ranges: &[(&str, &str)]) -> ScheduleShift {
        ScheduleShift {
            id: Uuid::new_v4(),
            name: name.into(),
            color: "brand".into(),
            ranges: ShiftRanges(
                ranges
                    .iter()
                    .map(|(start, end)| ShiftRange {
                        start: NaiveTime::parse_from_str(start, "%H:%M").unwrap(),
                        end: NaiveTime::parse_from_str(end, "%H:%M").unwrap(),
                    })
                    .collect(),
            ),
            description: String::new(),
        }
    }

    fn rule(origin: RuleOrigin, draft: bool) -> DayRule {
        DayRule {
            origin,
            start: date("2026-12-07"),
            until: None,
            include_holidays: false,
            draft,
            shift: None,
        }
    }

    fn entry(frequency: Frequency) -> RuleOrigin {
        RuleOrigin::Entry {
            id: Uuid::new_v4(),
            kind: EntryKind::Shift,
            frequency,
        }
    }

    fn day(on: &str) -> DaySchedule {
        DaySchedule::new(Uuid::new_v4(), date(on))
    }

    #[test]
    fn the_week_reads_as_the_artboard() {
        assert_eq!(
            range_label(date("2026-12-07"), date("2026-12-13")),
            "07/12/2026 al 13/12/2026"
        );
        assert_eq!(day_header(date("2026-12-07")), "Lun, 07");
        assert_eq!(day_header(date("2026-12-09")), "Mié, 09");
        assert_eq!(day_header(date("2026-12-13")), "Dom, 13");
        assert_eq!(day_long(date("2026-12-09")), "miércoles 9");
        assert_eq!(
            week_href(date("2026-11-30")),
            "/panel/turnos?semana=2026-11-30"
        );
        assert_eq!(
            days_between(date("2026-12-28"), date("2027-01-03")).len(),
            7
        );
    }

    #[test]
    fn the_hours_of_a_person_have_two_digits() {
        assert_eq!(hours_label(0), "00h");
        assert_eq!(hours_label(8 * 60), "08h");
        assert_eq!(hours_label(40 * 60), "40h");
        assert_eq!(hours_label(7 * 60 + 30), "07h 30m");
        assert_eq!(hours_label(181 * 60), "181h");
    }

    #[test]
    fn a_cell_kind_follows_what_the_day_holds() {
        let mut worked = day("2026-12-08");
        worked.holiday = Some("Feriado de prueba".into());
        assert_eq!(CellKind::of(&worked), CellKind::Holiday);
        worked.shifts.push(shift("Mañana", &[("09:00", "17:00")]));
        assert_eq!(CellKind::of(&worked), CellKind::Shift, "a shift wins");

        let mut rest = day("2026-12-12");
        rest.rest = true;
        assert_eq!(CellKind::of(&rest), CellKind::Rest);

        let mut removing = day("2026-12-07");
        removing.removed.push(rule(entry(Frequency::Once), true));
        assert_eq!(CellKind::of(&removing), CellKind::Removing);

        assert_eq!(CellKind::of(&day("2026-12-11")), CellKind::Empty);
    }

    #[test]
    fn a_cell_names_who_when_and_what() {
        let mut monday = day("2026-12-07");
        monday.shifts.push(shift("Mañana", &[("09:00", "17:00")]));
        assert_eq!(
            cell_label("Ana Prueba", &monday, true),
            "Ana Prueba, lunes 7: Mañana, 09:00 - 17:00"
        );
        monday.draft = true;
        assert_eq!(
            cell_label("Ana Prueba", &monday, true),
            "Ana Prueba, lunes 7: Mañana, 09:00 - 17:00, borrador"
        );
        monday.shifts.push(shift("Tarde", &[("14:00", "22:00")]));
        monday.conflicts.push(Conflict::Overlap);
        assert_eq!(
            cell_label("Ana Prueba", &monday, false),
            "Ana Prueba, lunes 7: Mañana, 09:00 - 17:00 y Tarde, 14:00 - 22:00. \
             Conflicto: Turnos superpuestos."
        );
        assert_eq!(
            cell_label("Ana Prueba", &day("2026-12-11"), true),
            "Ana Prueba, viernes 11: sin turno. Asignar"
        );
    }

    #[test]
    fn the_search_finds_a_person_or_a_shift_of_their_week() {
        let mut monday = day("2026-12-07");
        monday
            .shifts
            .push(shift("Depósito noche", &[("22:00", "06:00")]));
        let person = SchedulePerson {
            id: monday.employee_id,
            name: "Ana Ríos".into(),
            ..Default::default()
        };
        let days = vec![monday];
        assert!(matches(&person, &days, ""));
        assert!(matches(&person, &days, "  ríos "));
        assert!(matches(&person, &days, "DEPÓSITO"));
        assert!(!matches(&person, &days, "Tarde"));
    }

    #[test]
    fn removing_deletes_the_entries_of_the_date_or_clears_the_day() {
        let mut once = day("2026-12-07");
        once.source = Source::Manual;
        let single = rule(entry(Frequency::Once), false);
        let id = single.id().unwrap().to_string();
        once.rules.push(single);
        assert_eq!(
            removal(&once),
            Act::Remove {
                deletes: vec![id],
                clear: None
            }
        );

        let clears = |origin: RuleOrigin| {
            let mut repeated = day("2026-12-09");
            repeated.rules.push(rule(origin, false));
            let expected = Act::Remove {
                deletes: Vec::new(),
                clear: Some(DayClearInput {
                    employee_ids: vec![repeated.employee_id.to_string()],
                    date: "2026-12-09".into(),
                }),
            };
            assert_eq!(removal(&repeated), expected);
        };
        clears(entry(Frequency::Weekly));
        clears(RuleOrigin::Legacy);
        clears(RuleOrigin::Pattern {
            id: Uuid::new_v4(),
            pattern_id: Uuid::new_v4(),
            name: "Rotativa".into(),
            repeat: true,
            day: 1,
            length: 3,
        });
    }

    #[test]
    fn the_pending_changes_of_a_day_are_its_drafts_and_removals() {
        let mut monday = day("2026-12-07");
        let published = rule(entry(Frequency::Once), false);
        let draft = rule(entry(Frequency::Once), true);
        let removal = rule(entry(Frequency::Weekly), true);
        monday.rules = vec![published, draft.clone()];
        monday.removed = vec![removal.clone(), rule(RuleOrigin::Legacy, true)];
        assert_eq!(
            pending_ids(&monday),
            vec![
                draft.id().unwrap().to_string(),
                removal.id().unwrap().to_string()
            ]
        );
        assert!(pending_ids(&day("2026-12-08")).is_empty());
    }

    #[test]
    fn only_a_pending_removal_says_it_goes_when_published() {
        let render =
            |kind: CellKind| Owner::new().with(|| face(kind, &day("2026-12-07"), false).to_html());
        assert!(render(CellKind::Removing).contains("Se quita al publicar"));
        for kind in [CellKind::Holiday, CellKind::Empty] {
            assert!(
                !render(kind).contains("Se quita al publicar"),
                "{kind:?}: {}",
                render(kind)
            );
        }
    }

    #[test]
    fn a_month_cell_shows_the_earliest_start_and_the_latest_end() {
        let mut overlap = day("2026-12-09");
        overlap.shifts.push(shift("Tarde", &[("14:00", "22:00")]));
        overlap.shifts.push(shift("Mañana", &[("09:00", "17:00")]));
        let times = Some(("09:00".to_owned(), "22:00".to_owned()));
        assert_eq!(compact_times(&overlap), times);
        overlap.shifts.reverse();
        assert_eq!(compact_times(&overlap), times, "in any order");
        let mut split = day("2026-12-10");
        split
            .shifts
            .push(shift("Partido", &[("09:00", "13:00"), ("14:00", "18:00")]));
        assert_eq!(
            compact_times(&split),
            Some(("09:00".to_owned(), "18:00".to_owned()))
        );
        let mut night = day("2026-12-11");
        night.shifts.push(shift("Noche", &[("22:00", "06:00")]));
        assert_eq!(
            compact_times(&night),
            Some(("22:00".to_owned(), "06:00".to_owned()))
        );
        assert_eq!(compact_times(&day("2026-12-12")), None);
    }

    #[test]
    fn the_times_of_a_day_join_ranges_and_shifts_as_documented() {
        let mut split = day("2026-12-09");
        split
            .shifts
            .push(shift("Partido", &[("09:00", "13:00"), ("14:00", "18:00")]));
        assert_eq!(shift_times(&split), "09:00 - 13:00 · 14:00 - 18:00");
        split.shifts.push(shift("Noche", &[("22:00", "06:00")]));
        assert_eq!(
            shift_times(&split),
            "09:00 - 13:00 · 14:00 - 18:00 / 22:00 - 06:00"
        );
    }

    /// A cell rendered inside a table, for the tests of what it shows.
    fn render_cell(day: DaySchedule) -> String {
        Owner::new().with(|| {
            let state = GridState::new();
            view! {
                <table>
                    <tbody>
                        <tr>
                            <DayCell viewer=Viewer::ADMIN name="Ana Prueba".to_owned() day state/>
                        </tr>
                    </tbody>
                </table>
            }
            .into_view()
            .to_html()
        })
    }

    #[test]
    fn every_cell_kind_keeps_the_tables_row_and_column_lines() {
        let mut worked = day("2026-12-07");
        worked.shifts.push(shift("Mañana", &[("09:00", "17:00")]));
        let mut rest = day("2026-12-12");
        rest.rest = true;
        let mut removing = day("2026-12-10");
        removing.removed.push(rule(entry(Frequency::Once), true));
        let mut holiday = day("2026-12-08");
        holiday.holiday = Some("Feriado de prueba".into());
        let cases = [
            (CellKind::Shift, worked),
            (CellKind::Rest, rest),
            (CellKind::Removing, removing),
            (CellKind::Holiday, holiday),
            (CellKind::Empty, day("2026-12-11")),
        ];
        for (kind, day) in cases {
            let html = render_cell(day);
            let at = html
                .find("<td")
                .unwrap_or_else(|| panic!("{kind:?}: {html}"));
            let td = &html[at..=at + html[at..].find('>').unwrap()];
            assert_eq!(
                crate::test_support::attr(td, "data-kind"),
                Some(kind.slug()),
                "{kind:?}: {td}"
            );
            // The row and the column line of the table, for every kind: the
            // lines of an empty cell cannot depend on what its face draws.
            for class in ["h-19", "border-r", "border-b", "border-line"] {
                assert!(
                    crate::test_support::has_class(td, class),
                    "{kind:?} lost {class}: {td}"
                );
            }
        }
    }

    #[test]
    fn a_failed_action_still_reads_the_week_again() {
        Owner::new().with(|| {
            let state = GridState::new();
            state.open(Panel::Rest);
            state.busy.set(true);
            // One call of the action went through before another failed:
            // what the page shows must come from the server again.
            state.settle(
                Err(ServerFnError::new("Esa asignación no existe.")),
                "Publicaste el turno",
                None,
            );
            assert_eq!(state.refresh.get_untracked(), 1, "the week is read again");
            assert_eq!(
                state.notice.get_untracked().as_deref(),
                Some("Esa asignación no existe.")
            );
            assert_eq!(state.panel.get_untracked(), Panel::Rest, "still open");
            assert!(!state.busy.get_untracked());
            assert!(state.toasts.get_untracked().is_empty());

            state.settle(Ok(()), "Publicaste el turno", None);
            assert_eq!(state.refresh.get_untracked(), 2);
            assert_eq!(state.panel.get_untracked(), Panel::Closed);
            assert_eq!(state.toasts.get_untracked().len(), 1);
        });
    }

    #[test]
    fn a_filled_cell_offers_detail_edit_publish_copy_and_delete() {
        let keys = |day: &DaySchedule| -> Vec<String> {
            cell_menu(Viewer::LEADER, day, false)
                .into_iter()
                .map(|item| item.key)
                .collect()
        };
        let mut monday = day("2026-12-07");
        let mut drafted = rule(entry(Frequency::Once), true);
        drafted.shift = Some(shift("Mañana", &[("09:00", "17:00")]));
        monday.shifts = vec![drafted.shift.clone().unwrap()];
        monday.rules.push(drafted);
        assert_eq!(
            keys(&monday),
            ["detalle", "editar", "publicar", "copiar", "eliminar"]
        );

        // A row of the old grid is read, not edited from here.
        let mut legacy = monday.clone();
        legacy.rules[0].origin = RuleOrigin::Legacy;
        legacy.rules[0].draft = false;
        assert_eq!(keys(&legacy), ["detalle", "copiar", "eliminar"]);

        // A rest day has no shift to edit, but it is copied.
        let mut rest = day("2026-12-12");
        rest.rest = true;
        rest.rules.push(rule(entry(Frequency::Once), false));
        assert_eq!(keys(&rest), ["detalle", "copiar", "eliminar"]);

        // A day that only waits for its removal holds nothing to copy.
        let mut removing = day("2026-12-10");
        removing.removed.push(rule(entry(Frequency::Once), true));
        assert_eq!(keys(&removing), ["detalle", "publicar"]);

        // Two shifts on the day have no single subject to edit.
        let mut overlap = monday.clone();
        let mut second = rule(entry(Frequency::Once), false);
        second.shift = monday.rules[0].shift.clone();
        overlap.rules.push(second);
        assert!(
            !keys(&overlap).contains(&"editar".to_owned()),
            "{overlap:?}"
        );
    }

    #[test]
    fn an_edit_changes_the_shift_and_the_rule_of_the_day() {
        Owner::new().with(|| {
            let state = GridState::new();
            let mut wednesday = day("2026-12-09");
            let mut saved = rule(entry(Frequency::Once), false);
            saved.start = date("2026-12-09");
            saved.shift = Some(shift("Mañana", &[("09:00", "17:00")]));
            wednesday.rules.push(saved.clone());
            wednesday.shifts.push(saved.shift.clone().unwrap());

            state.open_edit(&wednesday);
            assert_eq!(
                state.panel.get_untracked(),
                Panel::Edit(CellKey {
                    employee: wednesday.employee_id,
                    date: wednesday.date,
                })
            );
            assert!(!state.edit.changed(true), "nothing changed yet");
            assert!(state.edit.valid());

            // A new name is a change of the shift itself; a repetition and
            // its end are a change of the rule.
            state.edit.fields.name.set("Mañana larga".into());
            assert!(state.edit.changed(true));
            state.edit.frequency.set("weekly".into());
            state.edit.ends.set("date".into());
            state.edit.until.set("2027-01-31".into());
            state.edit.holidays.set(true);
            let act = state.edit.act(true).expect("the form writes");
            match act {
                Act::Edit { id, shift, details } => {
                    assert_eq!(id, saved.id().unwrap().to_string());
                    let (shift_id, input) = shift.expect("the shift changed");
                    assert_eq!(shift_id, saved.shift.as_ref().unwrap().id.to_string());
                    assert_eq!(input.name, "Mañana larga");
                    match details {
                        Some(EditDetails::Entry(details)) => {
                            assert_eq!(details.date, "2026-12-09");
                            assert_eq!(details.shift_id, shift_id);
                            assert_eq!(details.frequency, "weekly");
                            assert_eq!(details.until, "2027-01-31");
                            assert!(details.include_holidays);
                        }
                        other => panic!("{other:?}"),
                    }
                }
                other => panic!("{other:?}"),
            }
        });
    }

    #[test]
    fn renaming_a_shift_leaves_no_draft_of_the_rule() {
        Owner::new().with(|| {
            let state = GridState::new();
            let mut wednesday = day("2026-12-09");
            let mut saved = rule(entry(Frequency::Once), false);
            saved.start = date("2026-12-09");
            saved.shift = Some(shift("Mañana", &[("09:00", "17:00")]));
            wednesday.rules.push(saved.clone());
            wednesday.shifts.push(saved.shift.clone().unwrap());
            state.open_edit(&wednesday);

            state.edit.fields.name.set("Mañana larga".into());
            // A leader's editor never writes the shift's own fields (S15):
            // with only the name changed it has nothing to save.
            assert!(!state.edit.changed(false));
            assert!(state.edit.act(false).is_none());
            let Act::Edit { shift, details, .. } = state.edit.act(true).expect("the shift changed")
            else {
                panic!("not an edit");
            };
            assert!(shift.is_some());
            assert!(
                details.is_none(),
                "the rule of the day did not change, so no draft of it"
            );
        });
    }

    #[test]
    fn a_pattern_day_is_edited_through_its_assignment() {
        Owner::new().with(|| {
            let state = GridState::new();
            let pattern = Uuid::new_v4();
            let mut wednesday = day("2026-12-09");
            let mut cycle = rule(
                RuleOrigin::Pattern {
                    id: Uuid::new_v4(),
                    pattern_id: pattern,
                    name: "Rotativa".into(),
                    repeat: true,
                    day: 3,
                    length: 7,
                },
                false,
            );
            cycle.start = date("2026-12-07");
            cycle.shift = Some(shift("Mañana", &[("09:00", "17:00")]));
            wednesday.rules.push(cycle.clone());
            wednesday.shifts.push(cycle.shift.clone().unwrap());

            state.open_edit(&wednesday);
            assert!(!state.edit.changed(true), "nothing changed yet");
            state.edit.repeat.set(false);
            state.edit.holidays.set(true);
            assert!(state.edit.changed(true));
            let act = state.edit.act(true).expect("the form writes");
            match act {
                Act::Edit { id, shift, details } => {
                    assert_eq!(id, cycle.id().unwrap().to_string());
                    assert!(shift.is_none(), "the shift itself did not change");
                    match details {
                        Some(EditDetails::Pattern(details)) => {
                            assert_eq!(details.pattern_id, pattern.to_string());
                            assert_eq!(details.start_date, "2026-12-07");
                            assert!(!details.repeat);
                            assert!(details.include_holidays);
                            assert_eq!(details.until, "");
                        }
                        other => panic!("{other:?}"),
                    }
                }
                other => panic!("{other:?}"),
            }
        });
    }

    #[test]
    fn a_day_without_one_editable_rule_opens_no_edit() {
        Owner::new().with(|| {
            let state = GridState::new();
            let mut rest = day("2026-12-12");
            rest.rest = true;
            rest.rules.push(rule(entry(Frequency::Once), false));
            state.open_edit(&rest);
            assert!(!state.edit.valid(), "there is nothing to edit");
            assert!(state.edit.act(true).is_none());
        });
    }

    #[test]
    fn once_something_is_copied_every_filled_cell_offers_to_paste_it() {
        let mut monday = day("2026-12-07");
        let mut published = rule(entry(Frequency::Once), false);
        published.shift = Some(shift("Mañana", &[("09:00", "17:00")]));
        monday.shifts = vec![published.shift.clone().unwrap()];
        monday.rules.push(published);
        let keys: Vec<String> = cell_menu(Viewer::LEADER, &monday, true)
            .into_iter()
            .map(|item| item.key)
            .collect();
        assert_eq!(keys, ["detalle", "editar", "copiar", "pegar", "eliminar"]);
    }

    #[test]
    fn the_batch_menu_pastes_only_with_something_copied_and_cells_chosen() {
        let menu = |copied: bool, chosen: usize| -> Vec<(String, bool)> {
            batch_menu(copied, chosen)
                .into_iter()
                .map(|item| (item.label, item.disabled))
                .collect()
        };
        let expected = |paste_off: bool| {
            vec![
                ("Pegar".to_owned(), paste_off),
                ("Seleccionar todo".to_owned(), false),
                ("Duplicar planificación".to_owned(), false),
            ]
        };
        assert_eq!(menu(false, 0), expected(true));
        assert_eq!(menu(true, 0), expected(true), "nowhere to paste");
        assert_eq!(menu(false, 3), expected(true), "nothing to paste");
        assert_eq!(menu(true, 3), expected(false));
    }

    #[test]
    fn copying_selecting_and_pasting_send_the_copied_day_to_every_chosen_cell() {
        Owner::new().with(|| {
            let state = GridState::new();
            let ana = Uuid::new_v4();
            let source = CellKey {
                employee: ana,
                date: date("2026-12-07"),
            };
            assert!(state.paste_act(Vec::new()).is_none(), "nothing copied");
            state.copy(source);
            assert_eq!(state.clipboard.get_untracked(), Some(source));
            assert_eq!(state.toasts.get_untracked().len(), 1, "the copy is told");

            let chosen = vec![
                CellKey {
                    employee: ana,
                    date: date("2026-12-11"),
                },
                CellKey {
                    employee: Uuid::new_v4(),
                    date: date("2026-12-12"),
                },
            ];
            state.select_all(chosen.clone());
            assert_eq!(state.selected.get_untracked(), chosen);
            match state.paste_act(state.selected.get_untracked()) {
                Some(Act::Paste(input)) => {
                    assert_eq!(input.source.employee_id, ana.to_string());
                    assert_eq!(input.source.date, "2026-12-07");
                    let targets: Vec<(String, String)> = input
                        .targets
                        .iter()
                        .map(|cell| (cell.employee_id.clone(), cell.date.clone()))
                        .collect();
                    assert_eq!(
                        targets,
                        chosen
                            .iter()
                            .map(|key| (key.employee.to_string(), key.date.to_string()))
                            .collect::<Vec<_>>()
                    );
                }
                other => panic!("{other:?}"),
            }
            state.clear_selection();
            assert!(state.selected.get_untracked().is_empty());
        });
    }

    #[test]
    fn an_edits_toast_says_what_reaches_the_people_now_and_what_waits() {
        let shift = Some((
            Uuid::new_v4().to_string(),
            crate::turnos::types::ShiftInput::default(),
        ));
        let details = Some(EditDetails::Entry(ShiftEntryDetails::default()));
        let edit = |shift, details| Act::Edit {
            id: Uuid::new_v4().to_string(),
            shift,
            details,
        };
        // The shift's own fields reach everybody who has it, at once.
        assert_eq!(
            edit(shift.clone(), None).done(),
            (
                "Guardaste el turno",
                Some("Lo que editaste del turno ya lo ven las personas que lo tienen asignado.")
            )
        );
        // The rule of the day is a draft until RR.HH. publishes it.
        assert_eq!(
            edit(None, details.clone()).done(),
            (
                "Guardaste el turno",
                Some("El cambio del día queda en borrador hasta que lo publiques.")
            )
        );
        // Both: each half says what happens to it.
        assert_eq!(
            edit(shift, details).done(),
            (
                "Guardaste el turno",
                Some(
                    "Lo que editaste del turno ya lo ven las personas que lo tienen asignado; \
                     el cambio del día queda en borrador hasta que lo publiques."
                )
            )
        );
    }

    #[test]
    fn a_leader_writes_the_schedule_but_only_rrhh_the_repository() {
        use crate::permissions::{Held, Permission as P};
        assert!(Viewer::ADMIN.writes() && Viewer::ADMIN.drafts() && Viewer::ADMIN.repository());
        assert!(Viewer::LEADER.writes() && Viewer::LEADER.drafts());
        assert!(Viewer::LEADER.publishes() && Viewer::LEADER.catalog());
        assert!(!Viewer::LEADER.repository());
        assert!(!Viewer::PERSON.writes() && !Viewer::PERSON.drafts());
        assert!(!Viewer::PERSON.repository());
        assert_eq!(Viewer::of(&Held::default()), Viewer::PERSON);
        assert_eq!(Viewer::of(&Held::of(P::all())), Viewer::ADMIN);
        // Each control follows its permission; nobody writes what they do
        // not see, nor their own row.
        let leader = [
            P::ScheduleTeam,
            P::ScheduleAssign,
            P::SchedulePublish,
            P::ShiftCatalogView,
        ];
        assert_eq!(Viewer::of(&Held::of(leader)), Viewer::LEADER);
        let without = |gone: P| Viewer::of(&Held::of(leader.into_iter().filter(|p| *p != gone)));
        assert!(!without(P::ScheduleAssign).writes() && without(P::ScheduleAssign).publishes());
        assert!(!without(P::SchedulePublish).publishes() && without(P::SchedulePublish).writes());
        assert!(!without(P::ShiftCatalogView).catalog());
        let blind = without(P::ScheduleTeam);
        assert!(!blind.drafts() && !blind.writes() && !blind.publishes());
        assert!(!Viewer::LEADER.read_only().writes() && !Viewer::LEADER.read_only().publishes());
        assert!(Viewer::LEADER.read_only().drafts());
    }

    #[test]
    fn without_the_catalog_the_assign_menu_offers_only_rest_days() {
        use crate::permissions::{Held, Permission as P};
        let keys = |viewer: Viewer| -> Vec<String> {
            assign_items(viewer)
                .into_iter()
                .map(|item| item.key)
                .collect()
        };
        assert_eq!(keys(Viewer::LEADER), ["turno", "descanso", "plantilla"]);
        let without = Viewer::of(&Held::of([
            P::ScheduleTeam,
            P::ScheduleAssign,
            P::SchedulePublish,
        ]));
        assert_eq!(keys(without), ["descanso"]);
    }
}
