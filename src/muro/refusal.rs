//! What the Muro and Noticias say when a server function does not answer
//! what was asked: the server's own words when it refused, in Spanish
//! already; and otherwise one sentence of ours, never the text of the error,
//! which depends on whether the server was reached.

use leptos::prelude::ServerFnError;

/// What is said when the server was not reached.
const NOT_REACHED: &str = "No pudimos conectarnos. Revisá tu conexión y volvé a intentar.";

/// What is said when it was, and failed or answered something else.
const REACHED_AND_FAILED: &str = "Algo falló de nuestro lado. Volvé a intentar en un momento.";

/// What the server says in `err`, when it refused: a sentence, which starts
/// with a capital letter, unlike the text of a failure inside it. The kind of
/// the error does not tell them apart: `?` makes a `ServerError` of a failure
/// of the database too. It is the convention of
/// `crate::leaves::failures::is_refusal`, which only the server has; a test
/// checks that both agree.
pub(crate) fn refused(err: &ServerFnError) -> Option<String> {
    match err {
        ServerFnError::ServerError(said) if said.starts_with(char::is_uppercase) => {
            Some(said.clone())
        }
        _ => None,
    }
}

/// Why it could not be done, for who reads it. Of the kinds of error, only
/// `Request` says that the server was not reached.
pub(crate) fn why(err: &ServerFnError) -> String {
    if let Some(said) = refused(err) {
        return said;
    }
    match err {
        ServerFnError::Request(_) => NOT_REACHED,
        _ => REACHED_AND_FAILED,
    }
    .to_owned()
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
        let unreached = "No pudimos conectarnos. Revisá tu conexión y volvé a intentar.";
        let ours = "Algo falló de nuestro lado. Volvé a intentar en un momento.";
        for (err, said) in [
            (
                ServerFnError::Request("TypeError: Failed to fetch".into()),
                unreached,
            ),
            // The page of a proxy, not of the server.
            (ServerFnError::Deserialization("missing field".into()), ours),
            (ServerFnError::MissingArg("kind".into()), ours),
            // The text of a failure inside the server, whatever it says.
            (
                ServerFnError::new("error returned from database: timeout"),
                ours,
            ),
            (ServerFnError::new("connection refused"), ours),
        ] {
            assert_eq!(refused(&err), None, "{err}");
            assert_eq!(why(&err), said, "{err}");
        }
    }

    /// The server tells its refusals apart to log the rest and hide it; here
    /// they are the same ones.
    #[cfg(feature = "ssr")]
    #[test]
    fn a_refusal_is_what_the_server_takes_for_one() {
        use crate::comms::{COMMENT_NOT_FOUND, NOT_FOUND, OLD_FORM};
        use crate::leaves::failures::{is_refusal, UNEXPECTED_FAILURE};
        use crate::permissions::roles::DENIED;
        for (said, refusal) in [
            (NOT_FOUND, true),
            (COMMENT_NOT_FOUND, true),
            (OLD_FORM, true),
            (DENIED, true),
            (UNEXPECTED_FAILURE, true),
            ("Área inexistente.", true),
            ("error returned from database: timeout", false),
            ("pool timed out while waiting for an open connection", false),
            ("ñandú", false),
            ("¿Seguro?", false),
            ("2 días", false),
            ("", false),
        ] {
            let err = ServerFnError::new(said);
            assert_eq!(is_refusal(&err), refusal, "the server: {said:?}");
            assert_eq!(refused(&err).is_some(), refusal, "here: {said:?}");
            // Of another kind, it is not one, whatever it says.
            for err in [
                ServerFnError::Request(said.into()),
                ServerFnError::Deserialization(said.into()),
                ServerFnError::Args(said.into()),
            ] {
                assert!(!is_refusal(&err), "{err}");
                assert_eq!(refused(&err), None, "{err}");
            }
        }
    }
}
