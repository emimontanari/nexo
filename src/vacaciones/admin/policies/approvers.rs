//! What the "Aprobadores" card (S8 of `odd/tasks/vacaciones-cierre.md`)
//! exchanges with its server fns, the checks of its values (shared by the
//! forms and the server, which has the last word) and its messages.
//!
//! Two lists share the card: the rules (who approves for a person or for an
//! área, one per target) and the substitutes (who covers an approver, from
//! which day to which one).

use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::limits::DATES_ORDER;
use super::types::OPTION_INVALID;

/// The scope of a rule: a person.
pub const PERSON: &str = "employee";
/// The scope of a rule: an área (a department).
pub const AREA: &str = "department";
/// The two scopes, in the order the form offers them.
pub const SCOPES: [(&str, &str); 2] = [(PERSON, "Una persona"), (AREA, "Un área")];

/// A rule without a target, or one that is neither a person nor an área.
pub const TARGET_REQUIRED: &str = "Elegí a quién le vas a fijar el aprobador.";
/// A target that is not (or no longer) one of the company's.
pub const TARGET_UNKNOWN: &str = "Esa persona o área ya no existe. Volvé a cargar la página.";
/// An approver that is not a leader or an admin of the company with an
/// active legajo: nobody who could not decide it.
pub const APPROVER_INVALID: &str = "Elegí a quién aprueba: un líder o un admin de la empresa.";
/// A target that already has a rule.
pub const RULE_EXISTS: &str = "Esa persona o área ya tiene un aprobador. Eliminá el que tiene.";
/// A rule that is not (or no longer) one of the company's.
pub const RULE_UNKNOWN: &str = "Ese aprobador ya no existe. Volvé a cargar la página.";
/// A substitute equal to the approver they cover.
pub const SAME_PERSON: &str = "El sustituto tiene que ser otra persona.";
/// A substitute that is not (or no longer) one of the company's.
pub const SUBSTITUTE_UNKNOWN: &str = "Esa sustitución ya no existe. Volvé a cargar la página.";
/// A substitution whose two dates are missing.
pub const SUBSTITUTE_DATES: &str = "Elegí desde y hasta cuándo lo cubre.";
/// The longest name kept in a history row.
const LOG_MAX: usize = 120;

/// One user an approver can be chosen among: their account and the name
/// the card shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApproverOption {
    pub id: Uuid,
    pub name: String,
}

/// One person (their legajo) or área (a department) a rule can target.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetOption {
    pub id: Uuid,
    pub name: String,
}

/// A stored rule as the table lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApproverRuleRow {
    pub id: Uuid,
    /// [`PERSON`] or [`AREA`].
    pub scope: String,
    /// The person or the área, by name.
    pub target: String,
    /// Who approves for it, by name.
    pub approver: String,
}

/// A rule as the form sends it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApproverRuleInput {
    pub scope: String,
    /// Legajo id or department id, as text.
    pub target: String,
    /// Account id, as text.
    pub approver: String,
}

/// A checked rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ApproverRule {
    /// A person's rule (`true`) or an área's.
    pub person: bool,
    pub target: Uuid,
    pub approver: Uuid,
}

impl ApproverRuleInput {
    /// The rule, or the first problem the form can already tell: a scope
    /// outside the two, a missing or malformed target, a missing approver.
    pub fn parse(&self) -> Result<ApproverRule, &'static str> {
        let person = match self.scope.trim() {
            PERSON => true,
            AREA => false,
            _ => return Err(OPTION_INVALID),
        };
        let target = Uuid::parse_str(self.target.trim()).map_err(|_| TARGET_REQUIRED)?;
        let approver = Uuid::parse_str(self.approver.trim()).map_err(|_| APPROVER_INVALID)?;
        Ok(ApproverRule {
            person,
            target,
            approver,
        })
    }
}

/// "Vigente": today is inside the range.
pub const STANDING: &str = "vigente";
/// "Vencida": the range ended.
pub const ENDED: &str = "vencida";
/// "Programada": the range starts later.
pub const UPCOMING: &str = "programada";

/// Whether a substitution is [`STANDING`], [`ENDED`] or [`UPCOMING`] on
/// `today`, both ends included.
pub fn state_of(today: NaiveDate, from: NaiveDate, to: NaiveDate) -> &'static str {
    if today > to {
        ENDED
    } else if today < from {
        UPCOMING
    } else {
        STANDING
    }
}

/// How the table says a substitution's state.
pub fn state_label(state: &str) -> &'static str {
    match state {
        STANDING => "Vigente",
        ENDED => "Vencida",
        _ => "Programada",
    }
}

/// A stored substitution as the table lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubstituteRow {
    pub id: Uuid,
    /// Who is covered.
    pub approver: String,
    /// Who covers them.
    pub substitute: String,
    pub from: NaiveDate,
    pub to: NaiveDate,
    /// [`STANDING`], [`ENDED`] or [`UPCOMING`] (`state_label`).
    pub state: String,
}

/// A substitution as the form sends it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubstituteInput {
    /// Account id of the covered approver, as text.
    pub approver: String,
    /// Account id of the substitute, as text.
    pub substitute: String,
    /// ISO date (`aaaa-mm-dd`).
    pub from: String,
    pub to: String,
}

/// A checked substitution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Substitute {
    pub approver: Uuid,
    pub substitute: Uuid,
    pub from: NaiveDate,
    pub to: NaiveDate,
}

impl SubstituteInput {
    /// The substitution, or the first problem: a missing approver or
    /// substitute, the same account twice, a missing date, dates out of
    /// order ([`DATES_ORDER`], the blocked dates' message).
    pub fn parse(&self) -> Result<Substitute, &'static str> {
        let approver = Uuid::parse_str(self.approver.trim()).map_err(|_| APPROVER_INVALID)?;
        let substitute = Uuid::parse_str(self.substitute.trim()).map_err(|_| APPROVER_INVALID)?;
        if approver == substitute {
            return Err(SAME_PERSON);
        }
        let day = |text: &str| NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d").ok();
        let (Some(from), Some(to)) = (day(&self.from), day(&self.to)) else {
            return Err(SUBSTITUTE_DATES);
        };
        if to < from {
            return Err(DATES_ORDER);
        }
        Ok(Substitute {
            approver,
            substitute,
            from,
            to,
        })
    }
}

/// "1/12/2026": a day as the card and the history say it.
pub fn full_day(day: NaiveDate) -> String {
    format!("{}/{}/{}", day.day(), day.month(), day.year())
}

/// The history's value of a rule: who approves for the target.
pub fn rule_value(approver: &str) -> String {
    clipped(approver)
}

/// The history's value of a substitution: "Por Pedro Prueba, del 1/12/2026
/// al 5/12/2026".
pub fn substitute_value(substitute: &str, from: NaiveDate, to: NaiveDate) -> String {
    clipped(&format!(
        "Por {substitute}, del {} al {}",
        full_day(from),
        full_day(to)
    ))
}

/// `text` as a history row keeps it.
fn clipped(text: &str) -> String {
    text.chars().take(LOG_MAX).collect()
}

/// The history field of a rule for `target`.
pub fn rule_field(target: &str) -> String {
    format!("approver_rule:{}", clipped(target))
}

/// The history field of `approver`'s substitutions.
pub fn substitute_field(approver: &str) -> String {
    format!("approver_substitute:{}", clipped(approver))
}
