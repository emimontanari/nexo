//! The origin check (T9 of `odd/tasks/piloto.md`): a request that may change
//! something is answered only when it comes from this site, whatever its
//! route. It stands in front of the session cookie's `SameSite=Lax`, which
//! was the only thing that kept other sites from posting as someone.
//!
//! - With an `Origin`, it must be this site's: scheme, host and port. This
//!   site is `NEXO_PUBLIC_URL` when set. Otherwise it is what the request
//!   says it came to: its `Host`, over HTTPS when the session cookie is
//!   `Secure` and plain HTTP when not; from a trusted proxy
//!   (`NEXO_TRUSTED_PROXIES`), `X-Forwarded-Host` and `X-Forwarded-Proto`
//!   when it sends them.
//! - Without one, `Sec-Fetch-Site` says it (`same-origin`, or `none`: the
//!   person did it). `Origin: null` is no origin either: it is what the
//!   forms of the access links send before the page hydrates, those pages
//!   being `no-referrer`.
//! - With neither header the request passes: it comes from no browser, or
//!   from an old one, where `SameSite` is still the protection. `null`
//!   alone does not.
//!
//! A refusal is logged, at most once per
//! [`REFUSAL_LOG_INTERVAL`](crate::auth::ssr::REFUSAL_LOG_INTERVAL): with a
//! proxy nobody declared, or a wrong `NEXO_PUBLIC_URL`, nobody can sign in,
//! and the line says what came and what was expected ([`clue`]).

use std::fmt;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Instant;

use axum::extract::{ConnectInfo, Request, State};
use axum::http::header::{HeaderName, HOST, ORIGIN};
use axum::http::{StatusCode, Uri};
use axum::middleware::Next;
use axum::response::Response;

use crate::auth::ssr::{refusal, RefusalLog};
use crate::config::HttpSettings;

/// What a request from another site is answered.
pub const REFUSED: &str = "Este pedido no salió de Nexo, así que no se hizo nada. \
     Entrá a Nexo por su dirección y probá de nuevo.";

/// An origin as compared: lower case, with its port written.
#[derive(PartialEq, Eq)]
struct Origin {
    scheme: String,
    host: String,
    port: u16,
}

impl Origin {
    /// `None` when `text` is not `http(s)://host[:port]`.
    fn parse(text: &str) -> Option<Origin> {
        let uri: Uri = text.parse().ok()?;
        let scheme = uri.scheme_str()?.to_ascii_lowercase();
        let default = match scheme.as_str() {
            "http" => 80,
            "https" => 443,
            _ => return None,
        };
        let authority = uri.authority().filter(|a| !a.as_str().contains('@'))?;
        Some(Origin {
            scheme,
            host: authority.host().to_ascii_lowercase(),
            port: authority.port_u16().unwrap_or(default),
        })
    }

    /// This site's, as `request` came to it.
    fn own(request: &Request, http: &HttpSettings) -> Option<Origin> {
        if let Some(address) = &http.public_url {
            return Origin::parse(address);
        }
        let header = |name| request.headers().get(name)?.to_str().ok();
        let proxied = request
            .extensions()
            .get::<ConnectInfo<SocketAddr>>()
            .is_some_and(|peer| http.trusted_proxies.contains(peer.0.ip()));
        // Of a chain of proxies, what the browser spoke to is the first.
        let forwarded = |name| {
            let values = header(HeaderName::from_static(name)).filter(|_| proxied)?;
            values.split(',').next().map(str::trim)
        };
        let scheme = forwarded("x-forwarded-proto");
        let host = forwarded("x-forwarded-host")
            .or_else(|| header(HOST))
            // HTTP/2 sends it in the address.
            .or_else(|| Some(request.uri().authority()?.as_str()))?;
        let default = if http.cookie_secure { "https" } else { "http" };
        Origin::parse(&format!("{}://{host}", scheme.unwrap_or(default)))
    }
}

impl fmt::Display for Origin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}://{}:{}", self.scheme, self.host, self.port)
    }
}

/// The line of the log for a refused `request`: the header that refused it
/// and this site's origin, both written by whoever sent it, so escaped and
/// cut; nothing else of the request.
fn clue(request: &Request, http: &HttpSettings) -> String {
    let quoted = |text: &str| format!("{:?}", text.chars().take(200).collect::<String>());
    let header = |name: &str| {
        let value = request.headers().get(name)?;
        Some(quoted(&String::from_utf8_lossy(value.as_bytes())))
    };
    let origin = header("origin").unwrap_or_default();
    let came = match header("sec-fetch-site") {
        Some(site) if origin.is_empty() || origin == r#""null""# => {
            format!("Sec-Fetch-Site {site}")
        }
        _ => format!("Origin {origin}"),
    };
    let own = match Origin::own(request, http) {
        Some(own) => quoted(&own.to_string()),
        None => "unknown".to_owned(),
    };
    format!(
        "request refused with HTTP 403: {came}, this site is {own} \
         (check NEXO_PUBLIC_URL and NEXO_TRUSTED_PROXIES)"
    )
}

/// Whether `request` comes from this site, as far as its headers say.
fn from_this_site(request: &Request, http: &HttpSettings) -> bool {
    let headers = request.headers();
    let origin = headers.get(ORIGIN);
    if let Some(origin) = origin.filter(|origin| *origin != "null") {
        let origin = origin.to_str().ok().and_then(Origin::parse);
        return origin.is_some() && origin == Origin::own(request, http);
    }
    match headers.get("sec-fetch-site") {
        Some(site) => site == "same-origin" || site == "none",
        None => origin.is_none(),
    }
}

/// The middleware, around every route: a request from another site with a
/// method that may change something is answered 403 before anything runs,
/// and noted in the log.
pub async fn require_same_origin(
    State((http, log)): State<(HttpSettings, Arc<RefusalLog<()>>)>,
    request: Request,
    next: Next,
) -> Response {
    if request.method().is_safe() || from_this_site(&request, &http) {
        return next.run(request).await;
    }
    log.note((), Instant::now(), || clue(&request, &http));
    refusal(request.headers(), StatusCode::FORBIDDEN, REFUSED)
}
