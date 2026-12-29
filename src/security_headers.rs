//! Security headers on every response (S2 of `odd/tasks/piloto.md`), set by
//! one middleware ([`set_headers`]) around the whole router. A header the
//! handler already set is kept: the access pages' `Referrer-Policy:
//! no-referrer`, and the `Content-Security-Policy` of a page
//! ([`protect_page`]), which carries the nonce of its inline scripts.

use axum::extract::{Request, State};
use axum::http::header::{
    HeaderName, CONTENT_SECURITY_POLICY, REFERRER_POLICY, STRICT_TRANSPORT_SECURITY,
    X_CONTENT_TYPE_OPTIONS, X_FRAME_OPTIONS,
};
use axum::http::HeaderValue;
use axum::middleware::Next;
use axum::response::Response;
use leptos::prelude::use_context;
use leptos_axum::ResponseOptions;

/// One year, this host only: the company's domain may have other sites
/// that are not on HTTPS, so no `includeSubDomains` nor `preload`.
const HSTS: HeaderValue = HeaderValue::from_static("max-age=31536000");

/// Browser features no page uses. Writing to the clipboard is not listed:
/// the copy buttons do it (`crate::ui::copy`).
const PERMISSIONS: HeaderValue = HeaderValue::from_static(
    "accelerometer=(), camera=(), clipboard-read=(), display-capture=(), geolocation=(), \
     gyroscope=(), magnetometer=(), microphone=(), midi=(), payment=(), usb=()",
);

/// The `Content-Security-Policy`: this origin only, never framed.
///
/// - Scripts: the bundle in `/pkg`, plus the inline ones with `nonce` (the
///   hydration script and those that stream a page's data);
///   `'wasm-unsafe-eval'` compiles the wasm client and allows no JS `eval`.
/// - Styles: the stylesheet only; `style="…"` attributes are allowed (the
///   tables, the calendar and the brand preview compute them), `<style>`
///   elements are not.
/// - `live_reload` lets `cargo leptos watch` open its WebSocket, which is
///   on another port.
fn policy(nonce: Option<&str>, live_reload: bool) -> HeaderValue {
    let nonce = nonce.map_or(String::new(), |nonce| format!(" 'nonce-{nonce}'"));
    let connect = if live_reload {
        " connect-src 'self' ws: wss:;"
    } else {
        ""
    };
    HeaderValue::from_str(&format!(
        "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'{nonce}; style-src 'self'; \
         style-src-attr 'unsafe-inline';{connect} object-src 'none'; base-uri 'self'; \
         form-action 'self'; frame-ancestors 'none'"
    ))
    .expect("a policy is visible ASCII: Leptos writes its nonces in base64")
}

/// Gives the page being rendered its own policy, with the nonce Leptos
/// puts in every inline script of this response. Called by
/// [`crate::app::shell`], so before anything of the page is sent.
pub fn protect_page() {
    if let (Some(nonce), Some(response)) =
        (leptos::nonce::use_nonce(), use_context::<ResponseOptions>())
    {
        // What `AutoReload` checks too: only `cargo leptos watch` sets it.
        let live_reload = std::env::var_os("LEPTOS_WATCH").is_some();
        response.insert_header(CONTENT_SECURITY_POLICY, policy(Some(&nonce), live_reload));
    }
}

/// The headers of every response. `https` (`HttpSettings::cookie_secure`,
/// on by default in production) adds `Strict-Transport-Security`; never
/// over plain HTTP.
pub fn headers(https: bool) -> Vec<(HeaderName, HeaderValue)> {
    let mut headers = vec![
        (CONTENT_SECURITY_POLICY, policy(None, false)),
        (X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff")),
        (X_FRAME_OPTIONS, HeaderValue::from_static("DENY")),
        (
            REFERRER_POLICY,
            HeaderValue::from_static("strict-origin-when-cross-origin"),
        ),
        (HeaderName::from_static("permissions-policy"), PERMISSIONS),
    ];
    if https {
        headers.push((STRICT_TRANSPORT_SECURITY, HSTS));
    }
    headers
}

/// The middleware: adds each of [`headers`] the response does not have.
pub async fn set_headers(
    State(headers): State<std::sync::Arc<[(HeaderName, HeaderValue)]>>,
    request: Request,
    next: Next,
) -> Response {
    let mut response = next.run(request).await;
    for (name, value) in headers.iter() {
        response
            .headers_mut()
            .entry(name)
            .or_insert_with(|| value.clone());
    }
    response
}

#[cfg(test)]
mod tests {
    use super::policy;

    /// The rest is proven through the router, in
    /// `crate::router::tests::security_headers_http`.
    #[test]
    fn only_live_reload_opens_websockets() {
        let connect = |live_reload| {
            let policy = policy(Some("n"), live_reload);
            let policy = policy.to_str().unwrap().to_owned();
            let connect = policy.split("; ").find(|d| d.starts_with("connect-src"));
            connect.map(str::to_owned)
        };
        assert_eq!(connect(false), None, "default-src 'self' rules it");
        assert_eq!(connect(true).unwrap(), "connect-src 'self' ws: wss:");
    }
}
