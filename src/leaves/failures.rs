//! The server's record of failed leave operations (S10 of
//! `odd/tasks/vacaciones-cierre.md`): every server fn of the module
//! passes its result through [`logged`], which writes an unexpected
//! failure (database, connection, internal) to the server log with the
//! operation and the company. A refusal the module gives on purpose
//! (validation, permissions, "ya resuelta") is the user's answer, not a
//! failure: it is not logged.
//!
//! What is logged is the operation, the company id and the error text with
//! quoted values masked: never the request's body nor personal data.

use leptos::prelude::ServerFnError;
use uuid::Uuid;

/// Whether `err` is a refusal given on purpose. The module's refusals are
/// sentences for the user, which start with a capital letter ("No tenés
/// permisos…", "Saldo insuficiente…"); the text of a database or internal
/// error starts in lower case ("error returned from database…", "pool
/// timed out…", "internal: …"), and the other kinds of error are
/// transport failures. The browser tells them apart the same way
/// (`crate::muro::refusal::refused`), where this module does not exist; its
/// tests check that both agree. Its HTTP status comes from its sentence too
/// (`crate::refusals`).
pub fn is_refusal(err: &ServerFnError) -> bool {
    match err {
        ServerFnError::ServerError(message) => {
            message.chars().next().is_some_and(char::is_uppercase)
        }
        _ => false,
    }
}

/// `text` with every quoted value masked, keeping the quoted names of
/// database objects (letters, digits, `_`, `.`), e.g. a constraint.
pub fn redact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut parts = text.split('"');
    if let Some(first) = parts.next() {
        out.push_str(first);
    }
    let mut quoted = true;
    for part in parts {
        if quoted {
            let name = !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.');
            out.push('"');
            out.push_str(if name { part } else { "…" });
            out.push('"');
        } else {
            out.push_str(part);
        }
        quoted = !quoted;
    }
    out
}

/// The log line of `err` in `operation` for company `tenant`.
pub fn log_line(operation: &str, tenant: Uuid, err: &ServerFnError) -> String {
    let detail = match err {
        ServerFnError::ServerError(message) => message.clone(),
        other => other.to_string(),
    };
    format!(
        "leave operation {operation} failed for organization {tenant}: {}",
        redact(&detail)
    )
}

/// What the user reads instead of an unexpected failure; the detail stays
/// in the server log ([`masked`]).
pub const UNEXPECTED_FAILURE: &str =
    "No pudimos completar la acción. Probá de nuevo en unos minutos.";

/// `result` after [`logged`], with an unexpected failure (database,
/// connection, internal) replaced by [`UNEXPECTED_FAILURE`], so its text
/// never reaches the user; a refusal passes as it is.
pub fn masked<T>(
    operation: &str,
    tenant: Uuid,
    result: Result<T, ServerFnError>,
) -> Result<T, ServerFnError> {
    logged(operation, tenant, result).map_err(|err| {
        if is_refusal(&err) {
            err
        } else {
            ServerFnError::new(UNEXPECTED_FAILURE)
        }
    })
}

/// `result`, after logging it when it is an unexpected failure.
pub fn logged<T>(
    operation: &str,
    tenant: Uuid,
    result: Result<T, ServerFnError>,
) -> Result<T, ServerFnError> {
    if let Err(err) = &result {
        if !is_refusal(err) {
            leptos::logging::error!("{}", log_line(operation, tenant, err));
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(text: &str) -> ServerFnError {
        ServerFnError::new(text)
    }

    #[test]
    fn refusals_are_not_failures() {
        for text in [
            "No tenés permisos para esta acción.",
            "Saldo insuficiente: la solicitud supera los días disponibles del período.",
            "Ya tenés una solicitud para esos días (del 5/1 al 9/1).",
            "Esa persona tiene el legajo inactivo.",
        ] {
            assert!(is_refusal(&server(text)), "{text}");
        }
        for text in [
            "error returned from database: relation \"x\" does not exist",
            "pool timed out while waiting for an open connection",
            "internal: no PgPool in context",
            "",
        ] {
            assert!(!is_refusal(&server(text)), "{text}");
        }
        assert!(!is_refusal(&ServerFnError::Request("x".into())));
    }

    #[test]
    fn masked_keeps_refusals_and_hides_failures() {
        let tenant = Uuid::nil();
        let refusal = "No tenés permisos para esta acción.";
        assert_eq!(
            masked::<()>("start_shift", tenant, Err(server(refusal))),
            Err(server(refusal))
        );
        let raw = "error returned from database: new row for relation \"attendance_events\" \
                   violates check constraint \"attendance_events_kind_check\"";
        assert_eq!(
            masked::<()>("start_shift", tenant, Err(server(raw))),
            Err(server(UNEXPECTED_FAILURE))
        );
        assert!(
            is_refusal(&server(UNEXPECTED_FAILURE)),
            "masking twice is a no-op"
        );
        assert_eq!(masked("start_shift", tenant, Ok(7)), Ok(7));
    }

    #[test]
    fn quoted_values_are_masked_but_names_kept() {
        assert_eq!(
            redact(
                "error returned from database: conflicting key value violates exclusion \
                 constraint \"leave_requests_no_overlap\""
            ),
            "error returned from database: conflicting key value violates exclusion \
             constraint \"leave_requests_no_overlap\""
        );
        assert_eq!(
            redact("invalid input syntax for type uuid: \"ana@empresa.com\""),
            "invalid input syntax for type uuid: \"…\""
        );
        assert_eq!(redact("a \"b c\" d \"e_f\" g"), "a \"…\" d \"e_f\" g");
        assert_eq!(redact("sin comillas"), "sin comillas");
    }

    #[test]
    fn the_line_names_the_operation_and_the_company() {
        let tenant = Uuid::nil();
        let err = server("error returned from database: value \"Ana Ríos\" too long");
        assert_eq!(
            log_line("create_leave_request", tenant, &err),
            "leave operation create_leave_request failed for organization \
             00000000-0000-0000-0000-000000000000: error returned from database: \
             value \"…\" too long"
        );
    }
}
