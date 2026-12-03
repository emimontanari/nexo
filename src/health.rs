//! Health endpoint and the container healthcheck probe.
//!
//! `GET /healthz` answers `200 ok` only when the server can run a query on
//! PostgreSQL (`SELECT 1`, bounded by [`DB_CHECK_TIMEOUT`]) and `503
//! unavailable` otherwise. It is registered outside the Leptos routes: no
//! session lookup, no login rate limit, and the body never carries the
//! database error or URL. The check shares the application's pool, so a
//! saturated pool (no connection free within the bound) also answers 503.
//!
//! Nothing is logged per call: the server logs only when the outcome
//! changes (healthy → unhealthy with the cause, and back), see
//! [`HealthLog`]. The cause is the sqlx error or the timeout, never the
//! database URL.
//!
//! The runtime image has no curl, so `nexo healthcheck` (see `main`) runs
//! [`probe`]: a plain HTTP GET of `/healthz` on the server's own address
//! that exits 0 only on a `200` status line.

use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use axum::http::{header, StatusCode};
use axum::response::IntoResponse;

/// Path of the health endpoint.
pub const HEALTH_PATH: &str = "/healthz";

/// Upper bound for the database check (pool acquire + `SELECT 1`).
pub const DB_CHECK_TIMEOUT: Duration = Duration::from_secs(2);

/// Total deadline of the probe (connect + write + read, all together).
/// Longer than [`DB_CHECK_TIMEOUT`] so a slow database answers 503 instead
/// of timing out the probe, and shorter than the 5 s healthcheck timeout of
/// the Dockerfile and docker-compose.prod.yml.
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(3);

/// Runs `SELECT 1` on `pool` (pool acquire included) within
/// [`DB_CHECK_TIMEOUT`]; `Err` carries the cause for the server log: the
/// sqlx error or the timeout, never the database URL.
pub async fn check_database(pool: &sqlx::PgPool) -> Result<(), String> {
    let check = sqlx::query_scalar::<_, i32>("SELECT 1").fetch_one(pool);
    match tokio::time::timeout(DB_CHECK_TIMEOUT, check).await {
        Ok(Ok(1)) => Ok(()),
        Ok(Ok(other)) => Err(format!("SELECT 1 returned {other}")),
        Ok(Err(error)) => Err(format!("database check failed: {error}")),
        Err(_) => Err(format!(
            "database check timed out after {DB_CHECK_TIMEOUT:?}"
        )),
    }
}

/// The last `/healthz` outcome, so the server logs transitions only: one
/// line when it turns unhealthy (with the cause) and one when it recovers,
/// never one per call. Starts healthy: the server only listens after it
/// connected to PostgreSQL and applied the migrations.
pub struct HealthLog {
    healthy: AtomicBool,
}

impl HealthLog {
    pub const fn new() -> HealthLog {
        HealthLog {
            healthy: AtomicBool::new(true),
        }
    }

    /// Records `outcome`; returns the line to log when it differs from the
    /// previous outcome, `None` otherwise.
    pub fn record(&self, outcome: &Result<(), String>) -> Option<String> {
        let was_healthy = self.healthy.swap(outcome.is_ok(), Ordering::Relaxed);
        match (was_healthy, outcome) {
            (true, Err(cause)) => Some(format!("{HEALTH_PATH}: unhealthy: {cause}")),
            (false, Ok(())) => Some(format!("{HEALTH_PATH}: healthy again")),
            _ => None,
        }
    }
}

impl Default for HealthLog {
    fn default() -> HealthLog {
        HealthLog::new()
    }
}

/// The process-wide transition log of [`healthz`].
static HEALTH_LOG: HealthLog = HealthLog::new();

/// The `/healthz` handler: `200 ok` when `SELECT 1` succeeds within
/// [`DB_CHECK_TIMEOUT`], `503 unavailable` otherwise.
pub async fn healthz(pool: sqlx::PgPool) -> impl IntoResponse {
    let outcome = check_database(&pool).await;
    if let Some(line) = HEALTH_LOG.record(&outcome) {
        if outcome.is_ok() {
            leptos::logging::log!("{line}");
        } else {
            leptos::logging::warn!("{line}");
        }
    }
    // Unreachable, failing or too slow: the cause stays out of the body.
    let (status, body) = match outcome {
        Ok(()) => (StatusCode::OK, "ok"),
        Err(_) => (StatusCode::SERVICE_UNAVAILABLE, "unavailable"),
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

/// GETs `/healthz` on `addr` within the total deadline `timeout` (connect,
/// write and read together); `Ok` only on a `200` status line, otherwise
/// the reason (never the response body).
pub fn probe(addr: SocketAddr, timeout: Duration) -> Result<(), String> {
    let deadline = Instant::now() + timeout;
    let timed_out = || format!("timed out after {timeout:?} waiting for {HEALTH_PATH}");
    // Time left before the deadline, or the timeout error once it passed.
    let remaining = || {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            Err(timed_out())
        } else {
            Ok(left)
        }
    };
    // A socket timeout of a single operation is the deadline passing too.
    let io_error = |what: &str, error: std::io::Error| match error.kind() {
        ErrorKind::TimedOut | ErrorKind::WouldBlock => timed_out(),
        _ => format!("{what}: {error}"),
    };

    let mut stream = TcpStream::connect_timeout(&addr, remaining()?)
        .map_err(|error| io_error(&format!("cannot connect to {addr}"), error))?;
    stream
        .set_write_timeout(Some(remaining()?))
        .map_err(|error| format!("cannot set socket timeouts: {error}"))?;
    let request =
        format!("GET {HEALTH_PATH} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    stream
        .write_all(request.as_bytes())
        .map_err(|error| io_error("cannot send the request", error))?;

    // Only the status line matters: read until its end (or a small cap),
    // each read bounded by the time left.
    let mut head = Vec::new();
    let mut chunk = [0u8; 256];
    while !head.windows(2).any(|w| w == b"\r\n") && head.len() < 1024 {
        stream
            .set_read_timeout(Some(remaining()?))
            .map_err(|error| format!("cannot set socket timeouts: {error}"))?;
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => head.extend_from_slice(&chunk[..n]),
            Err(error) => return Err(io_error("cannot read the response", error)),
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
    use super::{
        check_database, probe, probe_target, HealthLog, DB_CHECK_TIMEOUT, HEALTH_PATH,
        PROBE_TIMEOUT,
    };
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
        // the pool would wait 30 s, the endpoint gives up at DB_CHECK_TIMEOUT.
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
            elapsed >= DB_CHECK_TIMEOUT && elapsed < PROBE_TIMEOUT,
            "expected the {DB_CHECK_TIMEOUT:?} bound (and under the probe's \
             {PROBE_TIMEOUT:?}), took {elapsed:?}"
        );
        assert_no_leak(&body, &url, port);
        held.abort();
    }

    #[test]
    fn the_db_check_answers_before_the_probe_gives_up() {
        // A slow database must surface as a 503, not as a probe timeout, and
        // the probe must finish inside the 5 s healthcheck timeout of the
        // Dockerfile and docker-compose.prod.yml.
        assert!(DB_CHECK_TIMEOUT < PROBE_TIMEOUT);
        assert!(PROBE_TIMEOUT < Duration::from_secs(5));
    }

    #[tokio::test]
    async fn the_logged_cause_names_the_failure_without_the_database_url() {
        let port = closed_port();
        let (pool, url) = unreachable_pool(port, Duration::from_millis(300));

        let cause = check_database(&pool).await.unwrap_err();

        assert!(cause.starts_with("database check failed: "), "{cause}");
        assert_no_leak(&cause, &url, port);
    }

    #[test]
    fn the_health_log_reports_transitions_only() {
        let log = HealthLog::new();
        let down = || Err("database check failed: refused".to_string());

        // Starts healthy: successes log nothing.
        assert_eq!(log.record(&Ok(())), None);
        assert_eq!(log.record(&Ok(())), None);
        // healthy -> unhealthy: one line with the cause, then silence.
        assert_eq!(
            log.record(&down()),
            Some("/healthz: unhealthy: database check failed: refused".to_string())
        );
        assert_eq!(log.record(&down()), None);
        assert_eq!(log.record(&Err("other cause".to_string())), None);
        // unhealthy -> healthy: one line, then silence.
        assert_eq!(
            log.record(&Ok(())),
            Some("/healthz: healthy again".to_string())
        );
        assert_eq!(log.record(&Ok(())), None);
        // And down again: logged again.
        assert!(log.record(&down()).is_some());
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

    #[tokio::test]
    async fn probe_gives_up_at_its_total_deadline_against_a_slow_drip() {
        // A peer that answers one byte at a time, never finishing the status
        // line: every single read succeeds well within the timeout, so only
        // a total deadline stops the probe.
        let drip = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = drip.local_addr().unwrap();
        let timeout = Duration::from_millis(600);
        let step = timeout / 4;
        let server = tokio::spawn(async move {
            use tokio::io::AsyncWriteExt;
            let (mut socket, _) = drip.accept().await.unwrap();
            // Drips for ~5x the timeout, then closes.
            for _ in 0..20 {
                if socket.write_all(b"H").await.is_err() {
                    break;
                }
                tokio::time::sleep(step).await;
            }
        });

        let started = Instant::now();
        let result = tokio::task::spawn_blocking(move || probe(addr, timeout))
            .await
            .unwrap();
        let elapsed = started.elapsed();

        let error = result.unwrap_err();
        assert!(error.contains("timed out"), "{error}");
        assert!(
            elapsed >= timeout && elapsed < timeout + step * 2,
            "expected the {timeout:?} deadline, took {elapsed:?}"
        );
        server.abort();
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
