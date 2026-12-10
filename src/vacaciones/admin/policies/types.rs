//! What the "Políticas" tab and its server fns exchange, the checks of the
//! request rules (shared by the form and the server, which has the last
//! word) and every message and label the tab shows.

use serde::{Deserialize, Serialize};

use crate::leaves::policy::{CarryOver, FirstYear, MonthDay};
use crate::leaves::rules::{
    month_day_exists, Choice, RequestRules, RuleLevel, MIN_STRETCH_MAX, NOTICE_MAX,
};
use crate::leaves::warnings::month_day_text;

/// A level, rule or zone outside the closed lists.
pub const OPTION_INVALID: &str = "Elegí una de las opciones de la lista.";
/// Shortest stretch not a whole number from 1 to [`MIN_STRETCH_MAX`].
pub const MIN_STRETCH_INVALID: &str = "El tramo mínimo tiene que ser un número de 1 a 35 días.";
/// Notice not a whole number from 0 to [`NOTICE_MAX`].
pub const NOTICE_INVALID: &str = "La anticipación tiene que ser un número de 0 a 365 días.";
/// The help under the shortest stretch, 1 to [`MIN_STRETCH_MAX`]. The
/// numbers of these texts are tied to the constants by a test
/// (`view_tests::the_bounds_texts_follow_the_limits`).
pub const MIN_STRETCH_HELP: &str = "De 1 a 35.";
/// The help under the notice, 0 to [`NOTICE_MAX`].
pub const NOTICE_HELP: &str = "De 0 a 365.";
/// A window day that no month has (31/4, 30/2, 13/1…).
pub const WINDOW_INVALID: &str = "Revisá las fechas de la ventana: ese día no existe.";
/// A zone Postgres does not know, or one without a region.
pub const ZONE_INVALID: &str = "Elegí una zona horaria de la lista.";
/// What a section says after saving.
pub const SAVED: &str = "Listo, guardamos los cambios.";

/// The balance rules as codes ([`Choice::code`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BalanceValues {
    pub carry_over: String,
    pub first_year: String,
}

/// The request rules as the form edits them: codes and the text of each
/// number, checked by [`RequestRulesInput::parse`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestRulesInput {
    pub monday: String,
    pub min_stretch: String,
    pub min_stretch_days: String,
    pub window: String,
    pub window_from_day: String,
    pub window_from_month: String,
    pub window_to_day: String,
    pub window_to_month: String,
    pub notice: String,
    pub notice_days: String,
}

impl From<RequestRules> for RequestRulesInput {
    fn from(rules: RequestRules) -> Self {
        RequestRulesInput {
            monday: rules.monday.code().into(),
            min_stretch: rules.min_stretch.code().into(),
            min_stretch_days: rules.min_stretch_days.to_string(),
            window: rules.window.code().into(),
            window_from_day: rules.window_from.day.to_string(),
            window_from_month: rules.window_from.month.to_string(),
            window_to_day: rules.window_to.day.to_string(),
            window_to_month: rules.window_to.month.to_string(),
            notice: rules.notice.code().into(),
            notice_days: rules.notice_days.to_string(),
        }
    }
}

fn level(code: &str) -> Result<RuleLevel, &'static str> {
    RuleLevel::parse(code.trim()).ok_or(OPTION_INVALID)
}

fn number(
    text: &str,
    range: std::ops::RangeInclusive<i64>,
    error: &'static str,
) -> Result<i64, &'static str> {
    text.trim()
        .parse::<i64>()
        .ok()
        .filter(|n| range.contains(n))
        .ok_or(error)
}

fn month_day(day: &str, month: &str) -> Result<MonthDay, &'static str> {
    let part = |text: &str| text.trim().parse::<u32>().map_err(|_| WINDOW_INVALID);
    let date = MonthDay {
        month: part(month)?,
        day: part(day)?,
    };
    month_day_exists(date).then_some(date).ok_or(WINDOW_INVALID)
}

impl RequestRulesInput {
    /// The rules, or the first problem: a level outside the list, a
    /// stretch outside 1..=35, a notice outside 0..=365, a window day that
    /// does not exist.
    pub fn parse(&self) -> Result<RequestRules, &'static str> {
        Ok(RequestRules {
            monday: level(&self.monday)?,
            min_stretch: level(&self.min_stretch)?,
            min_stretch_days: number(
                &self.min_stretch_days,
                1..=MIN_STRETCH_MAX,
                MIN_STRETCH_INVALID,
            )?,
            window: level(&self.window)?,
            window_from: month_day(&self.window_from_day, &self.window_from_month)?,
            window_to: month_day(&self.window_to_day, &self.window_to_month)?,
            notice: level(&self.notice)?,
            notice_days: number(&self.notice_days, 0..=NOTICE_MAX, NOTICE_INVALID)?,
        })
    }
}

/// One saved change, as the history lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeEntry {
    /// Who saved it (name, else e-mail).
    pub who: String,
    /// "08/12/2026 14:05", in the company's zone.
    pub when: String,
    /// Stored key of the value ([`field_label`]).
    pub field: String,
    /// The period a balance rule takes effect in.
    pub from_period: Option<i32>,
    pub old_value: String,
    pub new_value: String,
}

/// Everything the tab shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyPage {
    /// The vacation period in force.
    pub current_period: i32,
    /// The balance rules of the period in force.
    pub balance_now: BalanceValues,
    /// The period since which today's carry-over rule rules; `None`: the
    /// law's value (no stored row applies).
    pub carry_over_since: Option<i32>,
    /// Likewise for the first-year rule.
    pub first_year_since: Option<i32>,
    /// The ones of the next period, when a saved change differs.
    pub pending: Option<BalanceValues>,
    pub rules: RequestRulesInput,
    pub time_zone: String,
    /// The zones the company can choose, its own first.
    pub zones: Vec<String>,
    /// Newest first, at most [`HISTORY_MAX`].
    pub history: Vec<ChangeEntry>,
    /// Every área of the company with its cap (S6), by name.
    #[serde(default)]
    pub quotas: Vec<super::limits::AreaQuotaRow>,
    /// The company's blocked periods (S7), by start.
    #[serde(default)]
    pub blocked: Vec<super::limits::BlockedDateRow>,
    /// The company's holidays around the year in force (S8).
    #[serde(default)]
    pub holidays: super::holiday_types::HolidayYears,
    /// The approver rules (S8 of `odd/tasks/vacaciones-cierre.md`), by
    /// target.
    #[serde(default)]
    pub approver_rules: Vec<super::approvers::ApproverRuleRow>,
    /// The substitutions, the latest range first.
    #[serde(default)]
    pub substitutes: Vec<super::approvers::SubstituteRow>,
    /// The people a rule can target.
    #[serde(default)]
    pub people: Vec<super::approvers::TargetOption>,
    /// The áreas a rule can target.
    #[serde(default)]
    pub areas: Vec<super::approvers::TargetOption>,
    /// The users a rule or a substitution can name: leaders and admins
    /// whose legajo is active (or who have none).
    #[serde(default)]
    pub approvers: Vec<super::approvers::ApproverOption>,
    /// The company's hours bank switch (S3 of
    /// `odd/tasks/licencias-referencia.md`).
    #[serde(default)]
    pub hours_bank: bool,
    /// The company's latest hours-bank movements, newest first.
    #[serde(default)]
    pub hours_movements: Vec<crate::leaves::hours::CompanyHoursMovement>,
}

/// How many changes the history shows.
pub const HISTORY_MAX: i64 = 50;

/// The history field of the hours bank switch (S3 of
/// `odd/tasks/licencias-referencia.md`).
pub const HOURS_BANK_FIELD: &str = "hours_bank";

/// What the history calls a stored field.
pub fn field_label(field: &str, from_period: Option<i32>) -> String {
    if let Some(area) = field.strip_prefix("area_quota:") {
        return format!("Cupo de {area}");
    }
    if let Some(target) = field.strip_prefix("approver_rule:") {
        return format!("Aprobador de {target}");
    }
    if let Some(approver) = field.strip_prefix("approver_substitute:") {
        return format!("Sustitución de {approver}");
    }
    if let Some(person) = field.strip_prefix("hours_extra:") {
        return format!("Horas extra de {person}");
    }
    if let Some(label) = super::holiday_types::holiday_field_label(field) {
        return label;
    }
    let name = match field {
        "carry_over" => "Arrastre de días",
        "first_year" => "Primer año",
        "monday" => "Empezar un lunes",
        "min_stretch" => "Tramo mínimo",
        "min_stretch_days" => "Tramo mínimo (días)",
        "window" => "Ventana habitual",
        "window_from" => "Ventana habitual (desde)",
        "window_to" => "Ventana habitual (hasta)",
        "notice" => "Anticipación mínima",
        "notice_days" => "Anticipación mínima (días)",
        "time_zone" => "Zona horaria",
        "hours_bank" => "Bolsa de horas",
        "blocked_date" => "Fecha bloqueada",
        "sheet_balances" => "Planilla de saldos iniciales",
        "sheet_absences" => "Planilla de vacaciones ya otorgadas",
        other => other,
    };
    match from_period {
        Some(period) => format!("{name} (desde el período {period})"),
        None => name.to_owned(),
    }
}

/// A stored value in words: "Avisa", "7 días", "1 de octubre"…
pub fn value_label(field: &str, value: &str) -> String {
    if field.starts_with("area_quota:") && value.is_empty() {
        return "sin tope".to_owned();
    }
    let holiday = field.starts_with(super::holiday_types::HOLIDAY_FIELD);
    if (field == "blocked_date" || holiday) && value.is_empty() {
        return "—".to_owned();
    }
    if field.starts_with("approver_rule:") && value.is_empty() {
        return "—".to_owned();
    }
    if field.starts_with("approver_substitute:") && value.is_empty() {
        return "—".to_owned();
    }
    if field.starts_with("sheet_") && value.is_empty() {
        return "—".to_owned();
    }
    if field == HOURS_BANK_FIELD {
        return match value {
            "on" => "Activada",
            "off" => "Desactivada",
            _ => value,
        }
        .to_owned();
    }
    let named = match field {
        "carry_over" => CarryOver::parse(value).map(Choice::label),
        "first_year" => FirstYear::parse(value).map(Choice::label),
        "monday" | "min_stretch" | "window" | "notice" => {
            RuleLevel::parse(value).map(Choice::label)
        }
        _ => None,
    };
    if let Some(label) = named {
        return label.to_owned();
    }
    match field {
        "min_stretch_days" | "notice_days" => match value.parse::<i64>() {
            Ok(1) => "1 día".to_owned(),
            Ok(n) => format!("{n} días"),
            Err(_) => value.to_owned(),
        },
        "window_from" | "window_to" => stored_month_day(value)
            .map(month_day_text)
            .unwrap_or_else(|| value.to_owned()),
        _ => value.to_owned(),
    }
}

/// "10-01" as stored in the history.
pub fn month_day_code(day: MonthDay) -> String {
    format!("{:02}-{:02}", day.month, day.day)
}

fn stored_month_day(value: &str) -> Option<MonthDay> {
    let (month, day) = value.split_once('-')?;
    Some(MonthDay {
        month: month.parse().ok()?,
        day: day.parse().ok()?,
    })
}
