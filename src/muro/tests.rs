//! Muro tests: the reach endpoint, and the page rendered through the real
//! router (session cookie, shell, Suspense streaming). What an audience
//! reaches is proven in `crate::segments::audience_tests`.

use crate::auth::Role;
use crate::employees::ssr as legajo;
use crate::employees::EmployeeInput;
use crate::segments::audience::{Audience, AudienceReach};
use crate::segments::audience_picker::{AudienceDialog, Picker, AXES_UNAVAILABLE};
use crate::segments::{AxisKey, ValueKey, VALUE_NOT_FOUND};
use crate::tenant::DEMO_ORG_ID;
use crate::test_support::{attr, has_class, links, nesting_violations, open_tags};
use axum::body::{to_bytes, Body};
use axum::http::{
    header::{ACCEPT, CONTENT_TYPE, COOKIE, SET_COOKIE},
    Request, StatusCode,
};
use leptos::prelude::*;
use leptos::server_fn::ServerFn;
use tower::ServiceExt;
use uuid::Uuid;

/// Password shared by every seeded user.
const PASSWORD: &str = "muro-pass-123";

// ---------------------------------------------------------------------------
// Seeding
// ---------------------------------------------------------------------------

fn employee_input(first: &str, email: &str, department_id: Option<Uuid>) -> EmployeeInput {
    EmployeeInput {
        first_name: first.into(),
        last_name: "Prueba".into(),
        email: email.into(),
        position: "Analista".into(),
        department_id: department_id.map(|id| id.to_string()),
        manager_id: None,
        location: None,
        phone: None,
        hire_date: "2024-03-01".into(),
        birth_date: None,
    }
}

async fn organization(pool: &sqlx::PgPool, slug: &str) -> Uuid {
    sqlx::query_scalar("INSERT INTO organizations (name, slug) VALUES ($1, $1) RETURNING id")
        .bind(slug)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn department(pool: &sqlx::PgPool, tenant_id: Uuid, name: &str) -> Uuid {
    sqlx::query_scalar("INSERT INTO departments (tenant_id, name) VALUES ($1, $2) RETURNING id")
        .bind(tenant_id)
        .bind(name)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// An employee (legajo) of `tenant_id`; returns its id.
async fn employee(
    pool: &sqlx::PgPool,
    tenant_id: Uuid,
    first: &str,
    department_id: Option<Uuid>,
) -> Uuid {
    let email = format!("{}@{}.test", first.to_lowercase(), tenant_id.simple());
    legajo::save(
        pool,
        tenant_id,
        None,
        &employee_input(first, &email, department_id),
    )
    .await
    .unwrap()
}

async fn deactivate(pool: &sqlx::PgPool, employee_id: Uuid) {
    sqlx::query("UPDATE employees SET status = 'inactive' WHERE id = $1")
        .bind(employee_id)
        .execute(pool)
        .await
        .unwrap();
}

/// A demo-organization user with a legajo of its own; returns the legajo.
async fn user_with_legajo(
    pool: &sqlx::PgPool,
    email: &str,
    first: &str,
    role: Role,
    department_id: Option<Uuid>,
) -> Uuid {
    let employee_id = legajo::save(
        pool,
        DEMO_ORG_ID,
        None,
        &employee_input(first, email, department_id),
    )
    .await
    .unwrap();
    let hash = crate::auth::ssr::hash_password(PASSWORD).unwrap();
    sqlx::query(
        "INSERT INTO users (tenant_id, email, password_hash, role, employee_id) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(DEMO_ORG_ID)
    .bind(email)
    .bind(&hash)
    .bind(role.as_str())
    .bind(employee_id)
    .execute(pool)
    .await
    .unwrap();
    employee_id
}

/// Inserts a post straight into the table (the wall composer never pins);
/// pinned, above the ones that already are.
async fn insert_post(
    pool: &sqlx::PgPool,
    author_id: Uuid,
    kind: &str,
    title: Option<&str>,
    body: &str,
    pinned: bool,
) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO posts (tenant_id, author_id, kind, title, body, pinned, pin_seq) \
         VALUES ($1, $2, $3, $4, $5, $6, CASE WHEN $6 THEN nextval('posts_pin_seq') END) \
         RETURNING id",
    )
    .bind(DEMO_ORG_ID)
    .bind(author_id)
    .bind(kind)
    .bind(title)
    .bind(body)
    .bind(pinned)
    .fetch_one(pool)
    .await
    .unwrap()
}

// ---------------------------------------------------------------------------
// HTTP helpers
// ---------------------------------------------------------------------------

fn app(pool: sqlx::PgPool) -> axum::Router {
    crate::router::build_router(pool, get_configuration(None).unwrap().leptos_options)
}

fn form_body(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(key, value)| {
            let encode = |text: &str| -> String {
                text.bytes()
                    .map(|b| match b {
                        b'*' | b'-' | b'.' | b'_' | b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' => {
                            char::from(b).to_string()
                        }
                        b' ' => "+".to_string(),
                        _ => format!("%{b:02X}"),
                    })
                    .collect()
            };
            format!("{}={}", encode(key), encode(value))
        })
        .collect::<Vec<_>>()
        .join("&")
}

async fn text(response: axum::http::Response<Body>) -> String {
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    String::from_utf8(bytes.to_vec()).unwrap()
}

/// POSTs a form to a server-function endpoint; returns the status, the
/// `Set-Cookie` header and the body.
async fn post(
    app: &axum::Router,
    path: &str,
    body: &str,
    session: Option<&str>,
) -> (StatusCode, Option<String>, String) {
    let mut builder = Request::builder()
        .method("POST")
        .uri(path)
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded");
    if let Some(session) = session {
        builder = builder.header(COOKIE, format!("nexo_session={session}"));
    }
    let response = app
        .clone()
        .oneshot(builder.body(Body::from(body.to_string())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let session_cookie = response
        .headers()
        .get(SET_COOKIE)
        .map(|value| value.to_str().unwrap().to_string());
    (status, session_cookie, text(response).await)
}

/// Signs `email` in through the login server fn; returns the session token.
async fn login(app: &axum::Router, email: &str) -> String {
    let body = form_body(&[("email", email), ("password", PASSWORD)]);
    let (status, cookie, text) = post(app, crate::auth::Login::PATH, &body, None).await;
    assert_eq!(status, StatusCode::OK, "login for {email}: {text}");
    let cookie = cookie.expect("login sets the session cookie");
    cookie
        .strip_prefix("nexo_session=")
        .and_then(|rest| rest.split(';').next())
        .unwrap_or_else(|| panic!("no session cookie: {cookie}"))
        .to_string()
}

/// GETs a page as a browser does; returns status and body.
async fn page(app: &axum::Router, path: &str, session: &str) -> (StatusCode, String) {
    let request = Request::builder()
        .method("GET")
        .uri(path)
        .header(ACCEPT, "text/html")
        .header(COOKIE, format!("nexo_session={session}"))
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    (status, text(response).await)
}

/// The element that opens with the first tag containing `marker`, up to
/// its matching close (nesting-aware for the same tag name).
fn region<'a>(html: &'a str, marker: &str) -> &'a str {
    let tag = open_tags(html, marker)
        .into_iter()
        .next()
        .unwrap_or_else(|| panic!("no tag with {marker}"));
    let start = html.find(tag).unwrap();
    let name: String = tag[1..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect();
    let (open, close) = (format!("<{name}"), format!("</{name}>"));
    // `<p` must not match `<path`: the name ends the tag's name.
    let find_open = |from: usize| {
        html[from..]
            .match_indices(&open)
            .map(|(i, _)| i + from)
            .find(|&i| {
                html[i + open.len()..]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_whitespace() || c == '>' || c == '/')
            })
    };
    let mut depth = 0usize;
    let mut at = start;
    loop {
        let next_open = find_open(at + 1);
        let next_close = html[at..].find(&close).map(|i| i + at).expect("closes");
        match next_open {
            Some(o) if o < next_close => {
                depth += 1;
                at = o;
            }
            _ => {
                if depth == 0 {
                    return &html[start..next_close + close.len()];
                }
                depth -= 1;
                at = next_close + 1;
            }
        }
    }
}

/// JSON payloads streamed for the client's resources.
fn resolved_resources(body: &str) -> Vec<&str> {
    body.split("__RESOLVED_RESOURCES[")
        .skip(1)
        .filter_map(|rest| rest.split_once("] = \""))
        .map(|(_, value)| {
            let end = ["\";__", "\";</script>"]
                .iter()
                .filter_map(|close| value.find(close))
                .min()
                .unwrap_or(value.len());
            &value[..end]
        })
        .collect()
}

/// A Muro card as the artboard draws it: border `line`, radius `card`,
/// no shadow.
fn assert_flat_card(tag: &str) {
    for class in ["rounded-card", "border", "border-line", "bg-surface"] {
        assert!(has_class(tag, class), "{class} in {tag}");
    }
    let classes = attr(tag, "class").unwrap_or_default();
    assert!(
        !classes.split_whitespace().any(|c| c.starts_with("shadow")),
        "no shadow: {tag}"
    );
}

/// Suspense boundaries of the page (Leptos' `<!--s-…-o-->` markers).
fn suspense_boundaries(body: &str) -> usize {
    body.split("<!--s-")
        .skip(1)
        .filter(|rest| {
            rest.split("-->")
                .next()
                .is_some_and(|marker| marker.ends_with("-o"))
        })
        .count()
}

// ---------------------------------------------------------------------------
// Reach
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn reach_endpoint_is_scoped_to_the_session_tenant(pool: sqlx::PgPool) {
    let ventas = department(&pool, DEMO_ORG_ID, "Ventas").await;
    user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee, Some(ventas)).await;
    employee(&pool, DEMO_ORG_ID, "Beto", None).await;
    let org_b = organization(&pool, "org-b").await;
    let ventas_b = department(&pool, org_b, "Ventas B").await;
    employee(&pool, org_b, "Fede", Some(ventas_b)).await;
    let app = app(pool.clone());
    let session = login(&app, "ana@nexo.test").await;
    let area = |id: Uuid| {
        Audience::of(vec![ValueKey {
            axis: AxisKey::Area,
            id,
        }])
    };
    let reach = |audience: Audience, session: Option<String>| {
        let app = app.clone();
        async move {
            let body = leptos::serde_json::json!({ "audience": audience }).to_string();
            let mut request = Request::builder()
                .method("POST")
                .uri(AudienceReach::PATH)
                .header(CONTENT_TYPE, "application/json");
            if let Some(session) = session {
                request = request.header(COOKIE, format!("nexo_session={session}"));
            }
            let response = app
                .oneshot(request.body(Body::from(body)).unwrap())
                .await
                .unwrap();
            (response.status(), text(response).await)
        }
    };
    for (audience, expected) in [
        // Everybody: Ana and Beto (org B's Fede never counts).
        (Audience::Everyone, "2"),
        // Her own department: Ana only.
        (area(ventas), "1"),
    ] {
        let (status, body) = reach(audience.clone(), Some(session.clone())).await;
        assert_eq!(
            (status, body.as_str()),
            (StatusCode::OK, expected),
            "{audience:?}"
        );
    }
    // Another tenant's department is refused like one that does not exist.
    for id in [ventas_b, Uuid::new_v4()] {
        let (status, body) = reach(area(id), Some(session.clone())).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
        assert!(body.contains(VALUE_NOT_FOUND), "{body}");
    }

    // Signed out: no numbers.
    let (status, body) = reach(Audience::Everyone, None).await;
    assert_ne!(status, StatusCode::OK);
    assert!(body.contains("Necesitás iniciar sesión."), "{body}");
}

// ---------------------------------------------------------------------------
// Page
// ---------------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn muro_renders_two_columns_and_an_idle_composer(pool: sqlx::PgPool) {
    let ventas = department(&pool, DEMO_ORG_ID, "Ventas").await;
    user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee, Some(ventas)).await;
    employee(&pool, DEMO_ORG_ID, "Beto", None).await;
    let gone = employee(&pool, DEMO_ORG_ID, "Ceci", None).await;
    deactivate(&pool, gone).await;
    let app = app(pool.clone());
    let session = login(&app, "ana@nexo.test").await;

    for path in ["/panel", "/panel/muro"] {
        let (status, body) = page(&app, path, &session).await;
        assert_eq!(status, StatusCode::OK, "{path}");

        // Two columns: 600 px main + 400 px aside side by side from xl,
        // stacked (max 600 px) below it.
        let columns = open_tags(&body, r#"data-muro="columns""#);
        assert_eq!(columns.len(), 1, "{path}");
        for class in ["flex-col", "xl:flex-row", "gap-6", "pt-6"] {
            assert!(has_class(columns[0], class), "{path}: {class}");
        }
        let main = open_tags(&body, r#"data-muro="main""#)[0];
        for class in ["max-w-150", "xl:w-150"] {
            assert!(has_class(main, class), "{path}: main {class}");
        }
        let aside = open_tags(&body, r#"data-muro="aside""#)[0];
        for class in ["max-w-150", "xl:w-aside"] {
            assert!(has_class(aside, class), "{path}: aside {class}");
        }
        assert_eq!(attr(aside, "role"), Some("complementary"), "{path}");

        // Title, and no settings gear (no backing feature, S5).
        let main_html = region(&body, r#"data-muro="main""#);
        assert!(main_html.contains(">Muro</h1>"), "{path}");
        assert!(!main_html.contains(r#"data-icon="settings""#), "{path}");

        // The composer: the viewer, the audience, the reach (active people
        // of the tenant: Ana and Beto) and a disabled Publicar.
        let composer = region(&body, r#"data-muro="composer""#);
        assert!(composer.contains(">Ana Prueba<"), "{path}: viewer name");
        let choose = open_tags(composer, r#"id="muro-audiencia""#)[0];
        assert!(choose.starts_with("<button"), "{choose}");
        assert_eq!(attr(choose, "type"), Some("button"), "{choose}");
        assert_eq!(attr(choose, "aria-haspopup"), Some("dialog"));
        assert_eq!(
            attr(choose, "aria-label"),
            Some("Audiencia: Toda la empresa. Cambiar")
        );
        assert!(composer.contains(">Toda la empresa</span>"), "{path}");
        let sent = open_tags(composer, r#"name="audience""#)[0].replace("&quot;", "\"");
        assert!(
            sent.contains(&format!(r#"value="{}""#, Audience::Everyone.to_field())),
            "{sent}"
        );
        // A number for who is not RR.HH., not a list; nothing opened yet.
        let reach = region(composer, r#"id="muro-alcance""#);
        assert!(reach.contains("Alcance: 2 personas"), "{path}: {reach}");
        assert!(!reach.starts_with("<button"), "{path}: {reach}");
        // On a phone both are as big as a finger, and the reach, which goes
        // under the name, starts where it does.
        assert!(has_class(choose, "max-sm:min-h-11"), "{choose}");
        for class in ["_#muro-alcance]:min-h-11", "_#muro-alcance]:ml-12"] {
            assert_eq!(open_tags(composer, class).len(), 1, "{path}: {class}");
        }
        assert!(!body.contains("¿A quién le llega?"), "{path}");
        let textarea = open_tags(composer, r#"name="body""#)[0];
        assert!(textarea.starts_with("<textarea"), "{textarea}");
        // One 46 px line that grows with the text, without a resize grip.
        for class in [
            "min-h-11.5",
            "field-sizing-content",
            "resize-none",
            "rounded-control",
        ] {
            assert!(has_class(textarea, class), "{path}: {class} in {textarea}");
        }
        assert!(!has_class(textarea, "resize-y"), "{textarea}");
        assert_eq!(attr(textarea, "rows"), Some("1"), "{textarea}");
        let publish = open_tags(composer, r#"type="submit""#);
        assert_eq!(publish.len(), 1, "{path}: one submit");
        assert!(publish[0].contains(" disabled"), "{}", publish[0]);
        assert!(has_class(publish[0], "h-11.5!"), "{}", publish[0]);
        let after = &composer[composer.find(publish[0]).unwrap()..];
        assert!(after.contains("Publicar"), "{path}");
        // No dead controls (S5): attachments, GIF.
        for dead in ["Agregar foto", "GIF"] {
            assert!(!composer.contains(dead), "{path}: {dead}");
        }
        // A poll (T10 of `muro-interaccion`) is only offered: nothing of it
        // is there, nor sent, until it is asked for.
        let start = open_tags(composer, r#"id="muro-encuesta""#)[0];
        assert!(start.starts_with("<button"), "{start}");
        assert_eq!(attr(start, "type"), Some("button"), "{start}");
        assert!(composer.contains("Encuesta</button>"), "{composer}");
        assert!(!composer.contains("Pregunta"), "{composer}");
        let sent = open_tags(composer, r#"name="poll""#)[0];
        assert_eq!(attr(sent, "type"), Some("hidden"), "{sent}");
        assert_eq!(attr(sent, "value").unwrap_or_default(), "", "{sent}");

        // Nothing pinned: neither the banner nor the pinned card.
        assert!(!body.contains("Comunicados importantes"), "{path}");
        assert!(!body.contains("Publicaciones fijadas"), "{path}");

        // Flat cards, as in the artboard: border `line`, radius `card`,
        // no shadow.
        for marker in [
            r#"data-muro="composer""#,
            r#"data-muro="celebraciones""#,
            r#"data-muro="accesos""#,
        ] {
            assert_flat_card(open_tags(&body, marker)[0]);
        }

        // Top bar: below `sm` only the "N" mark shows; the link still
        // names the organization.
        let brand = open_tags(&body, "data-org-name")[0];
        assert_eq!(attr(brand, "aria-label"), Some("Nexo Demo, ir al inicio"));
        let brand_html = region(&body, "data-org-name");
        let name = open_tags(brand_html, "<span")
            .into_iter()
            .find(|tag| has_class(tag, "truncate"))
            .expect("organization name");
        assert!(has_class(name, "hidden"), "{name}");
        assert!(has_class(name, "sm:block"), "{name}");
        assert!(brand_html.contains(">Nexo Demo</span>"), "{brand_html}");
        assert_eq!(nesting_violations(&body), Vec::<String>::new(), "{path}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn banner_and_pinned_card_show_only_pinned_content(pool: sqlx::PgPool) {
    let author = user_with_legajo(&pool, "paula@nexo.test", "Paula", Role::Admin, None).await;
    // Unpinned content first: still no banner, no pinned card.
    insert_post(
        &pool,
        author,
        "news",
        Some("Noticia común"),
        "Cuerpo",
        false,
    )
    .await;
    insert_post(&pool, author, "post", None, "post-comun", false).await;
    let app = app(pool.clone());
    let session = login(&app, "paula@nexo.test").await;
    let (_, body) = page(&app, "/panel", &session).await;
    assert!(!body.contains("Comunicados importantes"));
    assert!(!body.contains("Publicaciones fijadas"));
    assert!(body.contains(">post-comun<"), "the feed shows the post");

    // Pinned news → the banner; pinned wall posts → the pinned card.
    insert_post(
        &pool,
        author,
        "news",
        Some("comunicado-fijado"),
        "Leer",
        true,
    )
    .await;
    insert_post(&pool, author, "post", None, "fijada-uno", true).await;
    let (_, body) = page(&app, "/panel", &session).await;

    let banner = region(&body, r#"aria-label="Comunicados importantes""#);
    assert_flat_card(open_tags(&body, r#"aria-label="Comunicados importantes""#)[0]);
    assert!(banner.contains(r#"data-icon="megaphone""#), "{banner}");
    let toggle = open_tags(banner, "aria-expanded")[0];
    assert!(toggle.starts_with("<button"), "{toggle}");
    assert_eq!(attr(toggle, "aria-expanded"), Some("false"), "collapsed");
    let controls = attr(toggle, "aria-controls").expect("aria-controls");
    let panel = open_tags(banner, &format!(r#"id="{controls}""#))[0];
    assert!(panel.contains(" hidden"), "{panel}");
    assert!(
        banner.contains(">comunicado-fijado<"),
        "the pinned news title"
    );
    assert!(!banner.contains("Noticia común"), "unpinned news stays out");
    assert!(
        links(banner)
            .iter()
            .any(|(href, _)| href == "/panel/noticias"),
        "links to Noticias"
    );

    let pinned = region(&body, r#"data-muro="pinned""#);
    assert_flat_card(open_tags(&body, r#"data-muro="pinned""#)[0]);
    assert!(pinned.contains(r#"data-icon="pin""#), "{pinned}");
    assert!(pinned.contains("Publicaciones fijadas"));
    let badge = open_tags(pinned, r#"aria-label="1 fijada""#);
    assert_eq!(badge.len(), 1, "count badge: {pinned}");
    assert!(pinned.contains(">fijada-uno<"));
    assert!(
        !pinned.contains("Ver todas"),
        "one pinned post: no Ver todas"
    );
    // The pinned post is not repeated in the feed.
    let feed = region(&body, r#"data-muro="feed""#);
    assert!(!feed.contains(">fijada-uno<"));
    assert!(feed.contains(">post-comun<"));

    // Two pinned posts: one shown, "Ver todas" expands the rest.
    insert_post(&pool, author, "post", None, "fijada-dos", true).await;
    let (_, body) = page(&app, "/panel", &session).await;
    let pinned = region(&body, r#"data-muro="pinned""#);
    assert_eq!(open_tags(pinned, r#"aria-label="2 fijadas""#).len(), 1);
    let see_all = open_tags(pinned, r#"data-muro="ver-todas""#)[0];
    assert!(see_all.starts_with("<button"), "{see_all}");
    assert_eq!(attr(see_all, "aria-expanded"), Some("false"));
    assert_eq!(nesting_violations(&body), Vec::<String>::new());
}

#[sqlx::test(migrations = "./migrations")]
async fn posts_render_reactions_comments_and_ver_mas(pool: sqlx::PgPool) {
    let author = user_with_legajo(&pool, "paula@nexo.test", "Paula", Role::Admin, None).await;
    let short = insert_post(&pool, author, "post", None, "post-corto", false).await;
    let long_body = format!("post-largo {}", "palabra ".repeat(80));
    insert_post(&pool, author, "post", None, long_body.trim(), false).await;
    sqlx::query(
        "INSERT INTO post_reactions (tenant_id, post_id, employee_id, kind) \
         VALUES ($1, $2, $3, 'like')",
    )
    .bind(DEMO_ORG_ID)
    .bind(short)
    .bind(author)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO post_comments (tenant_id, post_id, author_id, body) \
         VALUES ($1, $2, $3, 'comentario-uno')",
    )
    .bind(DEMO_ORG_ID)
    .bind(short)
    .bind(author)
    .execute(&pool)
    .await
    .unwrap();
    let app = app(pool.clone());
    let session = login(&app, "paula@nexo.test").await;
    let (_, body) = page(&app, "/panel", &session).await;

    let feed = region(&body, r#"data-muro="feed""#);
    let short_card = region(feed, &format!(r#"data-post="{short}""#));
    assert_flat_card(open_tags(feed, &format!(r#"data-post="{short}""#))[0]);
    assert!(short_card.contains(">Paula Prueba<"), "author");
    let audience = region(short_card, "data-audience");
    assert!(audience.contains("Audiencia. "), "{audience}");
    assert!(audience.contains("Toda la empresa"), "{audience}");
    // The counter of 👍: pressed (the viewer reacted), with its count.
    let reaction = open_tags(short_card, "aria-pressed")[0];
    assert!(reaction.starts_with("<button"), "{reaction}");
    assert_eq!(attr(reaction, "aria-pressed"), Some("true"));
    assert_eq!(attr(reaction, "type"), Some("button"));
    assert_eq!(
        attr(reaction, "aria-label"),
        Some("Me gusta, 1. Es tu reacción: tocá para quitarla"),
        "{reaction}"
    );
    // A pill with the emoji and the count, as in the artboard.
    let reaction_html = region(short_card, "aria-pressed");
    assert!(reaction_html.contains(">👍</span>"), "{reaction_html}");
    assert!(reaction_html.contains(">1</span>"), "{reaction_html}");
    assert!(!reaction_html.contains(">Me gusta<"), "{reaction_html}");
    // Comments: a collapsed list with its count, and the comment form.
    let toggle = open_tags(short_card, r#"data-muro="comentarios""#)[0];
    assert_eq!(attr(toggle, "aria-expanded"), Some("false"), "{toggle}");
    assert!(short_card.contains("1 comentario"), "count");
    assert!(short_card.contains(">comentario-uno<"), "the comment");
    // A short post has no "Ver más"; a long one does, clamped.
    assert!(!short_card.contains("Ver más"));
    let long_tag = open_tags(feed, r#"data-post=""#)
        .into_iter()
        .find(|tag| !tag.contains(&short.to_string()))
        .unwrap();
    let long_card = region(feed, long_tag);
    let more = open_tags(long_card, r#"data-muro="ver-mas""#)[0];
    assert_eq!(attr(more, "aria-expanded"), Some("false"), "{more}");
    assert!(long_card.contains("line-clamp-5"), "clamped body");
    // Its author's menu, closed, on each card, and on the comment of the
    // short one (who else finds them is in `crate::router`'s tests).
    for (card, count) in [(short_card, 2), (long_card, 1)] {
        let menus = open_tags(card, r#"aria-haspopup="menu""#);
        assert_eq!(menus.len(), count, "{card}");
        for menu in menus {
            assert_eq!(attr(menu, "aria-expanded"), Some("false"));
        }
    }
    assert_eq!(nesting_violations(&body), Vec::<String>::new());
}

#[sqlx::test(migrations = "./migrations")]
async fn celebrations_card_has_filters_dates_and_rows(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee, None).await;
    let cumple = employee(&pool, DEMO_ORG_ID, "Camila", None).await;
    let aniversario = employee(&pool, DEMO_ORG_ID, "Kevin", None).await;
    // Every hire anniversary ~60 days away (outside the 30-day window),
    // so only the two dates below are present whatever today is.
    sqlx::query("UPDATE employees SET hire_date = CURRENT_DATE + 60 - interval '3 years'")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE employees SET birth_date = CURRENT_DATE - interval '30 years' WHERE id = $1",
    )
    .bind(cumple)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE employees SET hire_date = CURRENT_DATE + 3 - interval '5 years' WHERE id = $1",
    )
    .bind(aniversario)
    .execute(&pool)
    .await
    .unwrap();
    let app = app(pool.clone());
    let session = login(&app, "ana@nexo.test").await;
    let (_, body) = page(&app, "/panel", &session).await;

    let card = region(&body, r#"data-muro="celebraciones""#);
    assert!(card.contains(">Celebraciones</h2>"));
    // Filter chips, "Todas" pressed.
    let group = region(card, r#"aria-label="Filtrar celebraciones""#);
    let chips = open_tags(group, "aria-pressed");
    assert_eq!(chips.len(), 3, "{group}");
    assert_eq!(attr(chips[0], "aria-pressed"), Some("true"));
    assert_eq!(attr(chips[1], "aria-pressed"), Some("false"));
    assert_eq!(attr(chips[2], "aria-pressed"), Some("false"));
    for label in ["Todas", "Cumpleaños", "Aniversarios"] {
        assert!(group.contains(label), "{label}");
    }
    // The artboard's chips: 40 px, radius `control`, 14/600, soft brand
    // fill; the pressed one has a stronger fill and a check.
    for chip in &chips {
        assert!(chip.starts_with("<button"), "{chip}");
        assert_eq!(attr(chip, "type"), Some("button"), "{chip}");
        for class in [
            "h-10",
            "rounded-control",
            "text-sm",
            "font-semibold",
            "text-brand-700",
        ] {
            assert!(has_class(chip, class), "{class} in {chip}");
        }
        assert!(!has_class(chip, "rounded-pill"), "{chip}");
    }
    assert!(has_class(chips[0], "bg-brand-100"), "{}", chips[0]);
    assert!(has_class(chips[1], "bg-brand-50"), "{}", chips[1]);
    let chip_html: Vec<&str> = group
        .match_indices("<button")
        .map(|(at, _)| region(&group[at..], "aria-pressed"))
        .collect();
    assert!(
        chip_html[0].contains(r#"data-icon="check""#),
        "{}",
        chip_html[0]
    );
    for chip in &chip_html[1..] {
        assert!(!chip.contains(r#"data-icon="check""#), "{chip}");
    }
    // Date tabs: today first and selected, then the anniversary's date.
    let tabs = open_tags(card, r#"role="tab""#);
    assert_eq!(tabs.len(), 2, "{card}");
    assert_eq!(attr(tabs[0], "aria-selected"), Some("true"));
    assert_eq!(attr(tabs[1], "aria-selected"), Some("false"));
    let tablist = region(card, r#"role="tablist""#);
    assert!(tablist.contains("(hoy)"), "{tablist}");
    // Today's panel: the birthday row.
    let panel = region(card, r#"role="tabpanel""#);
    assert!(panel.contains(">Camila Prueba<"), "{panel}");
    assert!(panel.contains("Cumpleaños"));
    assert!(!panel.contains("Kevin"), "other dates stay in their tab");
    assert!(links(card)
        .iter()
        .any(|(href, _)| href == "/panel/celebraciones"));
}

#[sqlx::test(migrations = "./migrations")]
async fn quick_access_follows_the_role(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee, None).await;
    let leader = user_with_legajo(&pool, "lider@nexo.test", "Lía", Role::Leader, None).await;
    // A stored leader is a Líder while they have an active direct report
    // (S16, T9 of `odd/tasks/usuarios-roles-ajustes.md`).
    let mut report = employee_input("Reporte", "reporte@nexo.test", None);
    report.manager_id = Some(leader.to_string());
    legajo::save(&pool, DEMO_ORG_ID, None, &report)
        .await
        .unwrap();
    user_with_legajo(&pool, "sola@nexo.test", "Sola", Role::Leader, None).await;
    let app = app(pool.clone());
    let base = [
        "/panel/vacaciones",
        "/panel/asistencia",
        "/panel/legajo",
        "/panel/organigrama",
        "/panel/reconocimientos",
    ];

    for (email, approvals) in [("ana@nexo.test", false), ("lider@nexo.test", true)] {
        let session = login(&app, email).await;
        let (_, body) = page(&app, "/panel", &session).await;
        let card = region(&body, r#"data-muro="accesos""#);
        assert!(card.contains(">Accesos rápidos</h2>"));
        let hrefs: Vec<String> = links(card).into_iter().map(|(href, _)| href).collect();
        for route in base {
            assert!(hrefs.iter().any(|h| h == route), "{email}: {route}");
        }
        assert_eq!(
            hrefs.iter().any(|h| h == "/panel/aprobaciones"),
            approvals,
            "{email}: approvals per role"
        );
        // Every tile is a 64 px circle with a name and a visible tooltip.
        for tile in open_tags(card, "<a ") {
            assert!(has_class(tile, "size-16"), "{tile}");
            assert!(has_class(tile, "rounded-pill"), "{tile}");
            let label = attr(tile, "aria-label").expect("aria-label");
            assert!(
                card.contains(&format!(">{label}</span>")),
                "tooltip {label}"
            );
        }
    }
    // A stored leader with no active direct report is no Líder any more: no
    // approvals tile.
    let session = login(&app, "sola@nexo.test").await;
    let (_, body) = page(&app, "/panel", &session).await;
    let card = region(&body, r#"data-muro="accesos""#);
    assert!(
        !links(card)
            .iter()
            .any(|(href, _)| href == "/panel/aprobaciones"),
        "a stored leader without reports has no approvals tile: {card}"
    );
}

/// When the axes cannot be read, a post can still go to everybody.
#[sqlx::test(migrations = "./migrations")]
async fn the_composer_works_without_the_axes(pool: sqlx::PgPool) {
    user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee, None).await;
    let app = app(pool.clone());
    let session = login(&app, "ana@nexo.test").await;
    sqlx::query("ALTER TABLE segment_values RENAME TO segment_values_away")
        .execute(&pool)
        .await
        .unwrap();
    for path in ["/panel", "/panel/muro"] {
        let (status, body) = page(&app, path, &session).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        let composer = region(&body, r#"data-muro="composer""#);
        for text in [">Toda la empresa</span>", "Alcance: 1 persona<", "Publicar"] {
            assert!(composer.contains(text), "{path}: {text}: {composer}");
        }
    }
    let everyone = Audience::Everyone.to_field();
    let form = form_body(&[
        ("kind", "post"),
        ("audience", &everyone),
        ("body", "Para todos"),
    ]);
    let (status, _, answer) =
        post(&app, crate::comms::CreatePost::PATH, &form, Some(&session)).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let (_, body) = page(&app, "/panel/muro", &session).await;
    assert!(body.contains("Para todos"), "{body}");
}

/// The dialog of the composer then has «Segmentar» off and says why.
#[test]
fn the_audience_dialog_says_why_it_cannot_segment() {
    let dialog = |unavailable: bool| {
        Owner::new().with(|| {
            view! {
                <AudienceDialog
                    saved=Picker::new(Ok(1))
                    draft=Picker::new(Ok(1))
                    open=RwSignal::new(true)
                    axes=Vec::new()
                    unavailable
                    asked=RwSignal::new(None)
                />
            }
            .to_html()
        })
    };
    let html = dialog(true);
    assert!(html.contains(AXES_UNAVAILABLE), "{html}");
    let segment = open_tags(&html, r#"value="segmentar""#)[0];
    assert!(segment.contains(" disabled"), "{segment}");
    let everyone = open_tags(&html, r#"value="todos""#)[0];
    assert!(everyone.contains(" checked"), "{everyone}");
    assert!(!everyone.contains(" disabled"), "{everyone}");
    // With the axes read, as before.
    let html = dialog(false);
    assert!(!html.contains(AXES_UNAVAILABLE), "{html}");
    let segment = open_tags(&html, r#"value="segmentar""#)[0];
    assert!(!segment.contains(" disabled"), "{segment}");
}

/// «Programadas», loaded whole, sends what it renders, and once: the browser
/// finds the same page.
#[sqlx::test(migrations = "./migrations")]
async fn programadas_streams_the_data_it_renders(pool: sqlx::PgPool) {
    let author = user_with_legajo(&pool, "paula@nexo.test", "Paula", Role::Admin, None).await;
    // Far enough for any day the tests run.
    sqlx::query(
        "INSERT INTO posts (tenant_id, author_id, kind, body, publish_at, seq) \
         VALUES ($1, $2, 'post', 'pendiente-stream', '2999-01-01T12:00:00Z', NULL)",
    )
    .bind(DEMO_ORG_ID)
    .bind(author)
    .execute(&pool)
    .await
    .unwrap();
    let app = app(pool.clone());
    let session = login(&app, "paula@nexo.test").await;
    let (status, body) = page(&app, "/panel/muro/programadas", &session).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains(">pendiente-stream</p>"), "{body}");
    let resources = resolved_resources(&body);
    let of = |data: &&&str| data.contains("pendiente-stream");
    assert_eq!(resources.iter().filter(of).count(), 1, "{resources:?}");
    assert_eq!(nesting_violations(&body), Vec::<String>::new());
}

#[sqlx::test(migrations = "./migrations")]
async fn muro_streams_the_data_of_every_suspense(pool: sqlx::PgPool) {
    let author = user_with_legajo(&pool, "paula@nexo.test", "Paula", Role::Admin, None).await;
    insert_post(&pool, author, "post", None, "muro-stream", false).await;
    insert_post(&pool, author, "news", Some("banner-stream"), "Leer", true).await;
    let cumple = employee(&pool, DEMO_ORG_ID, "Celestream", None).await;
    sqlx::query(
        "UPDATE employees SET birth_date = CURRENT_DATE - interval '30 years' WHERE id = $1",
    )
    .bind(cumple)
    .execute(&pool)
    .await
    .unwrap();
    let app = app(pool.clone());
    let session = login(&app, "paula@nexo.test").await;

    for path in ["/panel", "/panel/muro"] {
        let (_, body) = page(&app, path, &session).await;
        let boundaries = suspense_boundaries(&body);
        let resources = resolved_resources(&body);
        // One resource is the shell's session guard; the Muro has one per
        // data source (viewer, audiences, news, feed, celebrations), more
        // than its boundaries.
        assert!(boundaries >= 4, "{path}: {boundaries} boundaries");
        assert!(
            resources.len() > boundaries,
            "{path}: {boundaries} boundaries, {} resources",
            resources.len()
        );
        for marker in ["muro-stream", "banner-stream", "Celestream", "Paula Prueba"] {
            assert!(body.contains(marker), "{path}: renders {marker}");
            assert!(
                resources.iter().any(|data| data.contains(marker)),
                "{path}: {marker} rendered but not streamed"
            );
        }
    }
}
