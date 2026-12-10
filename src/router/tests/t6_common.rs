//! T6 verifier probes (S11 of `odd/tasks/vacaciones-cierre.md`) that also
//! hold before the change: the role and legajo matrix of who signs in and
//! what they reach, and the login limiter's sequence of failures and
//! successes. The probes of the new behaviour are in [`super::t6_only`].

use super::*;

pub(super) async fn seed_legajo(
    pool: &sqlx::PgPool,
    tenant: Uuid,
    email: &str,
    status: &str,
) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO employees (tenant_id, first_name, last_name, email, position, hire_date, status) \
         VALUES ($1, 'Vera', 'Probe', $2, 'Cargo', '2024-01-02', $3) RETURNING id",
    )
    .bind(tenant)
    .bind(email)
    .bind(status)
    .fetch_one(pool)
    .await
    .unwrap()
}

pub(super) async fn link(pool: &sqlx::PgPool, email: &str, legajo: Uuid) {
    sqlx::query("UPDATE users SET employee_id = $1 WHERE email = $2")
        .bind(legajo)
        .bind(email)
        .execute(pool)
        .await
        .unwrap();
}

pub(super) async fn user_id(pool: &sqlx::PgPool, email: &str) -> Uuid {
    sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(email)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Logs in; returns (status, token if a cookie with a value was set, body).
pub(super) async fn try_login(
    app: axum::Router,
    email: &str,
    pw: &str,
) -> (StatusCode, Option<String>, String) {
    let response = login_attempt(app, email, pw).await;
    let status = response.status();
    let token = set_cookie(&response).and_then(|c| {
        c.strip_prefix("nexo_session=")
            .map(|v| v.split(';').next().unwrap_or_default().to_string())
            .filter(|v| !v.is_empty())
    });
    (status, token, body_text(response).await)
}

/// Who signs in and what they reach, by role and by legajo: the tenant's
/// own (active or not), another company's, or none at all. S11 only takes
/// the tenant's own inactive legajo away; a legajo of another company
/// neither links the account nor takes anything.
#[sqlx::test(migrations = "./migrations")]
async fn t6p_parity_roles(pool: sqlx::PgPool) {
    let org_b = seed_org(&pool, "t6-otra").await;
    // (email, role, legajo: None, or whether it is the tenant's own and its
    // status, admin: whether the account is an admin of its own company)
    type Case = (
        &'static str,
        &'static str,
        Option<(bool, &'static str)>,
        bool,
    );
    let cases: &[Case] = &[
        ("admin-sin@nexo.test", "admin", None, true),
        ("admin-con@nexo.test", "admin", Some((true, "active")), true),
        ("lider@nexo.test", "leader", Some((true, "active")), false),
        ("colab@nexo.test", "employee", Some((true, "active")), false),
        ("sinleg@nexo.test", "employee", None, false),
        (
            "cruz-act@nexo.test",
            "employee",
            Some((false, "active")),
            false,
        ),
        (
            "cruz-inact@nexo.test",
            "employee",
            Some((false, "inactive")),
            false,
        ),
        (
            "cruz-inact-admin@nexo.test",
            "admin",
            Some((false, "inactive")),
            true,
        ),
    ];
    // The legajo the session must carry: only the tenant's own one.
    let mut own_legajo: Vec<(&str, Option<Uuid>)> = Vec::new();
    for (email, role, legajo, _) in cases {
        seed_user_in(&pool, DEMO_ORG_ID, email, role).await;
        let mut shown = None;
        if let Some((own, status)) = legajo {
            let tenant = if *own { DEMO_ORG_ID } else { org_b };
            let id = seed_legajo(&pool, tenant, email, status).await;
            link(&pool, email, id).await;
            if *own {
                shown = Some(id);
            }
        }
        own_legajo.push((email, shown));
    }
    let app = test_router(pool.clone());
    for (email, _, _, admin) in cases {
        // S11: everybody signs in; the legajo's state is not a login rule
        // here (the own tenant's inactive one is, and no case has one).
        let (status, token, body) = try_login(app.clone(), email, PASSWORD).await;
        let token = token.unwrap_or_else(|| panic!("{email}: no session cookie"));
        assert_eq!(status, StatusCode::OK, "{email}: {body}");
        let current =
            body_text(form_post(app.clone(), CurrentUser::PATH, "", Some(&token)).await).await;
        assert_ne!(current, "null", "{email}: {current}");
        // The session carries the tenant's own legajo, and only that one.
        let expected = own_legajo
            .iter()
            .find(|(who, _)| who == email)
            .and_then(|(_, id)| *id);
        match expected {
            Some(id) => assert!(current.contains(&id.to_string()), "{email}: {current}"),
            None => assert!(
                current.contains("\"employee_id\":null"),
                "{email}: {current}"
            ),
        }

        // The panel renders for every signed-in account.
        let (panel, location, html) = page_get(app.clone(), "/panel", Some(&token)).await;
        assert_eq!((panel, location), (StatusCode::OK, None), "{email}");
        assert!(html.contains(">Salir<"), "{email}: no shell");

        // The admin console renders for everyone (its server fns decide),
        // and it names the viewer's own legajo -- another company's legajo
        // is not the viewer's here.
        let (console, _, html) = page_get(app.clone(), "/admin", Some(&token)).await;
        assert_eq!(console, StatusCode::OK, "{email}");
        assert_eq!(html.contains("Vera Probe"), expected.is_some(), "{email}");

        // The role guard, and the write it guards.
        let check =
            body_text(form_post(app.clone(), CheckAdminAccess::PATH, "", Some(&token)).await).await;
        assert_eq!(check.contains("\"Admin\""), *admin, "{email}: {check}");
        let save = body_text(
            form_post(
                app.clone(),
                SaveEmployee::PATH,
                &save_employee_body("", &format!("n-{email}"), "Cargo"),
                Some(&token),
            )
            .await,
        )
        .await;
        let saved = if save.contains("No tenés permisos") {
            "denied"
        } else if save.contains("Necesitás") {
            "signin"
        } else {
            "ok"
        };
        assert_eq!(saved, if *admin { "ok" } else { "denied" }, "{email}");
    }
}

/// The limiter's sequence on wrong passwords: the per-email backoff caps at
/// its maximum, a success refunds it, and 20 failures from one address
/// refuse the next right password (429).
#[sqlx::test(migrations = "./migrations")]
async fn t6p_limiter_wrong_password_sequence(pool: sqlx::PgPool) {
    seed_user(&pool, "valida@nexo.test", "employee").await;
    seed_user(&pool, "valida2@nexo.test", "employee").await;
    let limiter = fast_backoff_limiter();
    let app = test_router_with(pool.clone(), limiter.clone());
    let peer = |n: u8| -> SocketAddr { format!("203.0.113.{n}:5000").parse().unwrap() };

    // 7 wrong on one email: every one an ordinary failure, and the delay
    // capped at the limiter's maximum (50 ms doubling to 200 ms).
    let mut statuses = Vec::new();
    for _ in 0..7 {
        let r = login_from(app.clone(), peer(1), "valida@nexo.test", "mala", None).await;
        statuses.push(r.status().as_u16());
    }
    assert_eq!(statuses, [500; 7]);
    assert_eq!(
        limiter.acquire("valida@nexo.test", None).unwrap().delay(),
        Duration::from_millis(200)
    );

    // 3 wrong, then the right password: the success refunds the backoff.
    let mut statuses = Vec::new();
    for _ in 0..3 {
        statuses.push(
            login_from(app.clone(), peer(2), "valida2@nexo.test", "mala", None)
                .await
                .status()
                .as_u16(),
        );
    }
    statuses.push(
        login_from(app.clone(), peer(2), "valida2@nexo.test", PASSWORD, None)
            .await
            .status()
            .as_u16(),
    );
    assert_eq!(statuses, [500, 500, 500, 200]);
    assert_eq!(
        limiter.acquire("valida2@nexo.test", None).unwrap().delay(),
        Duration::ZERO
    );

    // 20 wrong from one address on distinct emails, then the right password
    // of a real account from it: refused.
    for i in 0..20 {
        login_from(
            app.clone(),
            peer(3),
            &format!("nadie{i}@nexo.test"),
            "mala",
            None,
        )
        .await;
    }
    let refused = login_from(app.clone(), peer(3), "valida2@nexo.test", PASSWORD, None).await;
    assert_eq!(refused.status(), StatusCode::TOO_MANY_REQUESTS);

    // 19 wrong, one success, one wrong, then a right password from the same
    // address: the success does not reset the address' window.
    for i in 0..19 {
        login_from(
            app.clone(),
            peer(4),
            &format!("otro{i}@nexo.test"),
            "mala",
            None,
        )
        .await;
    }
    let first = login_from(app.clone(), peer(4), "valida@nexo.test", PASSWORD, None)
        .await
        .status()
        .as_u16();
    let wrong = login_from(app.clone(), peer(4), "zz@nexo.test", "mala", None)
        .await
        .status()
        .as_u16();
    let last = login_from(app.clone(), peer(4), "valida2@nexo.test", PASSWORD, None)
        .await
        .status()
        .as_u16();
    assert_eq!((first, wrong, last), (200, 500, 429));
}
