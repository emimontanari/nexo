#[cfg(feature = "ssr")]
#[tokio::main]
async fn main() {
    use leptos::logging::log;
    use leptos::prelude::*;
    use nexo::config::{Config, Environment};

    // The release this binary reports: NEXO_VERSION (the image's GIT_SHA
    // build arg) or "dev".
    let version = nexo::config::release_version(|name| std::env::var_os(name));

    // `nexo setup`, `nexo version` and `nexo healthcheck` (see `setup` and
    // `subcommand`).
    let arg = std::env::args().nth(1);
    let site_addr = || {
        get_configuration(None)
            .map(|conf| conf.leptos_options.site_addr)
            .map_err(|error| error.to_string())
    };
    let exit = if arg.as_deref() == Some("setup") {
        let args: Vec<String> = std::env::args().skip(2).collect();
        Some(setup(&args, |name| std::env::var_os(name)).await)
    } else {
        subcommand(arg.as_deref(), &version, site_addr)
    };
    if let Some(exit) = exit {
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

    let pool = migrated_pool(&config)
        .await
        .unwrap_or_else(|failure| panic!("{failure}"));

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

/// `nexo setup` with the arguments after it, reading the configuration
/// through `lookup` (see `nexo::setup`).
#[cfg(feature = "ssr")]
async fn setup(args: &[String], lookup: impl Fn(&str) -> Option<std::ffi::OsString>) -> Exit {
    use nexo::setup::{parse, run, Command, HELP};

    let result = async {
        let command = parse(args)
            .map_err(|reason| format!("nexo setup: {reason} La ayuda: nexo setup --help"))?;
        if command == Command::Help {
            return Ok(HELP.to_owned());
        }
        let config =
            nexo::config::Config::for_startup(lookup).map_err(|failure| failure.message)?;
        let pool = migrated_pool(&config)
            .await
            .map_err(|failure| format!("nexo setup: {failure}"))?;
        run(
            &pool,
            command,
            config.http.public_url.as_deref(),
            chrono::Utc::now(),
        )
        .await
        .map_err(|reason| format!("nexo setup: {reason}"))
    };
    match result.await {
        Ok(text) => Exit {
            code: 0,
            stdout: Some(text),
            stderr: None,
        },
        Err(reason) => Exit {
            code: 1,
            stdout: None,
            stderr: Some(reason),
        },
    }
}

/// The pool of `config`'s database, with every pending migration applied;
/// or why not (never the database's URL).
#[cfg(feature = "ssr")]
async fn migrated_pool(config: &nexo::config::Config) -> Result<sqlx::PgPool, String> {
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(config.db_pool_size)
        .connect(&config.database_url)
        .await
        .map_err(|error| {
            format!(
                "failed to connect to PostgreSQL (is `docker compose up -d db` running?): {error:?}"
            )
        })?;
    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .map_err(|error| format!("failed to apply database migrations: {error:?}"))?;
    Ok(pool)
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::{setup, subcommand, Exit};
    use sqlx::ConnectOptions;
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

    fn args(line: &[&str]) -> Vec<String> {
        line.iter().map(|arg| arg.to_string()).collect()
    }

    #[tokio::test]
    async fn setup_help_and_a_wrong_line_read_no_configuration() {
        let unused = |name: &str| panic!("{name} was read");
        assert_eq!(
            setup(&args(&["--help"]), unused).await,
            Exit {
                code: 0,
                stdout: Some(nexo::setup::HELP.to_string()),
                stderr: None,
            }
        );
        assert_eq!(
            setup(&args(&["--company"]), unused).await,
            Exit {
                code: 1,
                stdout: None,
                stderr: Some(
                    "nexo setup: Falta el valor de --company. La ayuda: nexo setup --help"
                        .to_string()
                ),
            }
        );
    }

    /// From an empty database, as an operator runs it in production: it
    /// applies the migrations, writes no demo data and refuses to run twice.
    #[sqlx::test(migrations = false)]
    async fn setup_prepares_an_empty_production_database_once(pool: sqlx::PgPool) {
        let url = pool.connect_options().to_url_lossy().to_string();
        let env = |name: &str| match name {
            "NEXO_ENV" => Some("prod".into()),
            "DATABASE_URL" => Some(url.clone().into()),
            "NEXO_PUBLIC_URL" => Some("https://nexo.acme.test/".into()),
            _ => None,
        };
        let line = args(&[
            "--company",
            "Acme SA",
            "--admin-first-name",
            "Ana",
            "--admin-last-name",
            "Ruiz",
            "--admin-email",
            "ana@acme.test",
        ]);
        let done = setup(&line, env).await;
        assert_eq!((done.code, done.stderr), (0, None));
        let output = done.stdout.unwrap();
        let link = "\nhttps://nexo.acme.test/invitacion/";
        assert_eq!(output.matches(link).count(), 1, "{output}");
        assert_eq!(output.matches("/invitacion/").count(), 1, "{output}");

        let again = setup(&line, env).await;
        let reason = format!("nexo setup: {}", nexo::setup::ALREADY_SET_UP);
        assert_eq!(
            (again.code, again.stdout, again.stderr),
            (1, None, Some(reason))
        );
        let names: Vec<(String, String)> = sqlx::query_as(
            "SELECT o.name, u.email FROM organizations o \
             LEFT JOIN users u ON u.tenant_id = o.id \
             LEFT JOIN employees e ON e.tenant_id = o.id",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(names, [("Acme SA".into(), "ana@acme.test".into())]);
    }

    #[sqlx::test(migrations = false)]
    async fn setup_says_why_the_database_cannot_be_used(pool: sqlx::PgPool) {
        let mut url = pool.connect_options().to_url_lossy();
        url.set_path("/no_existe");
        let line = args(&["--reissue", "--admin-email", "ana@acme.test"]);
        let env = |name: &str| (name == "DATABASE_URL").then(|| url.to_string().into());
        let exit = setup(&line, env).await;
        assert_eq!((exit.code, exit.stdout), (1, None));
        let stderr = exit.stderr.unwrap();
        assert!(stderr.starts_with("nexo setup: "), "{stderr}");
        assert!(stderr.contains("no_existe"), "{stderr}");
        assert!(!stderr.contains("postgres://"), "{stderr}");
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
