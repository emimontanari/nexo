
#[cfg(feature = "ssr")]
#[tokio::main]
async fn main() {
    use axum::Router;
    use leptos::logging::log;
    use leptos::prelude::*;
    use leptos_axum::{generate_route_list, LeptosRoutes};
    use nexo::app::*;

    let conf = get_configuration(None).unwrap();
    let addr = conf.leptos_options.site_addr;
    let leptos_options = conf.leptos_options;
    // Generate the list of routes in your Leptos App
    let routes = generate_route_list(App);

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

    // Demo accounts on first boot (idempotent; see README).
    nexo::seed::seed(&pool)
        .await
        .expect("failed to seed demo data");

    let app = Router::new()
        .leptos_routes_with_context(
            &leptos_options,
            routes,
            {
                let pool = pool.clone();
                move || provide_context::<sqlx::PgPool>(pool.clone())
            },
            {
                let leptos_options = leptos_options.clone();
                move || shell(leptos_options.clone())
            },
        )
        .fallback(leptos_axum::file_and_error_handler(shell))
        .with_state(leptos_options);

    // Run the app with hyper
    log!("listening on http://{}", &addr);
    let listener = tokio::net::TcpListener::bind(&addr).await.unwrap();
    axum::serve(listener, app.into_make_service())
        .await
        .unwrap();
}

#[cfg(not(feature = "ssr"))]
pub fn main() {
    // no client-side main function
    // the client is mounted via the hydrate() entrypoint in lib.rs
}
