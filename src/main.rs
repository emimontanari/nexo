#[cfg(feature = "ssr")]
#[tokio::main]
async fn main() {
    use leptos::logging::log;
    use leptos::prelude::*;
    use nexo::config::{Config, Environment};

    // The release this binary reports: NEXO_VERSION (the image's GIT_SHA
    // build arg) or "dev".
    let version = nexo::config::release_version(|name| std::env::var_os(name));

    // `nexo version` and `nexo healthcheck` (see `subcommand`).
    let arg = std::env::args().nth(1);
    let site_addr = || {
        get_configuration(None)
            .map(|conf| conf.leptos_options.site_addr)
            .map_err(|error| error.to_string())
    };
    if let Some(exit) = subcommand(arg.as_deref(), &version, site_addr) {
        if let Some(line) = exit.stdout {
            println!("{line}");
        }
        if let Some(line) = exit.stderr {
            eprintln!("{line}");
        }
        std::process::exit(exit.code);
    }

    // Environment variables (NEXO_ENV, DATABASE_URL, …; see README),
    // validated before anything else: an invalid value stops the process
    // with the message and exit code of `Config::for_startup` (tested there).
    let config = Config::for_startup(|name| std::env::var_os(name)).unwrap_or_else(|failure| {
        eprintln!("{}", failure.message);
        std::process::exit(failure.exit_code);
    });
    if config.environment == Environment::Prod && !config.http.cookie_secure {
        leptos::logging::warn!(
            "NEXO_COOKIE_SECURE=false in prod: the session cookie is sent over plain HTTP"
        );
    }

    let conf = get_configuration(None).unwrap();
    let addr = conf.leptos_options.site_addr;
    let leptos_options = conf.leptos_options;

    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(config.db_pool_size)
        .connect(&config.database_url)
        .await
        .expect("failed to connect to PostgreSQL (is `docker compose up -d db` running?)");
    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .expect("failed to apply database migrations");

    // Drop sessions that expired while the server was down.
    nexo::auth::ssr::purge_expired_sessions(&pool)
        .await
        .expect("failed to purge expired sessions");

    // Demo accounts on first boot, in dev only (idempotent; see README).
    let seeded = nexo::seed::seed_on_boot(&config, &pool)
        .await
        .expect("failed to seed demo data");
    if !seeded {
        log!("demo seed skipped (NEXO_ENV=prod)");
    }

    let app = nexo::router::build_router_with(
        pool,
        leptos_options,
        nexo::auth::ssr::LoginRateLimiter::default(),
        config.http.clone(),
    );

    // Run the app with hyper
    log!("nexo {version} listening on http://{}", &addr);
    let listener = tokio::net::TcpListener::bind(&addr).await.unwrap();
    // ConnectInfo exposes the TCP peer address to the login rate limiter.
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .await
    .unwrap();
}

/// How a subcommand ends: the exit code and the lines it prints.
#[cfg(feature = "ssr")]
#[derive(Debug, PartialEq, Eq)]
struct Exit {
    code: i32,
    stdout: Option<String>,
    stderr: Option<String>,
}

/// The subcommand named by the first argument, run to completion; `None`
/// (no argument or any other one) runs the server.
///
/// - `version` prints `nexo <version>` and exits 0.
/// - `healthcheck` is the container healthcheck (the runtime image has no
///   curl): GETs /healthz on the address the server binds (`site_addr`,
///   read only here) and exits 0 only on HTTP 200, i.e. only when the
///   server can query PostgreSQL; otherwise 1 with the reason on stderr.
#[cfg(feature = "ssr")]
fn subcommand(
    arg: Option<&str>,
    version: &str,
    site_addr: impl FnOnce() -> Result<std::net::SocketAddr, String>,
) -> Option<Exit> {
    match arg? {
        "version" => Some(Exit {
            code: 0,
            stdout: Some(format!("nexo {version}")),
            stderr: None,
        }),
        "healthcheck" => {
            let result = site_addr()
                .map_err(|error| format!("cannot read the Leptos configuration: {error}"))
                .and_then(|addr| {
                    let target = nexo::health::probe_target(addr);
                    nexo::health::probe(target, nexo::health::PROBE_TIMEOUT)
                });
            Some(match result {
                Ok(()) => Exit {
                    code: 0,
                    stdout: None,
                    stderr: None,
                },
                Err(reason) => Exit {
                    code: 1,
                    stdout: None,
                    stderr: Some(format!("nexo healthcheck: {reason}")),
                },
            })
        }
        _ => None,
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::{subcommand, Exit};
    use std::io::{Read, Write};
    use std::net::{SocketAddr, TcpListener};

    /// A port on 127.0.0.1 with nothing listening.
    fn closed_port() -> SocketAddr {
        TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
    }

    /// A one-shot HTTP server answering `status_line` to the first request.
    fn answering(status_line: &'static str) -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut request = [0u8; 512];
            let _ = socket.read(&mut request);
            let _ = write!(socket, "{status_line}\r\ncontent-length: 0\r\n\r\n");
        });
        addr
    }

    fn unused_site_addr() -> Result<SocketAddr, String> {
        panic!("only `nexo healthcheck` reads the Leptos configuration")
    }

    #[test]
    fn version_prints_the_release_version() {
        assert_eq!(
            subcommand(Some("version"), "abc1234", unused_site_addr),
            Some(Exit {
                code: 0,
                stdout: Some("nexo abc1234".to_string()),
                stderr: None,
            })
        );
        assert_eq!(
            subcommand(Some("version"), "dev", unused_site_addr).map(|exit| exit.stdout),
            Some(Some("nexo dev".to_string()))
        );
    }

    #[test]
    fn healthcheck_exits_0_only_on_http_200() {
        let healthy = answering("HTTP/1.1 200 OK");
        assert_eq!(
            subcommand(Some("healthcheck"), "dev", || Ok(healthy)),
            Some(Exit {
                code: 0,
                stdout: None,
                stderr: None,
            })
        );

        let broken = answering("HTTP/1.1 503 Service Unavailable");
        assert_eq!(
            subcommand(Some("healthcheck"), "dev", || Ok(broken)),
            Some(Exit {
                code: 1,
                stdout: None,
                stderr: Some("nexo healthcheck: /healthz answered HTTP 503".to_string()),
            })
        );
    }

    #[test]
    fn healthcheck_exits_1_with_the_reason_when_nothing_listens() {
        let nobody = closed_port();
        let exit = subcommand(Some("healthcheck"), "dev", || Ok(nobody)).unwrap();
        assert_eq!((exit.code, exit.stdout), (1, None));
        let stderr = exit.stderr.unwrap();
        assert!(
            stderr.starts_with(&format!("nexo healthcheck: cannot connect to {nobody}: ")),
            "{stderr}"
        );
    }

    #[test]
    fn healthcheck_exits_1_when_the_leptos_configuration_is_unreadable() {
        assert_eq!(
            subcommand(Some("healthcheck"), "dev", || Err("boom".to_string())),
            Some(Exit {
                code: 1,
                stdout: None,
                stderr: Some(
                    "nexo healthcheck: cannot read the Leptos configuration: boom".to_string()
                ),
            })
        );
    }

    #[test]
    fn anything_else_runs_the_server() {
        for arg in [None, Some("serve"), Some("--help"), Some("")] {
            assert_eq!(subcommand(arg, "dev", unused_site_addr), None, "{arg:?}");
        }
    }
}

#[cfg(not(feature = "ssr"))]
pub fn main() {
    // no client-side main function
    // the client is mounted via the hydrate() entrypoint in lib.rs
}
