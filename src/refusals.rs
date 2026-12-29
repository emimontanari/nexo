//! The HTTP status of a server function that says no (T10 of
//! `odd/tasks/piloto.md`). The framework answers 500 to every error; a
//! refusal, a sentence the server wrote for the user
//! ([`is_refusal`]), answers 4xx instead, so that a 5xx is always a failure
//! of ours. One middleware ([`answer`]) decides it, from the sentence
//! ([`status_of`]): a server function does not say of which kind its refusal
//! is.
//!
//! Only the status changes. The body is the framework's, and the client
//! reads the error from it whatever the status, from 400 to 599.

use axum::body::{to_bytes, Body};
use axum::extract::Request;
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use leptos::prelude::ServerFnError;
use leptos::server_fn::error::{FromServerFnError, SERVER_FN_ERROR_HEADER};

use crate::auth::ssr::{INVALID_CREDENTIALS, SIGNED_OUT};
use crate::leaves::failures::{is_refusal, UNEXPECTED_FAILURE};
use crate::permissions::roles::DENIED;

/// The status of a refusal that says `said`:
///
/// - 401 to whoever is not signed in, or did not manage to;
/// - 403 without the permission;
/// - 404 when what it names does not exist or is not visible, which every
///   module words alike ("La publicación no existe.", "Ese feriado ya no
///   existe. Volvé…", "No encontramos esa solicitud."). What "no existe"
///   after a colon is the correction of a field ("Revisá las fechas…: ese
///   día no existe."); what follows "No encontramos…" only explains it;
/// - 422 for the rest: validation, conflicts, what was already resolved.
///
/// [`UNEXPECTED_FAILURE`] reads like a refusal, but stands for a failure.
pub(crate) fn status_of(said: &str) -> StatusCode {
    let missing = said.contains(" no existe") && !said.contains(':');
    match said {
        UNEXPECTED_FAILURE => StatusCode::INTERNAL_SERVER_ERROR,
        SIGNED_OUT | INVALID_CREDENTIALS => StatusCode::UNAUTHORIZED,
        DENIED => StatusCode::FORBIDDEN,
        _ if missing || said.starts_with("No encontramos ") => StatusCode::NOT_FOUND,
        _ => StatusCode::UNPROCESSABLE_ENTITY,
    }
}

/// The middleware: gives a refusal its status. It leaves alone whatever is
/// not a server function's 500: the statuses set on purpose (the login's
/// 429) and the redirect of a form posted without JavaScript.
pub async fn answer(request: Request, next: Next) -> Response {
    let response = next.run(request).await;
    if response.status() != StatusCode::INTERNAL_SERVER_ERROR
        || !response.headers().contains_key(SERVER_FN_ERROR_HEADER)
    {
        return response;
    }
    let (mut parts, body) = response.into_parts();
    // An error is already whole in memory.
    let Ok(body) = to_bytes(body, usize::MAX).await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let error: ServerFnError = ServerFnError::de(body.clone());
    if let ServerFnError::ServerError(said) = &error {
        if is_refusal(&error) {
            parts.status = status_of(said);
        }
    }
    Response::from_parts(parts, Body::from(body))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Through the router, in `crate::router::tests::refusal_status_http`.
    #[test]
    fn the_sentence_tells_the_status() {
        for (said, status) in [
            ("Necesitás iniciar sesión.", 401),
            ("Credenciales inválidas.", 401),
            ("No tenés permisos para esta acción.", 403),
            ("La publicación no existe.", 404),
            ("Ese feriado ya no existe. Volvé a cargar la página.", 404),
            ("Ese legajo no existe o no está activo.", 404),
            ("No encontramos esa solicitud.", 404),
            (
                "No encontramos esa área: puede que la hayan eliminado.",
                404,
            ),
            ("Revisá las fechas de la ventana: ese día no existe.", 422),
            ("No podés resolver tu propia solicitud.", 422),
            ("La solicitud ya fue resuelta.", 422),
            ("Ya existe un turno con ese nombre.", 422),
            ("El nombre puede tener hasta 60 caracteres.", 422),
            (UNEXPECTED_FAILURE, 500),
        ] {
            assert_eq!(status_of(said).as_u16(), status, "{said}");
        }
    }
}
