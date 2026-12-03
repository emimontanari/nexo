#[cfg(feature = "ssr")]
#[tokio::main]
async fn main() {
    use leptos::logging::log;
    use leptos::prelude::*;

    let conf = get_configuration(None).unwrap();
    let addr = conf.leptos_options.site_addr;
    let leptos_options = conf.leptos_options;

    // PostgreSQL connection (see docker-compose.yml; DATABASE_URL in .env)
    let database_url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "postgres://nexo:nexo@localhost:5433/nexo".into());
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(8)
        .connect(&database_url)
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

    // Demo accounts on first boot (idempotent; see README).
    nexo::seed::seed(&pool)
        .await
        .expect("failed to seed demo data");

    let app = nexo::router::build_router(pool, leptos_options);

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
