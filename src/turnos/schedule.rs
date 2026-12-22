//! What one person works on one date, resolved in ONE place (S9, S11, S13
//! and S14 of `odd/tasks/asistencia.md`, T5a).
//!
//! The schedule of a day has exactly one answer, and this module is where it
//! is computed for every reader — the week and month of the grid, the old
//! roster of `/panel/turnos` and the line under the Reloj. The order is:
//!
//! 1. a manual entry of that date ([`ShiftEntry`]: a shift, a rest day or an
//!    explicit "empty") wins, and among those the most specific and most
//!    recent decision ([`deciding`]);
//! 2. otherwise the pattern assignments covering the date
//!    ([`PatternAssignment`]: the cycle of a "Plantilla de turnos");
//! 3. otherwise nothing is scheduled.
//!
//! Both kinds of assignment are stored as RULES, never as a row per day:
//! a rule starts on a date and comes back with its [`Frequency`] until its
//! end date (never, when there is none); a pattern assignment walks its
//! cycle day by day from the start date and, when it repeats, starts it
//! again at the end. [`ShiftEntry::recurs_on`] and
//! [`PatternAssignment::day_on`] are that arithmetic, and they are the only
//! copy of it.
//!
//! A company holiday (`company_holidays`, read in the company's zone by the
//! callers) only skips an occurrence when the assignment says it does not
//! include holidays ([`ShiftEntry::applies_on`],
//! [`PatternAssignment::applies_on`]); a skipped occurrence does not exist,
//! so the next source resolves the day.
//!
//! Conflicts are only the two the product defined (L15): two shifts of the
//! same person on the same date whose ranges overlap ([`Conflict::Overlap`])
//! and a shift on a date with an approved leave request
//! ([`Conflict::ApprovedLeave`]). Nothing else is a conflict. The same shift
//! reached twice on one day (a legacy row and a new entry, two patterns) is
//! one shift, never an overlap with itself.
//!
//! Every resolved day names the rules behind it ([`DayRule`]: the stored
//! row, its kind, its pattern and whether it is a draft), which is what the
//! grid's cell menu acts on, and the pending removals that fall on it.
//!
//! Everything here is pure: the database side (which loads the rules, the
//! holidays and the leaves of a range) lives in
//! [`super::assignment`], and the wall clock is always a parameter.

use chrono::{DateTime, Datelike, Days, Months, NaiveDate, Timelike, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::types::{
    PatternDay, PatternShift, ShiftInput, ShiftRange, ShiftRanges, PATTERN_NOT_FOUND,
};

// ---------------------------------------------------------------------------
// Messages
// ---------------------------------------------------------------------------

/// A date that is not `AAAA-MM-DD`.
pub const DATE_INVALID: &str = "La fecha debe ser AAAA-MM-DD.";
/// A month that is not `AAAA-MM`.
pub const MONTH_INVALID: &str = "El mes debe ser AAAA-MM.";
/// A request without anybody to assign to.
pub const EMPLOYEES_REQUIRED: &str = "Elegí al menos un colaborador.";
/// A legajo that is not one of the company's (malformed, unknown or another
/// company's id: one message for all).
pub const EMPLOYEE_NOT_FOUND: &str = "Ese legajo no existe.";
/// A repetition frequency outside [`Frequency`].
pub const FREQUENCY_INVALID: &str = "Elegí una frecuencia de repetición válida.";
/// An end of the repetition that is not a date.
pub const UNTIL_INVALID: &str = "La fecha de fin debe ser AAAA-MM-DD.";
/// An end of the repetition before its start.
pub const UNTIL_BEFORE_START: &str = "La fecha de fin no puede ser anterior a la de inicio.";
/// A shift entry that names neither a repository shift nor a new one.
pub const SHIFT_REQUIRED: &str = "Elegí un turno del repositorio o armá uno nuevo.";
/// A schedule entry (or a pattern assignment) that does not exist: one
/// message for both, since both are rows of somebody's schedule.
pub const ENTRY_NOT_FOUND: &str = "Esa asignación no existe.";
/// A pattern assignment without a pattern.
pub const PATTERN_REQUIRED: &str = "Elegí una plantilla.";
/// A shift of the repository that was archived: it is no longer offered.
pub const SHIFT_ARCHIVED: &str = "Ese turno está archivado: reactivalo o elegí otro.";
/// A shift pattern that was archived: it is no longer offered.
pub const PATTERN_ARCHIVED: &str = "Esa plantilla está archivada: reactivala o elegí otra.";

// ---------------------------------------------------------------------------
// Manual entries, patterns and their repetition
// ---------------------------------------------------------------------------

/// What a manual entry says about the date it falls on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    /// One of the company's shifts is worked.
    Shift,
    /// A rest day.
    Rest,
    /// Nothing at all: how a day a pattern fills is taken back.
    Empty,
}

impl EntryKind {
    /// The stored value.
    pub fn as_str(&self) -> &'static str {
        match self {
            EntryKind::Shift => "shift",
            EntryKind::Rest => "rest",
            EntryKind::Empty => "empty",
        }
    }

    /// The kind of `raw`, or `None` for anything else.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "shift" => Some(EntryKind::Shift),
            "rest" => Some(EntryKind::Rest),
            "empty" => Some(EntryKind::Empty),
            _ => None,
        }
    }
}

/// How often an assignment comes back after its first date.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Frequency {
    /// Only on the start date.
    Once,
    /// Every day.
    Daily,
    /// Every seven days, on the weekday of the start date.
    Weekly,
}

impl Frequency {
    /// The stored value.
    pub fn as_str(&self) -> &'static str {
        match self {
            Frequency::Once => "once",
            Frequency::Daily => "daily",
            Frequency::Weekly => "weekly",
        }
    }

    /// The frequency of `raw` (empty is [`Frequency::Once`]
    /// `raw` is empty), or `None` for anything else.
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "" | "once" => Some(Frequency::Once),
            "daily" => Some(Frequency::Daily),
            "weekly" => Some(Frequency::Weekly),
            _ => None,
        }
    }

    /// The days between two occurrences; `None` when there is only one.
    pub fn step_days(&self) -> Option<u64> {
        match self {
            Frequency::Once => None,
            Frequency::Daily => Some(1),
            Frequency::Weekly => Some(7),
        }
    }
}

/// The shift of one scheduled day: its name, its colour and every range it
/// has ([`ShiftRanges`], the one way a shift's hours are read).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleShift {
    pub id: Uuid,
    pub name: String,
    /// Token of [`super::types::COLORS`].
    pub color: String,
    pub ranges: ShiftRanges,
    /// The repository's description of the shift; empty when it has none.
    #[serde(default)]
    pub description: String,
}

impl ScheduleShift {
    /// The shift of a pattern day, with the ranges it was read with.
    pub fn of(shift: &PatternShift) -> Self {
        Self {
            id: shift.id,
            name: shift.name.clone(),
            color: shift.color.clone(),
            ranges: shift.ranges.clone(),
            description: shift.description.clone(),
        }
    }

    /// Minutes of the day: the sum of the ranges.
    pub fn minutes(&self) -> i64 {
        self.ranges.minutes()
    }
}

/// One manual entry as stored: a rule, not a day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShiftEntry {
    /// The stored row; `None` for a legacy `shift_assignments` row.
    pub id: Option<Uuid>,
    pub employee_id: Uuid,
    /// The first date it falls on.
    pub start: NaiveDate,
    pub kind: EntryKind,
    pub frequency: Frequency,
    /// `None` means it never ends.
    pub until: Option<NaiveDate>,
    /// Whether it also lands on a company holiday.
    pub include_holidays: bool,
    /// `false` is a draft: the person does not see it yet.
    pub published: bool,
    /// A draft that deletes the published entry it replaces: a pending
    /// change of the day, never a rule of it.
    pub removes: bool,
    /// The shift of a [`EntryKind::Shift`] entry, with its ranges.
    pub shift: Option<ScheduleShift>,
    /// When it was decided; `None` for a legacy `shift_assignments` row,
    /// which predates every rule.
    pub created_at: Option<DateTime<Utc>>,
}

impl ShiftEntry {
    /// Whether the rule falls on `date`, holidays aside.
    pub fn recurs_on(&self, date: NaiveDate) -> bool {
        if date < self.start {
            return false;
        }
        if self.until.is_some_and(|until| date > until) {
            return false;
        }
        match self.frequency.step_days() {
            None => date == self.start,
            Some(step) => (date - self.start).num_days() % step as i64 == 0,
        }
    }

    /// Whether it applies on `date`: it falls there and, when the date is a
    /// holiday, the entry includes holidays.
    pub fn applies_on(&self, date: NaiveDate, holiday: Option<&str>) -> bool {
        self.recurs_on(date) && (self.include_holidays || holiday.is_none())
    }

    /// The entry as a rule of the day it applies on.
    pub fn rule(&self) -> DayRule {
        DayRule {
            origin: match self.id {
                Some(id) => RuleOrigin::Entry {
                    id,
                    kind: self.kind,
                    frequency: self.frequency,
                },
                None => RuleOrigin::Legacy,
            },
            start: self.start,
            until: self.until,
            include_holidays: self.include_holidays,
            draft: !self.published,
            shift: self.shift.clone(),
        }
    }
}

/// One pattern assignment as stored: somebody walks a cycle from a date.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PatternAssignment {
    /// The stored row.
    pub id: Uuid,
    pub employee_id: Uuid,
    /// The pattern assigned, and its name.
    pub pattern_id: Uuid,
    pub pattern_name: String,
    /// The date day 1 of the cycle falls on.
    pub start: NaiveDate,
    /// The cycle's days in order: the first one is day 1.
    pub cycle: Vec<PatternDay>,
    /// Whether the cycle starts again when it ends.
    pub repeat: bool,
    /// `None` means it never ends.
    pub until: Option<NaiveDate>,
    /// Whether the cycle also lands on a company holiday.
    pub include_holidays: bool,
    /// `false` is a draft: the person does not see it yet.
    pub published: bool,
    /// A draft that deletes the published assignment it replaces.
    pub removes: bool,
}

impl PatternAssignment {
    /// The day of the cycle that falls on `date`, or `None` when the
    /// assignment does not reach it (before the start, after the end, or
    /// past the only cycle it assigns).
    pub fn day_on(&self, date: NaiveDate) -> Option<&PatternDay> {
        if self.cycle.is_empty() || date < self.start {
            return None;
        }
        if self.until.is_some_and(|until| date > until) {
            return None;
        }
        let offset = (date - self.start).num_days();
        let length = self.cycle.len() as i64;
        if !self.repeat && offset >= length {
            return None;
        }
        Some(&self.cycle[(offset % length) as usize])
    }

    /// Whether it applies on `date`, holidays aside from the flag.
    pub fn applies_on(&self, date: NaiveDate, holiday: Option<&str>) -> bool {
        self.day_on(date).is_some() && (self.include_holidays || holiday.is_none())
    }

    /// The assignment as a rule of `date`, with the day of the cycle that
    /// falls there; `None` when it does not reach the date.
    pub fn rule(&self, date: NaiveDate) -> Option<DayRule> {
        let cycle_day = self.day_on(date)?;
        let offset = (date - self.start).num_days() as usize;
        Some(DayRule {
            origin: RuleOrigin::Pattern {
                id: self.id,
                pattern_id: self.pattern_id,
                name: self.pattern_name.clone(),
                repeat: self.repeat,
                day: offset % self.cycle.len() + 1,
                length: self.cycle.len(),
            },
            start: self.start,
            until: self.until,
            include_holidays: self.include_holidays,
            draft: !self.published,
            shift: cycle_day.shift.as_ref().map(ScheduleShift::of),
        })
    }
}

/// The stored row a rule of a day comes from: what the grid's cell menu
/// edits, publishes, discards or deletes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleOrigin {
    /// A manual entry: a shift, a rest day or an explicit empty day, once
    /// or repeating. `id` is what `update_shift_entry`,
    /// `delete_shift_entry`, `publish_schedule_change` and
    /// `discard_schedule_change` take.
    Entry {
        id: Uuid,
        kind: EntryKind,
        frequency: Frequency,
    },
    /// A pattern assignment: `day` of `length` is the day of the cycle that
    /// falls on the date (1 is the first). `id` is what
    /// `update_pattern_assignment`, `publish_schedule_change` and
    /// `discard_schedule_change` take.
    Pattern {
        id: Uuid,
        pattern_id: Uuid,
        name: String,
        repeat: bool,
        day: usize,
        length: usize,
    },
    /// A row of the old grid (`shift_assignments`): always published, and
    /// not edited from the schedule.
    Legacy,
}

/// One rule behind a resolved day.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayRule {
    pub origin: RuleOrigin,
    /// The first date of the rule (day 1 of a pattern's cycle).
    pub start: NaiveDate,
    /// `None` never ends.
    pub until: Option<NaiveDate>,
    /// Whether it also lands on a company holiday.
    pub include_holidays: bool,
    /// Not published yet: the person does not see it.
    pub draft: bool,
    /// The shift it puts on the day; `None` on a rest day or an empty one.
    pub shift: Option<ScheduleShift>,
}

impl DayRule {
    /// The stored row's id, `None` for a legacy row.
    pub fn id(&self) -> Option<Uuid> {
        match self.origin {
            RuleOrigin::Entry { id, .. } | RuleOrigin::Pattern { id, .. } => Some(id),
            RuleOrigin::Legacy => None,
        }
    }
}

// ---------------------------------------------------------------------------
// The resolved day
// ---------------------------------------------------------------------------

/// Which source resolved a day.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// A manual entry of that date.
    Manual,
    /// The pattern assignments covering it.
    Pattern,
    /// Nothing is scheduled.
    None,
}

/// What is wrong with a day. Only the two rules the product defined (L15).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Conflict {
    /// Two shifts of the same person on the same date overlap in time.
    Overlap,
    /// A shift on a date with an approved leave request.
    ApprovedLeave,
}

impl Conflict {
    /// The Spanish line the grid shows for it.
    pub fn label(&self) -> &'static str {
        match self {
            Conflict::Overlap => "Turnos superpuestos.",
            Conflict::ApprovedLeave => "Licencia aprobada.",
        }
    }
}

/// One person's day, as every reader shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DaySchedule {
    pub employee_id: Uuid,
    pub date: NaiveDate,
    pub source: Source,
    /// The rules that decide the day, in order: what each cell names.
    pub rules: Vec<DayRule>,
    /// Unpublished deletions of rules that fall on the day (RR.HH. and
    /// leaders only): the person still sees the rule until it is published.
    pub removed: Vec<DayRule>,
    /// The day's distinct shifts in the order they were found: one, or more
    /// when the person ended up with two different ones (an overlap is the
    /// conflict).
    pub shifts: Vec<ScheduleShift>,
    /// An explicit rest day, which no shift replaces.
    pub rest: bool,
    /// Some change of this day (a rule or a removal) is still a draft.
    pub draft: bool,
    /// The company holiday's name, when the date is one.
    pub holiday: Option<String>,
    /// What is wrong with the day, empty when nothing is.
    pub conflicts: Vec<Conflict>,
}

impl DaySchedule {
    /// The empty day of `employee_id`, before any source resolves it.
    pub fn new(employee_id: Uuid, date: NaiveDate) -> Self {
        Self {
            employee_id,
            date,
            source: Source::None,
            rules: Vec::new(),
            removed: Vec::new(),
            shifts: Vec::new(),
            rest: false,
            draft: false,
            holiday: None,
            conflicts: Vec::new(),
        }
    }

    /// Nothing is worked and nothing is rested.
    pub fn is_empty(&self) -> bool {
        self.shifts.is_empty() && !self.rest
    }

    /// Minutes scheduled that day: the sum of its shifts.
    pub fn minutes(&self) -> i64 {
        self.shifts.iter().map(ScheduleShift::minutes).sum()
    }

    /// Whether the day conflicts.
    pub fn conflicts(&self) -> bool {
        !self.conflicts.is_empty()
    }
}

/// Everything the resolution of one day reads.
pub struct DayFacts<'a> {
    pub date: NaiveDate,
    /// The company holiday's name, when the date is one.
    pub holiday: Option<&'a str>,
    /// Whether an approved leave request covers the date.
    pub on_leave: bool,
    /// The person's manual entries (legacy ones included).
    pub entries: &'a [ShiftEntry],
    /// The person's pattern assignments.
    pub patterns: &'a [PatternAssignment],
}

/// The range (in minutes from the day's midnight) a range covers; one that
/// ends the next day runs past 1440.
fn interval(range: &ShiftRange) -> (i64, i64) {
    let start = i64::from(range.start.num_seconds_from_midnight()) / 60;
    let end = i64::from(range.end.num_seconds_from_midnight()) / 60;
    if end > start {
        (start, end)
    } else {
        (start, end + 24 * 60)
    }
}

/// Whether two shifts of the same day cover the same minute.
pub fn shifts_overlap(left: &ShiftRanges, right: &ShiftRanges) -> bool {
    let left: Vec<(i64, i64)> = left.0.iter().map(interval).collect();
    let right: Vec<(i64, i64)> = right.0.iter().map(interval).collect();
    left.iter()
        .any(|a| right.iter().any(|b| a.0 < b.1 && b.0 < a.1))
}

/// The conflicts of the shifts found on one day.
fn conflicts_of(shifts: &[ScheduleShift], on_leave: bool) -> Vec<Conflict> {
    let mut conflicts = Vec::new();
    let overlaps = shifts.iter().enumerate().any(|(index, left)| {
        shifts[index + 1..]
            .iter()
            .any(|right| shifts_overlap(&left.ranges, &right.ranges))
    });
    if overlaps {
        conflicts.push(Conflict::Overlap);
    }
    if on_leave && !shifts.is_empty() {
        conflicts.push(Conflict::ApprovedLeave);
    }
    conflicts
}

/// The manual entries that decide a date, out of the ones that apply there
/// (L15: "lo cargado a mano ese día"): a one-off entry of the date beats a
/// repeating rule and, among entries of the same kind, the latest decision
/// wins. A rest or an empty entry beats every entry decided before it,
/// shifts included; the shifts decided after it beat it and stay together,
/// so two overlapping shifts of the day are still seen.
fn deciding(mut entries: Vec<&ShiftEntry>) -> Vec<&ShiftEntry> {
    if entries
        .iter()
        .any(|entry| entry.frequency == Frequency::Once)
    {
        entries.retain(|entry| entry.frequency == Frequency::Once);
    }
    entries.sort_by_key(|entry| entry.created_at);
    if let Some(last) = entries
        .iter()
        .rposition(|entry| entry.kind != EntryKind::Shift)
    {
        // The rest or empty entry stays only when nothing came after it.
        let kept = if last + 1 == entries.len() {
            last
        } else {
            last + 1
        };
        entries.drain(..kept);
    }
    entries
}

/// Resolves `employee_id`'s day (S9, S11, S13 and S14): the manual entries
/// [`deciding`] the date win, then the patterns covering it, then nothing.
/// A draft that removes a rule is listed apart and decides nothing.
pub fn resolve(employee_id: Uuid, facts: &DayFacts<'_>) -> DaySchedule {
    let mut day = DaySchedule::new(employee_id, facts.date);
    day.holiday = facts.holiday.map(str::to_owned);

    let (removed_entries, entries): (Vec<&ShiftEntry>, Vec<&ShiftEntry>) = facts
        .entries
        .iter()
        .filter(|entry| entry.employee_id == employee_id)
        .filter(|entry| entry.applies_on(facts.date, facts.holiday))
        .partition(|entry| entry.removes);
    let (removed_patterns, patterns): (Vec<&PatternAssignment>, Vec<&PatternAssignment>) = facts
        .patterns
        .iter()
        .filter(|assignment| assignment.employee_id == employee_id)
        .filter(|assignment| assignment.applies_on(facts.date, facts.holiday))
        .partition(|assignment| assignment.removes);
    day.removed = removed_entries
        .iter()
        .map(|entry| entry.rule())
        .chain(
            removed_patterns
                .iter()
                .filter_map(|assignment| assignment.rule(facts.date)),
        )
        .collect();

    if !entries.is_empty() {
        day.source = Source::Manual;
        day.draft = entries.iter().any(|entry| !entry.published);
        let entries = deciding(entries);
        day.rules = entries.iter().map(|entry| entry.rule()).collect();
        day.rest = entries.iter().any(|entry| entry.kind == EntryKind::Rest);
    } else if !patterns.is_empty() {
        day.source = Source::Pattern;
        day.draft = patterns.iter().any(|assignment| !assignment.published);
        day.rules = patterns
            .iter()
            .filter_map(|assignment| assignment.rule(facts.date))
            .collect();
    }
    for shift in day.rules.iter().filter_map(|rule| rule.shift.as_ref()) {
        if !day.shifts.iter().any(|seen| seen.id == shift.id) {
            day.shifts.push(shift.clone());
        }
    }
    if day.source == Source::Pattern {
        day.rest = day.shifts.is_empty() && day.rules.iter().any(|rule| rule.shift.is_none());
    }
    day.draft |= !day.removed.is_empty();
    day.conflicts = conflicts_of(&day.shifts, facts.on_leave);
    day
}

// ---------------------------------------------------------------------------
// The range a reader shows (a week or a month)
// ---------------------------------------------------------------------------

/// One person the reader shows, in display order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchedulePerson {
    pub id: Uuid,
    pub name: String,
    /// The person's área (`departments`), what the filter "Área" narrows
    /// by; `None` when they have none.
    #[serde(default)]
    pub area_id: Option<Uuid>,
    #[serde(default)]
    pub area: Option<String>,
}

/// The schedule of a range (a week or a month) for the people one reader
/// sees, with the two counters of the grid's header.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleRange {
    pub start: NaiveDate,
    pub end: NaiveDate,
    pub people: Vec<SchedulePerson>,
    /// Every day of every person, by person and then by date.
    pub days: Vec<DaySchedule>,
    /// Unpublished changes of the company ("Publicar (n)").
    pub drafts: i64,
    /// Days of the range where somebody is in conflict ("Conflictos (n)").
    pub conflicts: i64,
    /// The reader's own row when the range shows it: published entries
    /// only, read-only (a leader never writes their own schedule).
    #[serde(default)]
    pub own: Option<Uuid>,
}

impl ScheduleRange {
    /// The day of `employee_id`, when the range holds it.
    pub fn day(&self, employee_id: Uuid, date: NaiveDate) -> Option<&DaySchedule> {
        self.days
            .iter()
            .find(|day| day.employee_id == employee_id && day.date == date)
    }

    /// Minutes scheduled for `employee_id` in the range.
    pub fn minutes_of(&self, employee_id: Uuid) -> i64 {
        self.days
            .iter()
            .filter(|day| day.employee_id == employee_id)
            .map(DaySchedule::minutes)
            .sum()
    }
}

// ---------------------------------------------------------------------------
// The dates of a range, from the company's clock
// ---------------------------------------------------------------------------

/// The Monday of the week `date` falls in.
pub fn monday_of(date: NaiveDate) -> NaiveDate {
    date.checked_sub_days(Days::new(u64::from(date.weekday().num_days_from_monday())))
        .unwrap_or(date)
}

/// The week `date` falls in: Monday to Sunday.
pub fn week_of(date: NaiveDate) -> (NaiveDate, NaiveDate) {
    let start = monday_of(date);
    let end = start.checked_add_days(Days::new(6)).unwrap_or(start);
    (start, end)
}

/// The month of `year` and `month` (1–12): its first and last day.
pub fn month_bounds(year: i32, month: u32) -> Option<(NaiveDate, NaiveDate)> {
    let start = NaiveDate::from_ymd_opt(year, month, 1)?;
    let end = start.checked_add_months(Months::new(1))?.pred_opt()?;
    Some((start, end))
}

/// The first and last day of the month `raw` (`AAAA-MM`), or
/// [`MONTH_INVALID`].
pub fn parse_month(raw: &str) -> Result<(NaiveDate, NaiveDate), &'static str> {
    let text = raw.trim();
    let shaped = text.len() == 7
        && text.as_bytes()[4] == b'-'
        && text
            .bytes()
            .enumerate()
            .all(|(at, byte)| at == 4 || byte.is_ascii_digit());
    if !shaped {
        return Err(MONTH_INVALID);
    }
    NaiveDate::parse_from_str(&format!("{text}-01"), "%Y-%m-%d")
        .ok()
        .and_then(|first| month_bounds(first.year(), first.month()))
        .ok_or(MONTH_INVALID)
}

/// The date `raw` (`AAAA-MM-DD`), or [`DATE_INVALID`].
pub fn parse_date(raw: &str) -> Result<NaiveDate, &'static str> {
    NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d").map_err(|_| DATE_INVALID)
}

/// The date `raw` as a `DATE` column, or `None` when it is empty.
pub fn parse_optional_date(raw: &str) -> Result<Option<NaiveDate>, &'static str> {
    if raw.trim().is_empty() {
        Ok(None)
    } else {
        parse_date(raw).map(Some).map_err(|_| UNTIL_INVALID)
    }
}

/// The frequency of `raw`, or [`FREQUENCY_INVALID`].
pub fn parse_frequency(raw: &str) -> Result<Frequency, &'static str> {
    Frequency::parse(raw).ok_or(FREQUENCY_INVALID)
}

/// The repetition of an assignment once checked: the frequency and the end
/// (`None` never ends, and a single day never has one).
pub fn validate_repetition(
    frequency: &str,
    until: &str,
    start: NaiveDate,
) -> Result<(Frequency, Option<NaiveDate>), &'static str> {
    let frequency = parse_frequency(frequency)?;
    if frequency == Frequency::Once {
        return Ok((frequency, None));
    }
    let until = parse_optional_date(until)?;
    if until.is_some_and(|until| until < start) {
        return Err(UNTIL_BEFORE_START);
    }
    Ok((frequency, until))
}

/// The legajos of `raw` once checked, each one once: at least one
/// ([`EMPLOYEES_REQUIRED`]) and each one a uuid ([`EMPLOYEE_NOT_FOUND`]).
/// That they are the company's is checked against the database.
pub fn parse_employees(raw: &[String]) -> Result<Vec<Uuid>, &'static str> {
    if raw.is_empty() {
        return Err(EMPLOYEES_REQUIRED);
    }
    let mut ids: Vec<Uuid> = Vec::with_capacity(raw.len());
    for raw in raw {
        let id = Uuid::parse_str(raw.trim()).map_err(|_| EMPLOYEE_NOT_FOUND)?;
        // The same person twice is one assignment.
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    if ids.is_empty() {
        return Err(EMPLOYEES_REQUIRED);
    }
    Ok(ids)
}

// ---------------------------------------------------------------------------
// What a request sends, and the checks that need no database
// ---------------------------------------------------------------------------

/// The fields of a manual shift entry, as the assign panel sends them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShiftEntryDetails {
    /// The date of the entry (`AAAA-MM-DD`).
    pub date: String,
    /// The id of a repository shift; empty when the shift is armed here.
    #[serde(default)]
    pub shift_id: String,
    /// The shift armed from scratch, with the same fields as one of the
    /// repository; it joins the repository before it is assigned.
    #[serde(default)]
    pub new_shift: Option<ShiftInput>,
    /// [`Frequency`] as stored; empty is a single day.
    #[serde(default)]
    pub frequency: String,
    /// The end of the repetition (`AAAA-MM-DD`); empty never ends.
    #[serde(default)]
    pub until: String,
    /// Whether the entry also lands on a company holiday.
    #[serde(default)]
    pub include_holidays: bool,
}

/// A manual shift entry for one or more people.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShiftEntryInput {
    pub employee_ids: Vec<String>,
    pub details: ShiftEntryDetails,
}

/// The fields of a manual shift entry once checked. The shift itself is
/// checked against the database.
pub struct ValidShiftDetails {
    pub start: NaiveDate,
    pub frequency: Frequency,
    pub until: Option<NaiveDate>,
    pub include_holidays: bool,
    /// The repository shift, when one was chosen.
    pub shift_id: Option<String>,
    /// The shift to create first, when it was armed here.
    pub new_shift: Option<ShiftInput>,
}

/// A manual shift entry once checked: who it is for, and what it says.
pub struct ValidShiftEntry {
    pub employees: Vec<Uuid>,
    pub details: ValidShiftDetails,
}

/// The date, the repetition and the shift of `details`, or the field's
/// message.
pub fn validate_shift_details(
    details: &ShiftEntryDetails,
) -> Result<ValidShiftDetails, &'static str> {
    let start = parse_date(&details.date)?;
    let (frequency, until) = validate_repetition(&details.frequency, &details.until, start)?;
    let shift_id = Some(details.shift_id.trim())
        .filter(|raw| !raw.is_empty())
        .map(str::to_owned);
    Ok(ValidShiftDetails {
        start,
        frequency,
        until,
        include_holidays: details.include_holidays,
        shift_id,
        new_shift: details.new_shift.clone(),
    })
}

/// The people and the details of `input`, or the field's message.
pub fn validate_shift_entry(input: &ShiftEntryInput) -> Result<ValidShiftEntry, &'static str> {
    Ok(ValidShiftEntry {
        employees: parse_employees(&input.employee_ids)?,
        details: validate_shift_details(&input.details)?,
    })
}

/// A rest day for one or more people, with its optional repetition.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestDayInput {
    pub employee_ids: Vec<String>,
    pub date: String,
    #[serde(default)]
    pub frequency: String,
    #[serde(default)]
    pub until: String,
}

/// A day without a shift once checked.
pub struct ValidDayOff {
    pub employees: Vec<Uuid>,
    pub start: NaiveDate,
    pub frequency: Frequency,
    pub until: Option<NaiveDate>,
}

/// The people, the date and the repetition of a day the person does not
/// work, or the field's message.
pub fn validate_day_off(
    employee_ids: &[String],
    date: &str,
    frequency: &str,
    until: &str,
) -> Result<ValidDayOff, &'static str> {
    let employees = parse_employees(employee_ids)?;
    let start = parse_date(date)?;
    let (frequency, until) = validate_repetition(frequency, until, start)?;
    Ok(ValidDayOff {
        employees,
        start,
        frequency,
        until,
    })
}

/// The rest day of `input`, or the field's message.
pub fn validate_rest_day(input: &RestDayInput) -> Result<ValidDayOff, &'static str> {
    validate_day_off(
        &input.employee_ids,
        &input.date,
        &input.frequency,
        &input.until,
    )
}

/// A date marked as explicitly empty for one or more people.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayClearInput {
    pub employee_ids: Vec<String>,
    pub date: String,
}

/// The fields of a pattern assignment, as the assign panel sends them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PatternAssignmentDetails {
    pub pattern_id: String,
    /// The date day 1 of the cycle falls on (`AAAA-MM-DD`).
    pub start_date: String,
    /// Whether the cycle starts again when it ends.
    #[serde(default)]
    pub repeat: bool,
    /// The end of the assignment (`AAAA-MM-DD`); empty never ends.
    #[serde(default)]
    pub until: String,
    /// Whether the cycle also lands on a company holiday.
    #[serde(default)]
    pub include_holidays: bool,
}

/// A pattern assignment for one or more people.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PatternAssignmentInput {
    pub employee_ids: Vec<String>,
    pub details: PatternAssignmentDetails,
}

/// The pattern and the dates of a pattern assignment once checked. That the
/// pattern is the company's is checked against the database.
pub struct ValidPatternDetails {
    pub pattern_id: String,
    pub start: NaiveDate,
    pub repeat: bool,
    pub until: Option<NaiveDate>,
    pub include_holidays: bool,
}

/// A pattern assignment once checked: who it is for, and what it says.
pub struct ValidPatternAssignment {
    pub employees: Vec<Uuid>,
    pub details: ValidPatternDetails,
}

/// The pattern and the dates of `details`, or the field's message.
pub fn validate_pattern_details(
    details: &PatternAssignmentDetails,
) -> Result<ValidPatternDetails, &'static str> {
    let start = parse_date(&details.start_date)?;
    let until = parse_optional_date(&details.until)?;
    if until.is_some_and(|until| until < start) {
        return Err(UNTIL_BEFORE_START);
    }
    let pattern_id = details.pattern_id.trim();
    if pattern_id.is_empty() {
        return Err(PATTERN_REQUIRED);
    }
    Uuid::parse_str(pattern_id).map_err(|_| PATTERN_NOT_FOUND)?;
    Ok(ValidPatternDetails {
        pattern_id: pattern_id.to_owned(),
        start,
        repeat: details.repeat,
        until,
        include_holidays: details.include_holidays,
    })
}

/// The people and the details of `input`, or the field's message.
pub fn validate_pattern_assignment(
    input: &PatternAssignmentInput,
) -> Result<ValidPatternAssignment, &'static str> {
    Ok(ValidPatternAssignment {
        employees: parse_employees(&input.employee_ids)?,
        details: validate_pattern_details(&input.details)?,
    })
}

/// "Editar turno" of a cell, saved as one change: the shift's own fields
/// (when they changed) and the rule of the day (a manual entry or a pattern
/// assignment, when it changed).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleEdit {
    /// The entry or pattern assignment the cell names.
    pub id: String,
    /// The repository shift whose fields change; empty when they do not.
    #[serde(default)]
    pub shift_id: String,
    /// The shift's new fields.
    #[serde(default)]
    pub shift: Option<ShiftInput>,
    /// The manual entry's new date, repetition and holidays.
    #[serde(default)]
    pub entry: Option<ShiftEntryDetails>,
    /// The pattern assignment's new repetition and holidays.
    #[serde(default)]
    pub pattern: Option<PatternAssignmentDetails>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveTime;

    fn date(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
    }

    fn shift(name: &str, color: &str, ranges: &[(&str, &str)]) -> ScheduleShift {
        ScheduleShift {
            id: Uuid::new_v4(),
            name: name.into(),
            color: color.into(),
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

    fn worked(name: &str, start: &str, end: &str) -> PatternDay {
        PatternDay::worked(PatternShift {
            id: Uuid::new_v4(),
            name: name.into(),
            color: "brand".into(),
            ranges: ShiftRanges(vec![ShiftRange {
                start: NaiveTime::parse_from_str(start, "%H:%M").unwrap(),
                end: NaiveTime::parse_from_str(end, "%H:%M").unwrap(),
            }]),
            description: String::new(),
        })
    }

    #[test]
    fn the_week_runs_from_monday_to_sunday() {
        // 2026-12-09 is a Wednesday.
        assert_eq!(monday_of(date("2026-12-09")), date("2026-12-07"));
        assert_eq!(monday_of(date("2026-12-07")), date("2026-12-07"));
        assert_eq!(
            week_of(date("2026-12-09")),
            (date("2026-12-07"), date("2026-12-13"))
        );
        // A week that crosses the year.
        assert_eq!(
            week_of(date("2026-12-31")),
            (date("2026-12-28"), date("2027-01-03"))
        );
    }

    #[test]
    fn a_month_is_its_first_and_last_day() {
        assert_eq!(
            parse_month("2026-02"),
            Ok((date("2026-02-01"), date("2026-02-28")))
        );
        assert_eq!(
            parse_month(" 2028-02 "),
            Ok((date("2028-02-01"), date("2028-02-29")))
        );
        assert_eq!(
            parse_month("2026-12"),
            Ok((date("2026-12-01"), date("2026-12-31")))
        );
        for bad in ["", "2026", "2026-13", "2026-00", "diciembre", "2026-1"] {
            assert_eq!(parse_month(bad), Err(MONTH_INVALID), "{bad}");
        }
    }

    #[test]
    fn dates_are_required_in_the_iso_shape() {
        assert_eq!(parse_date(" 2026-12-09 "), Ok(date("2026-12-09")));
        for bad in ["", "09/12/2026", "2026-02-30", "mañana"] {
            assert_eq!(parse_date(bad), Err(DATE_INVALID), "{bad}");
        }
        assert_eq!(parse_optional_date(""), Ok(None));
        assert_eq!(parse_optional_date(" "), Ok(None));
        assert_eq!(
            parse_optional_date("2026-12-09"),
            Ok(Some(date("2026-12-09")))
        );
        assert_eq!(parse_optional_date("09/12"), Err(UNTIL_INVALID));
    }

    #[test]
    fn frequencies_are_known_and_an_empty_one_is_a_single_day() {
        assert_eq!(parse_frequency(""), Ok(Frequency::Once));
        assert_eq!(parse_frequency(" once "), Ok(Frequency::Once));
        assert_eq!(parse_frequency("daily"), Ok(Frequency::Daily));
        assert_eq!(parse_frequency("weekly"), Ok(Frequency::Weekly));
        for bad in ["monthly", "cada día", "Daily"] {
            assert_eq!(parse_frequency(bad), Err(FREQUENCY_INVALID), "{bad}");
        }
        assert_eq!(Frequency::Once.step_days(), None);
        assert_eq!(Frequency::Daily.step_days(), Some(1));
        assert_eq!(Frequency::Weekly.step_days(), Some(7));
    }

    #[test]
    fn a_repetition_ends_after_its_start_and_a_single_day_has_no_end() {
        let start = date("2026-12-09");
        assert_eq!(
            validate_repetition("daily", "", start),
            Ok((Frequency::Daily, None))
        );
        assert_eq!(
            validate_repetition("weekly", "2026-12-31", start),
            Ok((Frequency::Weekly, Some(date("2026-12-31"))))
        );
        assert_eq!(
            validate_repetition("weekly", "2026-12-08", start),
            Err(UNTIL_BEFORE_START)
        );
        // A single day ignores an end: the field is not offered for it.
        assert_eq!(
            validate_repetition("once", "2026-12-31", start),
            Ok((Frequency::Once, None))
        );
        assert_eq!(
            validate_repetition("monthly", "", start),
            Err(FREQUENCY_INVALID)
        );
        assert_eq!(
            validate_repetition("daily", "31/12", start),
            Err(UNTIL_INVALID)
        );
    }

    #[test]
    fn everybody_assigned_is_named_and_the_list_cannot_be_empty() {
        let one = Uuid::new_v4();
        let two = Uuid::new_v4();
        assert_eq!(
            parse_employees(&[one.to_string(), two.to_string()]),
            Ok(vec![one, two])
        );
        assert_eq!(parse_employees(&[]), Err(EMPLOYEES_REQUIRED));
        assert_eq!(
            parse_employees(&["no-es-un-id".to_string()]),
            Err(EMPLOYEE_NOT_FOUND)
        );
    }

    // -----------------------------------------------------------------------
    // Repetition: rules, never a row per day
    // -----------------------------------------------------------------------

    fn entry(
        employee_id: Uuid,
        start: NaiveDate,
        kind: EntryKind,
        frequency: Frequency,
        until: Option<NaiveDate>,
        include_holidays: bool,
    ) -> ShiftEntry {
        ShiftEntry {
            id: Some(Uuid::new_v4()),
            employee_id,
            start,
            kind,
            frequency,
            until,
            include_holidays,
            published: true,
            removes: false,
            shift: None,
            created_at: None,
        }
    }

    #[test]
    fn a_daily_rule_comes_back_every_day_until_the_end_of_its_repetition() {
        let ana = Uuid::new_v4();
        let rule = entry(
            ana,
            date("2026-12-28"),
            EntryKind::Rest,
            Frequency::Daily,
            Some(date("2026-12-31")),
            true,
        );
        for day in [
            "2026-12-27",
            "2026-12-28",
            "2026-12-30",
            "2026-12-31",
            "2027-01-01",
        ] {
            let expected = ("2026-12-28"..="2026-12-31").contains(&day);
            assert_eq!(rule.recurs_on(date(day)), expected, "{day}");
        }
        // Without an end it never stops.
        let forever = entry(
            ana,
            date("2026-12-28"),
            EntryKind::Rest,
            Frequency::Daily,
            None,
            true,
        );
        assert!(forever.recurs_on(date("2030-06-15")));
    }

    #[test]
    fn a_weekly_rule_keeps_its_weekday_across_a_month_boundary() {
        let ana = Uuid::new_v4();
        // 2026-01-26 is a Monday; the month turns while it repeats.
        let rule = entry(
            ana,
            date("2026-01-26"),
            EntryKind::Rest,
            Frequency::Weekly,
            None,
            true,
        );
        for (day, expected) in [
            ("2026-01-26", true),
            ("2026-01-27", false),
            ("2026-02-02", true),
            ("2026-02-09", true),
            ("2026-03-02", true),
            ("2026-03-03", false),
        ] {
            assert_eq!(rule.recurs_on(date(day)), expected, "{day}");
        }
    }

    #[test]
    fn a_single_day_rule_falls_only_on_its_own_date() {
        let ana = Uuid::new_v4();
        let rule = entry(
            ana,
            date("2026-12-09"),
            EntryKind::Rest,
            Frequency::Once,
            None,
            true,
        );
        assert!(rule.recurs_on(date("2026-12-09")));
        for day in ["2026-12-08", "2026-12-10", "2026-12-16"] {
            assert!(!rule.recurs_on(date(day)), "{day}");
        }
    }

    fn cycle(name: &str) -> Vec<PatternDay> {
        // A three-day cycle: worked, rest, worked.
        vec![
            worked(name, "09:00", "17:00"),
            PatternDay::rest(),
            worked(name, "09:00", "17:00"),
        ]
    }

    fn assignment(
        employee_id: Uuid,
        start: NaiveDate,
        days: Vec<PatternDay>,
        repeat: bool,
        until: Option<NaiveDate>,
    ) -> PatternAssignment {
        PatternAssignment {
            id: Uuid::new_v4(),
            employee_id,
            pattern_id: Uuid::new_v4(),
            pattern_name: "Rotativa".into(),
            start,
            cycle: days,
            repeat,
            until,
            include_holidays: false,
            published: true,
            removes: false,
        }
    }

    #[test]
    fn a_repeating_pattern_walks_its_cycle_and_starts_it_again() {
        let ana = Uuid::new_v4();
        let pattern = assignment(ana, date("2026-12-28"), cycle("Mañana"), true, None);
        let worked_days: Vec<NaiveDate> = (0..10)
            .filter_map(|offset| date("2026-12-28").checked_add_days(Days::new(offset)))
            .filter(|day| pattern.day_on(*day).is_some_and(|day| !day.is_rest()))
            .collect();
        assert_eq!(
            worked_days,
            vec![
                date("2026-12-28"),
                date("2026-12-30"),
                date("2026-12-31"),
                date("2027-01-02"),
                date("2027-01-03"),
                date("2027-01-05"),
                date("2027-01-06"),
            ]
        );
        assert!(pattern.day_on(date("2026-12-29")).unwrap().is_rest());
        // Before the start and after the end there is no day at all.
        assert!(pattern.day_on(date("2026-12-27")).is_none());
        let ended = assignment(
            ana,
            date("2026-12-28"),
            cycle("Mañana"),
            true,
            Some(date("2026-12-30")),
        );
        assert!(ended.day_on(date("2026-12-30")).is_some());
        assert!(ended.day_on(date("2026-12-31")).is_none());
    }

    #[test]
    fn a_pattern_without_repetition_assigns_only_its_first_cycle() {
        let ana = Uuid::new_v4();
        let pattern = assignment(ana, date("2026-12-28"), cycle("Mañana"), false, None);
        for day in ["2026-12-28", "2026-12-29", "2026-12-30"] {
            assert!(pattern.day_on(date(day)).is_some(), "{day}");
        }
        for day in ["2026-12-31", "2027-01-01"] {
            assert!(pattern.day_on(date(day)).is_none(), "{day}");
        }
    }

    // -----------------------------------------------------------------------
    // Precedence
    // -----------------------------------------------------------------------

    fn day_facts<'a>(
        day: NaiveDate,
        entries: &'a [ShiftEntry],
        patterns: &'a [PatternAssignment],
    ) -> DayFacts<'a> {
        DayFacts {
            date: day,
            holiday: None,
            on_leave: false,
            entries,
            patterns,
        }
    }

    #[test]
    fn a_manual_entry_of_the_date_wins_over_the_pattern() {
        let ana = Uuid::new_v4();
        let day = date("2026-12-29");
        let pattern = assignment(ana, date("2026-12-28"), cycle("Mañana"), true, None);
        let mut manual = entry(ana, day, EntryKind::Shift, Frequency::Once, None, true);
        manual.shift = Some(shift("Tarde", "warning", &[("13:00", "21:00")]));

        let entries = [manual.clone()];
        let patterns = [pattern.clone()];
        // The manual shift wins over the shift the pattern has that day.
        let resolved = resolve(ana, &day_facts(day, &entries, &patterns));
        assert_eq!(resolved.source, Source::Manual);
        assert_eq!(resolved.shifts.len(), 1);
        assert_eq!(resolved.shifts[0].name, "Tarde");
        assert_eq!(resolved.minutes(), 480);
        assert!(!resolved.rest);

        // A rest day wins over the pattern's shift too…
        let rest = [entry(
            ana,
            date("2026-12-28"),
            EntryKind::Rest,
            Frequency::Once,
            None,
            true,
        )];
        let resolved = resolve(ana, &day_facts(date("2026-12-28"), &rest, &patterns));
        assert_eq!(resolved.source, Source::Manual);
        assert!(resolved.rest);
        assert!(resolved.shifts.is_empty());

        // …and so does an explicitly empty one.
        let empty = [entry(
            ana,
            date("2026-12-28"),
            EntryKind::Empty,
            Frequency::Once,
            None,
            true,
        )];
        let resolved = resolve(ana, &day_facts(date("2026-12-28"), &empty, &patterns));
        assert_eq!(resolved.source, Source::Manual);
        assert!(resolved.is_empty());
        assert!(!resolved.rest);
    }

    #[test]
    fn without_a_manual_entry_the_pattern_resolves_the_day() {
        let ana = Uuid::new_v4();
        let pattern = assignment(
            ana,
            date("2026-12-28"),
            cycle("Mañana"),
            true,
            Some(date("2027-01-31")),
        );
        let patterns = [pattern];
        let worked_day = resolve(ana, &day_facts(date("2026-12-28"), &[], &patterns));
        assert_eq!(worked_day.source, Source::Pattern);
        assert_eq!(worked_day.shifts[0].name, "Mañana");
        assert_eq!(worked_day.minutes(), 480);
        let rest_day = resolve(ana, &day_facts(date("2026-12-29"), &[], &patterns));
        assert_eq!(rest_day.source, Source::Pattern);
        assert!(rest_day.rest);
        // Past the end of the assignment nothing is scheduled.
        let none = resolve(ana, &day_facts(date("2030-01-01"), &[], &patterns));
        assert_eq!(none.source, Source::None);
        assert!(none.is_empty());
    }

    #[test]
    fn a_night_shift_keeps_every_range_and_counts_its_hours_across_midnight() {
        let ana = Uuid::new_v4();
        let day = date("2026-12-31");
        let mut night = entry(ana, day, EntryKind::Shift, Frequency::Daily, None, true);
        night.shift = Some(shift(
            "Noche",
            "neutral",
            &[("22:00", "02:00"), ("03:00", "06:00")],
        ));
        let entries = [night];
        // The rule repeats every day, also across the month boundary.
        let new_year = resolve(ana, &day_facts(date("2027-01-01"), &entries, &[]));
        assert_eq!(new_year.source, Source::Manual);
        assert_eq!(new_year.shifts[0].ranges.0.len(), 2);
        assert_eq!(
            new_year.shifts[0].ranges.label(),
            "22:00 a 02:00 y 03:00 a 06:00"
        );
        assert_eq!(new_year.minutes(), 7 * 60);
    }

    // -----------------------------------------------------------------------
    // Holidays
    // -----------------------------------------------------------------------

    #[test]
    fn a_holiday_skips_the_entry_unless_it_includes_holidays() {
        let ana = Uuid::new_v4();
        let day = date("2026-12-25");
        let mut off = entry(ana, day, EntryKind::Shift, Frequency::Once, None, false);
        off.shift = Some(shift("Mañana", "brand", &[("09:00", "17:00")]));
        let entries = [off.clone()];

        let mut case = day_facts(day, &entries, &[]);
        case.holiday = Some("Navidad");
        let skipped = resolve(ana, &case);
        assert!(skipped.is_empty(), "the holiday skips the occurrence");
        assert_eq!(skipped.holiday.as_deref(), Some("Navidad"));

        let included = [ShiftEntry {
            include_holidays: true,
            ..off
        }];
        let mut case = day_facts(day, &included, &[]);
        case.holiday = Some("Navidad");
        let worked = resolve(ana, &case);
        assert_eq!(worked.source, Source::Manual);
        assert_eq!(worked.shifts.len(), 1);
    }

    #[test]
    fn a_holiday_skips_the_pattern_unless_it_includes_holidays() {
        let ana = Uuid::new_v4();
        let day = date("2026-12-25");
        let mut pattern = assignment(ana, day, cycle("Mañana"), true, None);
        let patterns = [pattern.clone()];
        let mut case = day_facts(day, &[], &patterns);
        case.holiday = Some("Navidad");
        assert!(resolve(ana, &case).is_empty());

        pattern.include_holidays = true;
        let included = [pattern];
        let mut case = day_facts(day, &[], &included);
        case.holiday = Some("Navidad");
        let worked = resolve(ana, &case);
        assert_eq!(worked.source, Source::Pattern);
        assert_eq!(worked.shifts.len(), 1);
    }

    #[test]
    fn a_skipped_holiday_occurrence_lets_the_next_source_resolve_the_day() {
        let ana = Uuid::new_v4();
        let day = date("2026-12-25");
        let rest = [entry(
            ana,
            day,
            EntryKind::Rest,
            Frequency::Once,
            None,
            false,
        )];
        let mut pattern = assignment(ana, day, cycle("Mañana"), true, None);
        pattern.include_holidays = true;
        let patterns = [pattern];
        let mut case = day_facts(day, &rest, &patterns);
        case.holiday = Some("Navidad");
        let resolved = resolve(ana, &case);
        assert_eq!(resolved.source, Source::Pattern);
        assert_eq!(resolved.shifts.len(), 1, "the pattern includes holidays");
        assert!(!resolved.rest);
    }

    // -----------------------------------------------------------------------
    // Conflicts: the two rules the product defined
    // -----------------------------------------------------------------------

    #[test]
    fn two_overlapping_shifts_of_one_day_are_a_conflict() {
        let ana = Uuid::new_v4();
        let day = date("2026-12-09");
        let mut morning = entry(ana, day, EntryKind::Shift, Frequency::Once, None, true);
        morning.shift = Some(shift("Mañana", "brand", &[("09:00", "13:00")]));
        let mut overlapping = entry(ana, day, EntryKind::Shift, Frequency::Once, None, true);
        overlapping.shift = Some(shift("Tarde", "warning", &[("12:00", "18:00")]));
        let entries = [morning.clone(), overlapping];
        assert_eq!(
            resolve(ana, &day_facts(day, &entries, &[])).conflicts,
            vec![Conflict::Overlap]
        );

        // A night shift and an afternoon one do not overlap.
        let mut night = entry(ana, day, EntryKind::Shift, Frequency::Once, None, true);
        night.shift = Some(shift("Noche", "neutral", &[("22:00", "02:00")]));
        let entries = [morning, night];
        assert!(resolve(ana, &day_facts(day, &entries, &[]))
            .conflicts
            .is_empty());

        // Ranges that only touch do not overlap either.
        let mut touching = entry(ana, day, EntryKind::Shift, Frequency::Once, None, true);
        touching.shift = Some(shift("Mediodía", "success", &[("13:00", "17:00")]));
        let mut morning = entry(ana, day, EntryKind::Shift, Frequency::Once, None, true);
        morning.shift = Some(shift("Mañana", "brand", &[("09:00", "13:00")]));
        let entries = [morning, touching];
        assert!(resolve(ana, &day_facts(day, &entries, &[]))
            .conflicts
            .is_empty());
    }

    #[test]
    fn a_shift_on_a_day_with_an_approved_leave_is_a_conflict() {
        let ana = Uuid::new_v4();
        let day = date("2026-12-09");
        let pattern = assignment(ana, date("2026-12-07"), cycle("Mañana"), true, None);
        let patterns = [pattern];
        let mut case = day_facts(day, &[], &patterns);
        assert!(resolve(ana, &case).conflicts.is_empty());
        case.on_leave = true;
        assert_eq!(resolve(ana, &case).conflicts, vec![Conflict::ApprovedLeave]);
        // A rest day with an approved leave conflicts with nothing.
        let mut resting = case;
        resting.date = date("2026-12-08");
        let resolved = resolve(ana, &resting);
        assert!(resolved.rest);
        assert!(resolved.conflicts.is_empty());
    }

    #[test]
    fn two_patterns_that_land_the_same_day_are_a_conflict_only_when_they_overlap() {
        let ana = Uuid::new_v4();
        let day = date("2026-12-09");
        let first = assignment(
            ana,
            day,
            vec![worked("Mañana", "09:00", "13:00")],
            false,
            None,
        );
        let second = assignment(
            ana,
            day,
            vec![worked("Tarde", "13:00", "17:00")],
            false,
            None,
        );
        let patterns = [first.clone(), second];
        let resolved = resolve(ana, &day_facts(day, &[], &patterns));
        assert_eq!(resolved.shifts.len(), 2);
        assert!(resolved.conflicts.is_empty(), "they only touch");

        let overlapping = assignment(
            ana,
            day,
            vec![worked("Tarde", "12:00", "18:00")],
            false,
            None,
        );
        let patterns = [first, overlapping];
        assert_eq!(
            resolve(ana, &day_facts(day, &[], &patterns)).conflicts,
            vec![Conflict::Overlap]
        );
    }

    // -----------------------------------------------------------------------
    // Drafts
    // -----------------------------------------------------------------------

    #[test]
    fn an_unpublished_entry_marks_the_day_as_a_draft() {
        let ana = Uuid::new_v4();
        let day = date("2026-12-09");
        let mut draft = entry(ana, day, EntryKind::Shift, Frequency::Once, None, true);
        draft.shift = Some(shift("Mañana", "brand", &[("09:00", "17:00")]));
        draft.published = false;
        let entries = [draft];
        assert!(resolve(ana, &day_facts(day, &entries, &[])).draft);

        let pattern = assignment(ana, day, cycle("Mañana"), true, None);
        let mut pattern = pattern;
        pattern.published = false;
        let patterns = [pattern];
        assert!(resolve(ana, &day_facts(day, &[], &patterns)).draft);
    }
}
