//! RR.HH.'s exception (S9 of `odd/tasks/politicas-empresa.md`, migration
//! 0019): whoever holds `vacaciones.cargar_excepcion` over the person
//! (an admin, anyone of the company; Líder, when the company grants it,
//! their direct reports: T9 of `odd/tasks/usuarios-roles-ajustes.md`),
//! requesting for someone else ("Solicitar por alguien"), may load a
//! request that a blocking rule or blocked date refuses, with a reason.
//! The request keeps who, when and why; it still waits for its approval,
//! which checks the balance as always. Nobody else can: the person, a
//! leader without the permission and anyone on their own legajo are
//! refused as before, whatever they send.

/// Longest reason, in characters.
pub const EXCEPTION_REASON_MAX: usize = 300;

/// The error of an empty reason.
pub const NO_EXCEPTION_REASON: &str = "Escribí el motivo de la excepción.";

/// The error of a reason over [`EXCEPTION_REASON_MAX`].
pub const EXCEPTION_REASON_TOO_LONG: &str =
    "El motivo de la excepción puede tener hasta 300 caracteres.";

/// The error of a grant whose author is no user of the request's company
/// (unreachable from a session: the author is the caller).
pub const EXCEPTION_DENIED: &str = "No tenés permisos para esta acción.";

/// The reason as stored (trimmed), or why it cannot be.
pub fn exception_reason(raw: &str) -> Result<String, &'static str> {
    let reason = raw.trim();
    if reason.is_empty() {
        Err(NO_EXCEPTION_REASON)
    } else if reason.chars().count() > EXCEPTION_REASON_MAX {
        Err(EXCEPTION_REASON_TOO_LONG)
    } else {
        Ok(reason.to_owned())
    }
}

/// Who may load an exception and with which reason, as received (it is
/// only validated when something blocks the request).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExceptionGrant {
    /// The admin's user.
    pub by: uuid::Uuid,
    pub reason: String,
}

/// The grant of a request on behalf of legajo `target` by user `caller`
/// (legajo `caller_legajo`), who `holds` `vacaciones.cargar_excepcion` over
/// the person or not: only with it, and only for someone else. `None` for
/// everyone else, so their `reason` is ignored and the blocking rules
/// refuse them as before.
pub fn grant_for(
    caller: uuid::Uuid,
    holds: bool,
    caller_legajo: Option<uuid::Uuid>,
    target: uuid::Uuid,
    reason: Option<String>,
) -> Option<ExceptionGrant> {
    let allowed = holds && caller_legajo != Some(target);
    reason
        .filter(|_| allowed)
        .map(|reason| ExceptionGrant { by: caller, reason })
}
