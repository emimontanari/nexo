//! T6 verifier probes of what S11 adds (S11 of
//! `odd/tasks/vacaciones-cierre.md`): an inactive legajo cannot sign in and
//! never leaks why, its attempts count as failures for the limiter, its open
//! sessions stop working at once, and a reactivated legajo signs in again
//! with nothing else restored.

use super::t6_common::{link, seed_legajo, try_login, user_id};
use super::*;
use crate::auth::{AuthUser, Role};

const DEACT: &str = "Tu cuenta está desactivada. Hablá con Recursos Humanos.";
const OWN: &str =
    "No podés desactivar tu propio legajo. Pedile a otra persona de Recursos Humanos que lo haga.";
const LAST: &str =
    "No se puede desactivar: es la única cuenta de administración activa de la empresa.";

async fn linked(pool: &sqlx::PgPool, tenant: Uuid, email: &str, role: &str, status: &str) -> Uuid {
    seed_user_in(pool, tenant, email, role).await;
    let id = seed_legajo(pool, tenant, email, status).await;
    link(pool, email, id).await;
    id
}

/// Every row the module writes, as one digest: nothing changed when it is
/// the same before and after.
async fn snapshot(pool: &sqlx::PgPool) -> String {
    sqlx::query_scalar(
        "SELECT md5(\
           coalesce((SELECT string_agg(row_to_json(e)::text, '|' ORDER BY id) FROM employees e), '') || '#' || \
           coalesce((SELECT string_agg(row_to_json(l)::text, '|' ORDER BY id) FROM leave_requests l), '') || '#' || \
           coalesce((SELECT string_agg(row_to_json(u)::text, '|' ORDER BY id) FROM users u), '') || '#' || \
           coalesce((SELECT string_agg(row_to_json(s)::text, '|' ORDER BY token_hash) FROM sessions s), ''))",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn sess(pool: &sqlx::PgPool, email: &str) -> i64 {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM sessions s JOIN users u ON u.id = s.user_id WHERE u.email = $1",
    )
    .bind(email)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn admins_able(pool: &sqlx::PgPool, tenant: Uuid) -> i64 {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM users u \
         LEFT JOIN employees e ON e.id = u.employee_id AND e.tenant_id = u.tenant_id \
         WHERE u.tenant_id = $1 AND u.role = 'admin' AND e.status IS DISTINCT FROM 'inactive'",
    )
    .bind(tenant)
    .fetch_one(pool)
    .await
    .unwrap()
}

fn headers_of(r: &axum::http::Response<Body>) -> Vec<(String, String)> {
    r.headers()
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or("?").to_string()))
        .collect()
}

async fn about(app: axum::Router, ep: &'static str, id: Uuid, tok: &str) -> (StatusCode, String) {
    let r = form_post(app, ep, &form_body(&[("id", &id.to_string())]), Some(tok)).await;
    (r.status(), body_text(r).await)
}

fn short(b: &str) -> &'static str {
    if b.contains(LAST) {
        "LAST"
    } else if b.contains("Necesitás iniciar sesión.") {
        "SIGNIN"
    } else if b.contains(OWN) {
        "OWN"
    } else {
        "OTHER"
    }
}

// ---- item 1: the right password of an inactive legajo never signs in ----

#[sqlx::test(migrations = "./migrations")]
async fn t6p_item1_inactive_right_password(pool: sqlx::PgPool) {
    let l = linked(&pool, DEMO_ORG_ID, "baja@nexo.test", "employee", "active").await;
    sqlx::query("UPDATE employees SET status='inactive' WHERE id=$1")
        .bind(l)
        .execute(&pool)
        .await
        .unwrap();
    let app = test_router(pool.clone());
    let r = login_attempt(app.clone(), "baja@nexo.test", PASSWORD).await;
    let st = r.status();
    let h = headers_of(&r);
    let body = body_text(r).await;
    assert_eq!(st, StatusCode::INTERNAL_SERVER_ERROR, "{body}");
    assert!(h.iter().all(|(k, _)| k != "set-cookie"), "{h:?}");
    assert!(body.contains(DEACT), "{body}");
    assert_eq!(session_count(&pool).await, 0);

    // The email is matched like any other: case and surrounding spaces make
    // no difference, and the answer is the same.
    let (st2, tok2, b2) = try_login(app.clone(), "  BAJA@Nexo.test ", PASSWORD).await;
    assert_eq!(st2, StatusCode::INTERNAL_SERVER_ERROR, "{b2}");
    assert_eq!(tok2, None);
    assert!(b2.contains(DEACT), "{b2}");

    // A browser form post (Accept: text/html) answers the same, without a
    // cookie.
    let req = Request::builder()
        .method("POST")
        .uri(Login::PATH)
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(axum::http::header::ACCEPT, "text/html")
        .body(Body::from(form_body(&[
            ("email", "baja@nexo.test"),
            ("password", PASSWORD),
        ])))
        .unwrap();
    let r = app.clone().oneshot(req).await.unwrap();
    assert_eq!(r.status(), StatusCode::FOUND, "the form redirect");
    assert_eq!(set_cookie(&r), None);
    assert_eq!(session_count(&pool).await, 0);
}

// ---- item 2: no leak: the same answer, byte for byte ----

/// A right password on an inactive legajo, a wrong password on an active
/// one and an unknown email are indistinguishable: the same status, headers
/// and body. (The verifier also measured the answer times; that comparison
/// is inherently timing-based, so it is not pinned here: the byte-identical
/// answer is what the test holds.)
#[sqlx::test(migrations = "./migrations")]
async fn t6p_item2_no_leak(pool: sqlx::PgPool) {
    let l = linked(&pool, DEMO_ORG_ID, "baja@nexo.test", "employee", "active").await;
    sqlx::query("UPDATE employees SET status='inactive' WHERE id=$1")
        .bind(l)
        .execute(&pool)
        .await
        .unwrap();
    linked(&pool, DEMO_ORG_ID, "activa@nexo.test", "employee", "active").await;
    let lim = LoginRateLimiter::with_backoff(
        1_000_000,
        Duration::from_millis(1),
        Duration::from_millis(1),
    );
    let app = test_router_with(pool.clone(), lim);
    let cases = [
        ("baja@nexo.test", "incorrecta"),
        ("activa@nexo.test", "incorrecta"),
        ("nadie@nexo.test", "incorrecta"),
    ];
    let mut shapes = Vec::new();
    for (e, p) in cases {
        let r = login_attempt(app.clone(), e, p).await;
        let st = r.status().as_u16();
        let h = headers_of(&r);
        let b = to_bytes(r.into_body(), usize::MAX).await.unwrap().to_vec();
        shapes.push((st, h, b));
    }
    assert_eq!(shapes[0], shapes[1], "inactive-wrong vs active-wrong");
    assert_eq!(shapes[0], shapes[2], "inactive-wrong vs unknown");
    assert!(
        String::from_utf8_lossy(&shapes[0].2).contains("Credenciales inválidas."),
        "{:?}",
        String::from_utf8_lossy(&shapes[0].2)
    );
}

// ---- item 3: the limiter counts an inactive legajo's attempt as a failure ----

#[sqlx::test(migrations = "./migrations")]
async fn t6p_item3_limiter(pool: sqlx::PgPool) {
    for e in ["baja@nexo.test", "baja2@nexo.test", "baja3@nexo.test"] {
        let l = linked(&pool, DEMO_ORG_ID, e, "employee", "active").await;
        sqlx::query("UPDATE employees SET status='inactive' WHERE id=$1")
            .bind(l)
            .execute(&pool)
            .await
            .unwrap();
    }
    seed_user(&pool, "valida@nexo.test", "employee").await;
    seed_user(&pool, "x@nexo.test", "employee").await;
    let limiter = fast_backoff_limiter();
    let app = test_router_with(pool.clone(), limiter.clone());
    let peer = |n: u8| -> SocketAddr { format!("198.51.100.{n}:5000").parse().unwrap() };

    // 5 attempts with the right password of an inactive legajo and 5 wrong
    // passwords leave the same delay.
    for _ in 0..5 {
        let r = login_from(app.clone(), peer(1), "baja@nexo.test", PASSWORD, None).await;
        assert!(body_text(r).await.contains(DEACT));
        login_from(app.clone(), peer(2), "x@nexo.test", "mala", None).await;
    }
    let de = limiter.acquire("baja@nexo.test", None).unwrap().delay();
    let dx = limiter.acquire("x@nexo.test", None).unwrap().delay();
    assert_eq!(de, Duration::from_millis(50));
    assert_eq!(de, dx);

    // 3 wrong and then 3 with the right password of an inactive legajo: the
    // backoff keeps doubling (a success would have refunded it).
    for _ in 0..3 {
        login_from(app.clone(), peer(3), "baja2@nexo.test", "mala", None).await;
    }
    for _ in 0..3 {
        login_from(app.clone(), peer(3), "baja2@nexo.test", PASSWORD, None).await;
    }
    assert_eq!(
        limiter.acquire("baja2@nexo.test", None).unwrap().delay(),
        Duration::from_millis(100)
    );

    // 20 attempts from one address, then the right password of a real
    // account from it: refused as too many attempts.
    let mut g = Vec::new();
    for i in 0..20 {
        let email = if i % 2 == 0 {
            "baja3@nexo.test"
        } else {
            "baja2@nexo.test"
        };
        g.push(
            login_from(app.clone(), peer(6), email, PASSWORD, None)
                .await
                .status()
                .as_u16(),
        );
    }
    assert_eq!(g, [500; 20]);
    let r = login_from(app.clone(), peer(6), "valida@nexo.test", PASSWORD, None).await;
    assert_eq!(r.status(), StatusCode::TOO_MANY_REQUESTS);
    assert!(body_text(r).await.contains(TOO_MANY_ATTEMPTS));

    // An active account's successes are unaffected.
    for _ in 0..10 {
        let r = login_from(app.clone(), peer(7), "valida@nexo.test", PASSWORD, None).await;
        assert_eq!(r.status(), StatusCode::OK);
        assert!(set_cookie(&r).is_some());
    }
    assert_eq!(
        limiter.acquire("valida@nexo.test", None).unwrap().delay(),
        Duration::ZERO
    );
    // No session was opened for any of the inactive legajos.
    for e in ["baja@nexo.test", "baja2@nexo.test", "baja3@nexo.test"] {
        assert_eq!(sess(&pool, e).await, 0, "{e}");
    }
}

// ---- item 4: the open sessions of an inactive legajo stop working ----

#[sqlx::test(migrations = "./migrations")]
async fn t6p_item4_open_sessions(pool: sqlx::PgPool) {
    seed_user(&pool, "admin@nexo.test", "admin").await;
    let c = linked(&pool, DEMO_ORG_ID, "colab@nexo.test", "employee", "active").await;
    linked(&pool, DEMO_ORG_ID, "colega@nexo.test", "leader", "active").await;
    let org_b = seed_org(&pool, "t6-b").await;
    linked(&pool, org_b, "e@b.test", "employee", "active").await;
    // Another company's account linked (cross-tenant) to C's legajo: it is
    // not C's account here, so its session stays.
    seed_user_in(&pool, org_b, "f@b.test", "admin").await;
    link(&pool, "f@b.test", c).await;
    let app = test_router(pool.clone());
    let admin = login(app.clone(), "admin@nexo.test").await;
    let c1 = login(app.clone(), "colab@nexo.test").await;
    let c2 = login(app.clone(), "colab@nexo.test").await;
    let d = login(app.clone(), "colega@nexo.test").await;
    let e = login(app.clone(), "e@b.test").await;
    let f = login(app.clone(), "f@b.test").await;
    assert_eq!(
        page_get(app.clone(), "/panel", Some(&c1)).await.0,
        StatusCode::OK
    );

    let (status, body) = about(app.clone(), DeactivateEmployee::PATH, c, &admin).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, "0", "no future leave to cancel");

    // Both of C's sessions stop working at once, in the pages and in the
    // server fns.
    for (who, tok) in [("c1", &c1), ("c2", &c2)] {
        let (st, loc, _) = page_get(app.clone(), "/panel", Some(tok)).await;
        let (st2, loc2, _) = page_get(app.clone(), "/panel/vacaciones", Some(tok)).await;
        assert_eq!(
            (st, loc.as_deref()),
            (StatusCode::FOUND, Some("/acceso")),
            "{who}"
        );
        assert_eq!(
            (st2, loc2.as_deref()),
            (StatusCode::FOUND, Some("/acceso")),
            "{who}"
        );
        let cu = body_text(form_post(app.clone(), CurrentUser::PATH, "", Some(tok)).await).await;
        assert_eq!(cu, "null", "{who}");
        let ef = body_text(
            form_post(
                app.clone(),
                crate::employees::EmployeeForm::PATH,
                "",
                Some(tok),
            )
            .await,
        )
        .await;
        assert!(ef.contains("Necesitás iniciar sesión."), "{who}: {ef}");
    }
    assert_eq!(sess(&pool, "colab@nexo.test").await, 0);
    // Nobody else loses theirs: the admin, the colleague, and the other
    // company's account whose legajo is C's.
    for (who, email) in [
        ("admin", "admin@nexo.test"),
        ("colega", "colega@nexo.test"),
        ("e", "e@b.test"),
        ("f", "f@b.test"),
    ] {
        assert_eq!(sess(&pool, email).await, 1, "{who}");
    }
    for (who, tok) in [("admin", &admin), ("colega", &d), ("e", &e), ("f", &f)] {
        let (st, _, _) = page_get(app.clone(), "/panel", Some(tok)).await;
        assert_eq!(st, StatusCode::OK, "{who}");
    }

    // Reactivated from the app (S11): the old cookies stay dead and a new
    // sign-in works.
    let (status, body) = about(app.clone(), ReactivateEmployee::PATH, c, &admin).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (st, loc, _) = page_get(app.clone(), "/panel", Some(&c1)).await;
    assert_eq!((st, loc.as_deref()), (StatusCode::FOUND, Some("/acceso")));
    let (lst, tok, _) = try_login(app.clone(), "colab@nexo.test", PASSWORD).await;
    assert_eq!(lst, StatusCode::OK);
    let tok = tok.expect("a new session");
    let (pst, _, _) = page_get(app.clone(), "/panel", Some(&tok)).await;
    assert_eq!(pst, StatusCode::OK);
}

// ---- item 6: nobody locks the company out of administration ----

#[sqlx::test(migrations = "./migrations")]
async fn t6p_item6_own_legajo_nothing_written(pool: sqlx::PgPool) {
    let own = linked(&pool, DEMO_ORG_ID, "admin@nexo.test", "admin", "active").await;
    seed_user(&pool, "rrhh@nexo.test", "admin").await;
    sqlx::query(
        "INSERT INTO leave_requests (tenant_id, employee_id, leave_type_id, start_date, end_date, status) \
         SELECT $1, $2, id, CURRENT_DATE + 60, CURRENT_DATE + 62, 'approved' FROM leave_types WHERE tenant_id = $1 AND code = 'vacaciones'",
    ).bind(DEMO_ORG_ID).bind(own).execute(&pool).await.unwrap();
    let app = test_router(pool.clone());
    let tok = login(app.clone(), "admin@nexo.test").await;
    let before = snapshot(&pool).await;
    // The confirmation count and the deactivation both refuse it.
    for ep in [FutureLeaveToCancel::PATH, DeactivateEmployee::PATH] {
        let (status, body) = about(app.clone(), ep, own, &tok).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{ep}: {body}");
        assert!(body.contains(OWN), "{ep}: {body}");
    }
    assert_eq!(before, snapshot(&pool).await, "nothing written");
}

/// The last-admin rule for the only case that reaches it: an admin whose
/// own legajo is inactive (a stale session). Another admin counts only when
/// its account could still sign in: no legajo, or an active one of this
/// company. A leader never counts.
#[sqlx::test(migrations = "./migrations")]
async fn t6p_item6_last_admin_variants(pool: sqlx::PgPool) {
    let other = seed_org(&pool, "t6-otra").await;
    seed_user_in(&pool, other, "admin@otra.test", "admin").await;
    let foreign_inactive = seed_legajo(&pool, other, "foreign@otra.test", "inactive").await;
    // variant -> the extra account of the same tenant, and whether it
    // saves the company from the last-admin rule.
    for (n, (extra, allowed)) in [
        ("none", false),
        ("nolegajo", true),
        ("foreign_inactive_link", true),
        ("inactive_admin", false),
        ("active_nonadmin", false),
    ]
    .into_iter()
    .enumerate()
    {
        let org = seed_org(&pool, &format!("t6-v{n}")).await;
        let la = linked(&pool, org, &format!("a{n}@v.test"), "admin", "active").await;
        let lb = linked(&pool, org, &format!("b{n}@v.test"), "admin", "inactive").await;
        match extra {
            "nolegajo" => seed_user_in(&pool, org, &format!("x{n}@v.test"), "admin").await,
            "foreign_inactive_link" => {
                seed_user_in(&pool, org, &format!("x{n}@v.test"), "admin").await;
                link(&pool, &format!("x{n}@v.test"), foreign_inactive).await;
            }
            "inactive_admin" => {
                linked(&pool, org, &format!("x{n}@v.test"), "admin", "inactive").await;
            }
            "active_nonadmin" => {
                linked(&pool, org, &format!("x{n}@v.test"), "leader", "active").await;
            }
            _ => {}
        }
        let actor = AuthUser {
            id: user_id(&pool, &format!("b{n}@v.test")).await,
            tenant_id: org,
            email: format!("b{n}@v.test"),
            role: Role::Admin,
            employee_id: Some(lb),
            employee_full_name: None,
        };
        let today = crate::leaves::clock::today(&pool, org).await.unwrap();
        let before = snapshot(&pool).await;
        let fl = crate::employees::ssr::future_leave(&pool, &actor, la, today).await;
        let de = crate::employees::ssr::deactivate(&pool, &actor, la, today).await;
        let written = before != snapshot(&pool).await;
        if allowed {
            assert!(fl.is_ok(), "{extra}: {fl:?}");
            assert_eq!(de.unwrap(), 0, "{extra}");
            assert!(written, "{extra}: the deactivation was written");
        } else {
            for reason in [
                fl.map(|_| ()).map_err(|e| e.to_string()),
                de.map(|_| ()).map_err(|e| e.to_string()),
            ] {
                assert!(
                    reason.unwrap_err().contains(LAST),
                    "{extra}: not the last-admin rule"
                );
            }
            assert!(!written, "{extra}: nothing written");
        }
    }
}

/// How one deactivation of a race answered: it deactivated its target
/// (`Done`; there was no future leave to cancel), it was refused as the
/// last admin (`Last`), or its actor's own legajo was already inactive when
/// the request was authenticated (`SignIn`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outcome {
    Done,
    Last,
    SignIn,
}

/// The outcome of a deactivation answered over HTTP; any other answer fails.
fn outcome(r: &(StatusCode, String)) -> Outcome {
    match (r.0, short(&r.1)) {
        (StatusCode::OK, _) if r.1 == "0" => Outcome::Done,
        (StatusCode::INTERNAL_SERVER_ERROR, "LAST") => Outcome::Last,
        (StatusCode::INTERNAL_SERVER_ERROR, "SIGNIN") => Outcome::SignIn,
        _ => panic!("not a known outcome: {r:?}"),
    }
}

/// One admin of a cycle: its email, its active legajo and a session token.
struct Admin {
    email: String,
    legajo: Uuid,
    tok: String,
}

/// `n` admins of `org`, each with an active legajo and signed in.
async fn seed_admins(
    pool: &sqlx::PgPool,
    app: &axum::Router,
    org: Uuid,
    tag: &str,
    n: usize,
) -> Vec<Admin> {
    let mut admins = Vec::new();
    for who in ["a", "b", "c"].into_iter().take(n) {
        let email = format!("{who}{tag}@r.test");
        let legajo = linked(pool, org, &email, "admin", "active").await;
        let tok = login(app.clone(), &email).await;
        admins.push(Admin { email, legajo, tok });
    }
    admins
}

/// What every interleaving of a deactivation cycle must leave. `answers`
/// are (actor, target, outcome) as indexes into `admins`; every admin is
/// the target of exactly one request (2 or 3 admins).
///
/// A refusal needs a deactivation that already committed: `Last` means
/// every other admin was already inactive, `SignIn` that the actor's own
/// legajo was. Each success takes away one distinct admin, and the last
/// active one is never taken. So exactly n - 1 requests succeed and one is
/// refused, whatever the order (with 3 admins, one success could take away
/// only one actor, never the two actors that two `SignIn` refusals would
/// need). The only legal final state: the target of the refused request is
/// the one active admin, still signed in; every other legajo is inactive
/// and none of their sessions works.
async fn assert_cycle(
    pool: &sqlx::PgPool,
    app: &axum::Router,
    org: Uuid,
    admins: &[Admin],
    answers: &[(usize, usize, Outcome)],
    label: &str,
) {
    let mut targets: Vec<usize> = answers.iter().map(|a| a.1).collect();
    targets.sort_unstable();
    assert_eq!(
        targets,
        (0..admins.len()).collect::<Vec<_>>(),
        "{label}: a cycle"
    );
    let refused: Vec<_> = answers.iter().filter(|a| a.2 != Outcome::Done).collect();
    assert_eq!(
        refused.len(),
        1,
        "{label}: exactly one refused: {answers:?}"
    );
    let survivor = refused[0].1;
    for (i, adm) in admins.iter().enumerate() {
        let status: String = sqlx::query_scalar("SELECT status FROM employees WHERE id=$1")
            .bind(adm.legajo)
            .fetch_one(pool)
            .await
            .unwrap();
        let sessions = sess(pool, &adm.email).await;
        let cu =
            body_text(form_post(app.clone(), CurrentUser::PATH, "", Some(&adm.tok)).await).await;
        if i == survivor {
            // The refused request changed nothing: its target is active and
            // still signed in.
            assert_eq!(status, "active", "{label}: {i} {answers:?}");
            assert_eq!(sessions, 1, "{label}: {i}");
            assert_ne!(cu, "null", "{label}: {i}");
        } else {
            // Each success deactivated its target and its sessions.
            assert_eq!(status, "inactive", "{label}: {i} {answers:?}");
            assert_eq!(sessions, 0, "{label}: {i}");
            assert_eq!(cu, "null", "{label}: {i}");
        }
    }
    assert_eq!(admins_able(pool, org).await, 1, "{label}");
}

/// Admins deactivating each other at once: two of them crosswise, and
/// three in a cycle. Whatever order the requests are authenticated and take
/// the lock in, the company keeps exactly one admin ([`assert_cycle`]).
#[sqlx::test(migrations = "./migrations")]
async fn t6p_item6_race(pool: sqlx::PgPool) {
    let app = test_router(pool.clone());
    for (n, rounds) in [(2, 15), (3, 10)] {
        for round in 0..rounds {
            let tag = format!("{n}-{round}");
            let org = seed_org(&pool, &format!("t6-r{tag}")).await;
            let admins = seed_admins(&pool, &app, org, &tag, n).await;
            let hs: Vec<_> = (0..n)
                .map(|i| {
                    let (app, tok, id) = (
                        app.clone(),
                        admins[i].tok.clone(),
                        admins[(i + 1) % n].legajo,
                    );
                    tokio::spawn(
                        async move { about(app, DeactivateEmployee::PATH, id, &tok).await },
                    )
                })
                .collect();
            let mut answers = Vec::new();
            for (i, h) in hs.into_iter().enumerate() {
                answers.push((i, (i + 1) % n, outcome(&h.await.unwrap())));
            }
            let label = format!("{n} admins, round {round}");
            assert_cycle(&pool, &app, org, &admins, &answers, &label).await;
        }
    }
}

/// The orders a race may or may not hit, built one step at a time so each
/// outcome has its own exact check.
#[sqlx::test(migrations = "./migrations")]
async fn t6p_item6_cycle_orders(pool: sqlx::PgPool) {
    let app = test_router(pool.clone());
    for n in [2, 3] {
        // Every request authenticated before any deactivation commits: the
        // last one to take the lock is refused as the last admin.
        let tag = format!("{n}-auth");
        let org = seed_org(&pool, &format!("t6-o{tag}")).await;
        let admins = seed_admins(&pool, &app, org, &tag, n).await;
        let mut actors = Vec::new();
        for adm in &admins {
            let actor = crate::auth::ssr::session_user_by_token(&pool, &adm.tok)
                .await
                .unwrap();
            actors.push(actor.expect("authenticated"));
        }
        let today = crate::leaves::clock::today(&pool, org).await.unwrap();
        let mut answers = Vec::new();
        for (i, actor) in actors.iter().enumerate() {
            let t = (i + 1) % n;
            let o = match crate::employees::ssr::deactivate(&pool, actor, admins[t].legajo, today)
                .await
            {
                Ok(0) => Outcome::Done,
                Err(e) if e.to_string().contains(LAST) => Outcome::Last,
                other => panic!("{tag}: {other:?}"),
            };
            answers.push((i, t, o));
        }
        let mut expected = vec![Outcome::Done; n - 1];
        expected.push(Outcome::Last);
        assert_eq!(
            answers.iter().map(|a| a.2).collect::<Vec<_>>(),
            expected,
            "{tag}"
        );
        assert_cycle(&pool, &app, org, &admins, &answers, &tag).await;

        // One request after another: the second actor is authenticated only
        // after the first request deactivated its legajo, so it is signed
        // out; the third one (with 3 admins) still goes through.
        let tag = format!("{n}-late");
        let org = seed_org(&pool, &format!("t6-o{tag}")).await;
        let admins = seed_admins(&pool, &app, org, &tag, n).await;
        let mut answers = Vec::new();
        for i in 0..n {
            let t = (i + 1) % n;
            let r = about(
                app.clone(),
                DeactivateEmployee::PATH,
                admins[t].legajo,
                &admins[i].tok,
            )
            .await;
            answers.push((i, t, outcome(&r)));
        }
        let expected = [Outcome::Done, Outcome::SignIn, Outcome::Done];
        assert_eq!(
            answers.iter().map(|a| a.2).collect::<Vec<_>>(),
            expected[..n],
            "{tag}"
        );
        assert_cycle(&pool, &app, org, &admins, &answers, &tag).await;
    }
}

// ---- item 8: no way around the session check ----

#[sqlx::test(migrations = "./migrations")]
async fn t6p_item8_bypasses(pool: sqlx::PgPool) {
    let l = linked(&pool, DEMO_ORG_ID, "jefa@nexo.test", "admin", "active").await;
    seed_user(&pool, "rrhh@nexo.test", "admin").await;
    let app = test_router(pool.clone());
    let tok = login(app.clone(), "jefa@nexo.test").await;
    sqlx::query("UPDATE employees SET status='inactive' WHERE id=$1")
        .bind(l)
        .execute(&pool)
        .await
        .unwrap();

    // The health check answers with and without a stale cookie.
    let get = |cookie: Option<String>| {
        let app = app.clone();
        async move {
            let mut b = Request::builder().method("GET").uri("/healthz");
            if let Some(c) = cookie {
                b = b.header(COOKIE, format!("nexo_session={c}"));
            }
            let r = app.oneshot(b.body(Body::empty()).unwrap()).await.unwrap();
            (r.status().as_u16(), body_text(r).await)
        }
    };
    assert_eq!(get(None).await, (200, "ok".to_string()));
    assert_eq!(get(Some(tok.clone())).await, (200, "ok".to_string()));

    // The admin page and its server fn see a signed-out session.
    let (st, loc, _) = page_get(app.clone(), "/admin", Some(&tok)).await;
    assert_eq!((st, loc.as_deref()), (StatusCode::FOUND, Some("/acceso")));
    let check =
        body_text(form_post(app.clone(), CheckAdminAccess::PATH, "", Some(&tok)).await).await;
    assert_eq!(check, "\"SignedOut\"");

    // An admin write through the browser's form path writes nothing.
    let n_before: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM employees")
        .fetch_one(&pool)
        .await
        .unwrap();
    let req = Request::builder()
        .method("POST")
        .uri(SaveEmployee::PATH)
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(axum::http::header::ACCEPT, "text/html")
        .header(axum::http::header::REFERER, "/admin/legajos")
        .header(COOKIE, format!("nexo_session={tok}"))
        .body(Body::from(save_employee_body(
            "",
            "nuevo@nexo.test",
            "Cargo",
        )))
        .unwrap();
    let r = app.clone().oneshot(req).await.unwrap();
    assert_eq!(r.status(), StatusCode::FOUND);
    assert_eq!(
        r.headers().get(LOCATION).and_then(|v| v.to_str().ok()),
        Some("/admin/legajos")
    );
    let n_after: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM employees")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(n_after, n_before, "no row added");

    // Deactivating another legajo with the stale cookie is refused.
    let other = linked(&pool, DEMO_ORG_ID, "otro@nexo.test", "employee", "active").await;
    let (st, body) = about(app.clone(), DeactivateEmployee::PATH, other, &tok).await;
    assert_eq!(st, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(short(&body), "SIGNIN", "{body}");
    let status: String = sqlx::query_scalar("SELECT status FROM employees WHERE id=$1")
        .bind(other)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(status, "active");

    // Signing out with the stale cookie only clears the cookie.
    let r = form_post(app.clone(), Logout::PATH, "", Some(&tok)).await;
    assert_eq!(r.status(), StatusCode::OK);
    let cleared = set_cookie(&r).expect("the cookie is cleared");
    assert!(cleared.contains("Max-Age=0"), "{cleared}");
}
