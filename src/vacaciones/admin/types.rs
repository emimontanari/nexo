//! What the admin page and its server fns exchange, the rules a name must
//! follow (S2) and every message they show, so the client can put a
//! server error next to the field it is about.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Longest name of a leave type, in characters.
pub const NAME_MAX: usize = 60;

/// Longest policy description of a leave type, in characters (S7 of
/// `odd/tasks/licencias-referencia.md`).
pub const DESCRIPTION_MAX: usize = 1000;

/// Unknown id, malformed id or another tenant's id: one message for all.
pub const NOT_FOUND: &str = "El tipo de licencia no existe.";
/// Blank name.
pub const NAME_REQUIRED: &str = "Escribí un nombre para el tipo de licencia.";
/// Name over [`NAME_MAX`] characters.
pub const NAME_TOO_LONG: &str = "El nombre puede tener hasta 60 caracteres.";
/// Another type of the organization (archived ones included) has it.
pub const NAME_TAKEN: &str = "Ya hay un tipo de licencia con ese nombre.";
/// Icon outside the fixed set.
pub const ICON_INVALID: &str = "Elegí uno de los íconos de la lista.";
/// A unit outside `days` and `hours`.
pub const UNIT_INVALID: &str = "Elegí si este tipo se pide en días o en horas.";
/// A policy description over [`DESCRIPTION_MAX`] characters.
pub const DESCRIPTION_TOO_LONG: &str = "La descripción puede tener hasta 1000 caracteres.";
/// Archiving or deleting the only active type.
pub const LAST_ACTIVE: &str =
    "Tiene que quedar al menos un tipo de licencia activo: creá o reactivá otro antes.";
/// Deleting a type some request uses.
pub const IN_USE: &str = "Este tipo ya tiene solicitudes: archivalo en lugar de eliminarlo.";
/// A new request for an archived type.
pub const ARCHIVED_TYPE: &str = "Ese tipo de licencia ya no está disponible.";
/// Turning off (or archiving, or deleting) the only active type people
/// see (S5, S8 of `odd/tasks/licencias-referencia.md`).
pub const LAST_VISIBLE: &str = "Tiene que quedar al menos una licencia activa: activá otra antes.";
/// A cap level outside "No aplica", "Avisa" and "Impide pedir" (S4).
pub const CAP_LEVEL_INVALID: &str = "Elegí cómo se controla el tope.";
/// A capped type that also deducts from the vacation balance (S4): the
/// cap replaces it.
pub const CAP_DEDUCTS: &str = "Un tipo con tope propio no descuenta del saldo anual: \
     apagá \"Descuenta del saldo anual\" o elegí \"No aplica\" en el tope.";
/// A new request for a type RR.HH. hid (S5 of
/// `odd/tasks/licencias-referencia.md`).
pub const HIDDEN_TYPE: &str = "Ese tipo de licencia no está disponible.";

/// One leave type as the admin page lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdminLeaveType {
    pub id: Uuid,
    pub name: String,
    /// Slug of [`super::icons::LEAVE_ICONS`].
    pub icon: String,
    /// `days` or `hours` (S2 of `odd/tasks/licencias-referencia.md`).
    #[serde(default)]
    pub unit: String,
    pub deducts_balance: bool,
    pub archived: bool,
    /// Requests of any status that use the type.
    pub requests: i64,
    /// Approved requests that use the type (the S5 warning).
    pub approved_requests: i64,
    /// The text behind "Descripción de la política" (S7), when it has one.
    #[serde(default)]
    pub policy_description: Option<String>,
    /// Catalog code (S4: "vacaciones" and "bolsa_horas" carry no cap).
    #[serde(default)]
    pub code: String,
    /// People see it: its card and the request drawer (S5).
    #[serde(default)]
    pub visible: bool,
    /// The cap's level code: `off`, `warn` or `block` (S4).
    #[serde(default)]
    pub cap_level: String,
    /// The cap in the type's unit, kept while the level is `off`.
    #[serde(default)]
    pub cap_amount: Option<i64>,
    /// The hours-bank type while the company's hours bank is off in
    /// Políticas: nobody gets it, whatever `visible` says (S9).
    #[serde(default)]
    pub no_effect: bool,
}

/// The editor's values (create and update).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeaveTypeInput {
    pub name: String,
    pub icon: String,
    /// `days` or `hours`.
    #[serde(default)]
    pub unit: String,
    pub deducts_balance: bool,
    /// The policy description as typed (blank: none).
    #[serde(default)]
    pub policy_description: String,
    /// The cap's level code (`off` when empty, S4).
    #[serde(default)]
    pub cap_level: String,
    /// The cap as typed; ignored while the level is `off`.
    #[serde(default)]
    pub cap_amount: String,
}

/// The name as stored: trimmed, required and at most [`NAME_MAX`]
/// characters. The error is the field's message.
pub fn normalize_name(raw: &str) -> Result<String, &'static str> {
    let name = raw.trim();
    if name.is_empty() {
        Err(NAME_REQUIRED)
    } else if name.chars().count() > NAME_MAX {
        Err(NAME_TOO_LONG)
    } else {
        Ok(name.to_owned())
    }
}

/// The policy description as stored: trimmed, `None` when blank, at most
/// [`DESCRIPTION_MAX`] characters (line breaks inside are kept).
pub fn normalize_description(raw: &str) -> Result<Option<String>, &'static str> {
    let text = raw.trim();
    if text.is_empty() {
        Ok(None)
    } else if text.chars().count() > DESCRIPTION_MAX {
        Err(DESCRIPTION_TOO_LONG)
    } else {
        Ok(Some(text.to_owned()))
    }
}

/// The stored unit of `raw`: `days` or `hours` (an empty value is `days`,
/// as a form that predates the column sends).
pub fn normalize_unit(raw: &str) -> Result<String, &'static str> {
    match raw.trim() {
        "" | crate::leaves::hours::UNIT_DAYS => Ok(crate::leaves::hours::UNIT_DAYS.to_owned()),
        crate::leaves::hours::UNIT_HOURS => Ok(crate::leaves::hours::UNIT_HOURS.to_owned()),
        _ => Err(UNIT_INVALID),
    }
}

/// The catalog code of a new type: its name in lowercase ASCII, Spanish
/// accents dropped, any other run of characters as one `-` (`tipo` when
/// nothing is left). The caller adds a suffix on collision.
pub fn code_slug(name: &str) -> String {
    let mut slug = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        let c = match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            other => other,
        };
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_end_matches('-');
    if slug.is_empty() {
        "tipo".to_owned()
    } else {
        slug.to_owned()
    }
}

/// The S5 warning, when the editor changes the balance rule of a type
/// with approved requests.
pub fn balance_warning(approved: i64) -> String {
    if approved == 1 {
        "Hay 1 solicitud aprobada de este tipo: el saldo de esa persona va a cambiar.".to_owned()
    } else {
        format!(
            "Hay {approved} solicitudes aprobadas de este tipo: el saldo de esas personas va a cambiar."
        )
    }
}

/// "N solicitudes" on a card.
pub fn requests_label(count: i64) -> String {
    if count == 1 {
        "1 solicitud".to_owned()
    } else {
        format!("{count} solicitudes")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_trimmed_required_and_capped_at_sixty_characters() {
        assert_eq!(normalize_name("  Mudanza \n"), Ok("Mudanza".into()));
        assert_eq!(normalize_name(""), Err(NAME_REQUIRED));
        assert_eq!(normalize_name("   \t"), Err(NAME_REQUIRED));
        // Characters, not bytes: 60 accented letters fit, 61 do not.
        let sixty = "á".repeat(60);
        assert_eq!(normalize_name(&format!(" {sixty} ")), Ok(sixty.clone()));
        assert_eq!(normalize_name(&format!("{sixty}a")), Err(NAME_TOO_LONG));
    }

    #[test]
    fn codes_are_ascii_slugs_of_the_name() {
        assert_eq!(code_slug("Día de cumpleaños"), "dia-de-cumpleanos");
        assert_eq!(code_slug("  Examen / Estudio  "), "examen-estudio");
        assert_eq!(code_slug("PATERNIDAD"), "paternidad");
        assert_eq!(code_slug("Ünico Ñandú"), "unico-nandu");
        assert_eq!(code_slug("¡¡!!"), "tipo");
        assert_eq!(code_slug("Licencia 2027"), "licencia-2027");
    }

    #[test]
    fn warning_and_counts_read_in_spanish() {
        assert_eq!(
            balance_warning(3),
            "Hay 3 solicitudes aprobadas de este tipo: el saldo de esas personas va a cambiar."
        );
        assert_eq!(
            balance_warning(1),
            "Hay 1 solicitud aprobada de este tipo: el saldo de esa persona va a cambiar."
        );
        assert_eq!(requests_label(0), "0 solicitudes");
        assert_eq!(requests_label(1), "1 solicitud");
        assert_eq!(requests_label(12), "12 solicitudes");
    }
}
