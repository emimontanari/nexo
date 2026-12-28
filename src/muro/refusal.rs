//! What the Muro and Noticias say when a server function does not answer
//! what was asked: the server's own words when it refused, in Spanish
//! already; and when it could not be reached, or what came back is not one of
//! its refusals, one sentence of ours, never the text of the error.

use leptos::prelude::ServerFnError;

/// What is said when the server did not answer.
pub(crate) const UNREACHED: &str = "No pudimos conectarnos. Revisá tu conexión y volvé a intentar.";

/// What the server says in `err`, when it refused: a sentence, which starts
/// with a capital letter, unlike the text of a failure inside it (as
/// `crate::leaves::failures::is_refusal`, which only the server has).
pub(crate) fn refused(err: &ServerFnError) -> Option<String> {
    match err {
        ServerFnError::ServerError(said) if said.starts_with(char::is_uppercase) => {
            Some(said.clone())
        }
        _ => None,
    }
}

/// Why it could not be done, for who reads it.
pub(crate) fn why(err: &ServerFnError) -> String {
    refused(err).unwrap_or_else(|| UNREACHED.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_keeps_its_words_and_the_rest_is_said_in_ours() {
        for said in [
            "No tenés permisos para esta acción.",
            "La publicación no existe.",
            "El título no puede estar vacío.",
        ] {
            let err = ServerFnError::new(said);
            assert_eq!(refused(&err).as_deref(), Some(said));
            assert_eq!(why(&err), said);
        }
        for err in [
            // Without a connection.
            ServerFnError::Request("TypeError: Failed to fetch".into()),
            // The page of a proxy, not of the server.
            ServerFnError::Deserialization("missing field".into()),
            ServerFnError::MissingArg("kind".into()),
            // The text of a failure inside the server.
            ServerFnError::new("error returned from database: timeout"),
        ] {
            assert_eq!(refused(&err), None, "{err}");
            assert_eq!(
                why(&err),
                "No pudimos conectarnos. Revisá tu conexión y volvé a intentar.",
                "{err}"
            );
        }
    }
}
