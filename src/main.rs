#[cfg(feature = "ssr")]
#[tokio::main]
async fn main() {
    use leptos::logging::log;
    use leptos::prelude::*;
    use nexo::config::{Config, Environment};

    // Environment variables (NEXO_ENV, DATABASE_URL, …; see README and
    // .env.example), validated before anything else: an invalid value stops
    // the process with a non-zero exit code.
    let config = Config::from_env().unwrap_or_else(|e| {
        eprintln!("nexo: invalid configuration: {e}");
        std::process::exit(1);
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
    let seeded = nexo::seed::seed_on_boot(config.environment, &pool)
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
