#[cfg(feature = "ssr")]
#[tokio::main]
async fn main() {
    use leptos::logging::log;
    use leptos::prelude::*;
    use nexo::config::{Config, Environment};

    // `nexo healthcheck`: the container healthcheck (the runtime image has
    // no curl). GETs /healthz on the address the server binds and exits 0
    // only on HTTP 200, i.e. only when the server can query PostgreSQL.
    if std::env::args().nth(1).as_deref() == Some("healthcheck") {
        let result = get_configuration(None)
            .map_err(|error| format!("cannot read the Leptos configuration: {error}"))
            .and_then(|conf| {
                let target = nexo::health::probe_target(conf.leptos_options.site_addr);
                nexo::health::probe(target, nexo::health::PROBE_TIMEOUT)
            });
        if let Err(reason) = result {
            eprintln!("nexo healthcheck: {reason}");
            std::process::exit(1);
        }
        std::process::exit(0);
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
    log!("listening on http://{}", &addr);
    let listener = tokio::net::TcpListener::bind(&addr).await.unwrap();
    // ConnectInfo exposes the TCP peer address to the login rate limiter.
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
    .await
    .unwrap();
}

#[cfg(not(feature = "ssr"))]
pub fn main() {
    // no client-side main function
    // the client is mounted via the hydrate() entrypoint in lib.rs
}
