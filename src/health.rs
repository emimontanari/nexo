//! Health endpoint and the container healthcheck probe.
//!
//! `GET /healthz` answers `200 ok` only when the server can run a query on
//! PostgreSQL (`SELECT 1`, bounded by [`DB_CHECK_TIMEOUT`]) and `503
//! unavailable` otherwise. It is registered outside the Leptos routes: no
//! session lookup, no login rate limit, no logging per call, and the body
//! never carries the database error or URL.
//!
//! The runtime image has no curl, so `nexo healthcheck` (see `main`) runs
//! [`probe`]: a plain HTTP GET of `/healthz` on the server's own address
//! that exits 0 only on a `200` status line.

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::time::Duration;

use axum::http::{header, StatusCode};
use axum::response::IntoResponse;

/// Path of the health endpoint.
pub const HEALTH_PATH: &str = "/healthz";

/// Upper bound for the database check (pool acquire + `SELECT 1`).
pub const DB_CHECK_TIMEOUT: Duration = Duration::from_secs(2);

/// Upper bound for each step of the probe (connect, write, read). Longer
/// than [`DB_CHECK_TIMEOUT`] so a slow database answers 503 instead of
/// timing out the probe, and shorter than the compose healthcheck timeout.
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(3);

/// The `/healthz` handler: `200 ok` when `SELECT 1` succeeds within
/// [`DB_CHECK_TIMEOUT`], `503 unavailable` otherwise.
pub async fn healthz(pool: sqlx::PgPool) -> impl IntoResponse {
    let check = sqlx::query_scalar::<_, i32>("SELECT 1").fetch_one(&pool);
    let (status, body) = match tokio::time::timeout(DB_CHECK_TIMEOUT, check).await {
        Ok(Ok(1)) => (StatusCode::OK, "ok"),
        // Unreachable, failing or too slow: the cause stays out of the body.
        _ => (StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
    };
    (
        status,
        [
            (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        body,
    )
}

/// The address the probe connects to: the server's bind address, with an
/// unspecified IP (`0.0.0.0`, `::`) replaced by the loopback of its family.
pub fn probe_target(site_addr: SocketAddr) -> SocketAddr {
    let ip = match site_addr.ip() {
        IpAddr::V4(ip) if ip.is_unspecified() => IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(ip) if ip.is_unspecified() => IpAddr::V6(Ipv6Addr::LOCALHOST),
        ip => ip,
    };
    SocketAddr::new(ip, site_addr.port())
}

/// GETs `/healthz` on `addr`; `Ok` only on a `200` status line, otherwise
/// the reason (never the response body).
pub fn probe(addr: SocketAddr, timeout: Duration) -> Result<(), String> {
    let mut stream = TcpStream::connect_timeout(&addr, timeout)
        .map_err(|error| format!("cannot connect to {addr}: {error}"))?;
    stream
        .set_read_timeout(Some(timeout))
        .and_then(|()| stream.set_write_timeout(Some(timeout)))
        .map_err(|error| format!("cannot set socket timeouts: {error}"))?;
    let request =
        format!("GET {HEALTH_PATH} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    stream
        .write_all(request.as_bytes())
        .map_err(|error| format!("cannot send the request: {error}"))?;

    // Only the status line matters: read until its end (or a small cap).
    let mut head = Vec::new();
    let mut chunk = [0u8; 256];
    while !head.windows(2).any(|w| w == b"\r\n") && head.len() < 1024 {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => head.extend_from_slice(&chunk[..n]),
            Err(error) => return Err(format!("cannot read the response: {error}")),
        }
    }
    let head = String::from_utf8_lossy(&head);
    let status_line = head.lines().next().unwrap_or_default();
    let mut parts = status_line.split(' ');
    match (parts.next(), parts.next()) {
        (Some(version), Some("200")) if version.starts_with("HTTP/1.") => Ok(()),
        (Some(version), Some(code)) if version.starts_with("HTTP/1.") => {
            Err(format!("{HEALTH_PATH} answered HTTP {code}"))
        }
        _ => Err(format!("{HEALTH_PATH} answered no HTTP status line")),
    }
}

#[cfg(test)]
mod tests {
    use super::{probe, probe_target, HEALTH_PATH, PROBE_TIMEOUT};
    use crate::router::build_router;
    use axum::body::{to_bytes, Body};
    use axum::http::{
        header::{CACHE_CONTROL, COOKIE, SET_COOKIE},
        Request, StatusCode,
    };
    use leptos::prelude::get_configuration;
    use std::net::SocketAddr;
    use std::time::{Duration, Instant};
    use tower::ServiceExt;

    /// The real router (the one `main` serves) on `pool`.
    fn app(pool: sqlx::PgPool) -> axum::Router {
        build_router(pool, get_configuration(None).unwrap().leptos_options)
    }

    /// `GET /healthz`, optionally with a (bogus) session cookie.
    async fn get_health(
        app: axum::Router,
        cookie: Option<&str>,
    ) -> (StatusCode, String, axum::http::HeaderMap) {
        let mut request = Request::builder().method("GET").uri(HEALTH_PATH);
        if let Some(cookie) = cookie {
            request = request.header(COOKIE, cookie);
        }
        let response = app
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, String::from_utf8(bytes.to_vec()).unwrap(), headers)
    }

    /// A port on 127.0.0.1 with nothing listening.
    fn closed_port() -> u16 {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    }

    /// A lazy pool whose connections can never be established: it points
    /// at `port` with a recognizable password and a short acquire timeout.
    fn unreachable_pool(port: u16, acquire: Duration) -> (sqlx::PgPool, String) {
        let url = format!("postgres://nexo:leak-canary-pw@127.0.0.1:{port}/nexo_canary_db");
        let pool = sqlx::postgres::PgPoolOptions::new()
            .acquire_timeout(acquire)
            .connect_lazy(&url)
            .unwrap();
        (pool, url)
    }

    /// The 503 body carries none of the connection details.
    fn assert_no_leak(body: &str, url: &str, port: u16) {
        for secret in [
            url,
            "leak-canary-pw",
            "nexo_canary_db",
            "127.0.0.1",
            &port.to_string(),
        ] {
            assert!(!body.contains(secret), "{secret:?} leaked in {body:?}");
        }
    }

    /// Serves `app` on an ephemeral loopback port (like `main` does) and
    /// returns its address.
    async fn serve(app: axum::Router) -> SocketAddr {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(
                listener,
                app.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await
            .unwrap();
        });
        addr
    }

    /// Runs the blocking probe off the async runtime.
    async fn run_probe(addr: SocketAddr) -> Result<(), String> {
        tokio::task::spawn_blocking(move || probe(addr, PROBE_TIMEOUT))
            .await
            .unwrap()
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn healthz_answers_ok_without_a_session_when_the_db_is_up(pool: sqlx::PgPool) {
        // No cookie at all, and a bogus one: neither matters.
        for cookie in [None, Some("nexo_session=not-a-real-token")] {
            let (status, body, headers) = get_health(app(pool.clone()), cookie).await;
            assert_eq!(
                (status, body.as_str()),
                (StatusCode::OK, "ok"),
                "{cookie:?}"
            );
            assert_eq!(headers.get(SET_COOKIE), None, "no session is touched");
            assert_eq!(headers.get(CACHE_CONTROL).unwrap(), "no-store");
        }
        let sessions: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sessions")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(sessions, 0);
    }

    #[tokio::test]
    async fn healthz_answers_503_without_details_when_the_db_is_unreachable() {
        let port = closed_port();
        let (pool, url) = unreachable_pool(port, Duration::from_millis(300));

        let (status, body, headers) = get_health(app(pool), None).await;

        assert_eq!(
            (status, body.as_str()),
            (StatusCode::SERVICE_UNAVAILABLE, "unavailable")
        );
        assert_eq!(headers.get(SET_COOKIE), None);
        assert_eq!(headers.get(CACHE_CONTROL).unwrap(), "no-store");
        assert_no_leak(&body, &url, port);
    }

    #[tokio::test]
    async fn healthz_answers_503_when_the_db_check_times_out() {
        // A peer that accepts TCP and never answers the Postgres handshake;
        // the pool would wait 30 s, the endpoint gives up after 2 s.
        let silent = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = silent.local_addr().unwrap().port();
        let held = tokio::spawn(async move {
            let mut open = Vec::new();
            while let Ok((socket, _)) = silent.accept().await {
                open.push(socket);
            }
        });
        let (pool, url) = unreachable_pool(port, Duration::from_secs(30));

        let started = Instant::now();
        let (status, body, _) = get_health(app(pool), None).await;
        let elapsed = started.elapsed();

        assert_eq!(
            (status, body.as_str()),
            (StatusCode::SERVICE_UNAVAILABLE, "unavailable")
        );
        assert!(
            elapsed >= Duration::from_secs(2) && elapsed < Duration::from_secs(5),
            "expected the 2 s bound, took {elapsed:?}"
        );
        assert_no_leak(&body, &url, port);
        held.abort();
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn probe_succeeds_only_on_a_healthy_server(pool: sqlx::PgPool) {
        // Healthy server: exit 0.
        let healthy = serve(app(pool)).await;
        assert_eq!(run_probe(healthy).await, Ok(()));

        // Server up, database down: the 503 fails the probe.
        let (broken_pool, _) = unreachable_pool(closed_port(), Duration::from_millis(300));
        let broken = serve(app(broken_pool)).await;
        let error = run_probe(broken).await.unwrap_err();
        assert!(error.contains("503"), "{error}");

        // Nothing listening: fails too.
        let nobody: SocketAddr = format!("127.0.0.1:{}", closed_port()).parse().unwrap();
        assert!(run_probe(nobody).await.is_err());
    }

    #[test]
    fn probe_targets_the_loopback_for_an_unspecified_bind_address() {
        for (site, target) in [
            ("0.0.0.0:8080", "127.0.0.1:8080"),
            ("[::]:8080", "[::1]:8080"),
            ("127.0.0.1:3050", "127.0.0.1:3050"),
            ("10.1.2.3:9000", "10.1.2.3:9000"),
        ] {
            let site: SocketAddr = site.parse().unwrap();
            assert_eq!(probe_target(site), target.parse().unwrap(), "{site}");
        }
    }
}
