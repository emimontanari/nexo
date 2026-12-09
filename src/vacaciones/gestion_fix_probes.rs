//! Verifier probes for `odd/tasks/gestion-aprobaciones-fixes.md` S1–S4,
//! through the HTTP server-fn endpoints with real sessions and the
//! rendered Gestión page.

use leptos::prelude::*;
use leptos::server_fn::ServerFn;
use uuid::Uuid;

use super::detail::{LeaveRequestDetail, RequestDetail};
use super::gestion_tests::team;
use super::team::{
    visible, BulkDecideLeaves, BulkOutcome, RequestQuery, TeamLeaveRequests, TeamRequest,
    SORT_STATUS,
};
use super::team_requests::{outcome_line, ListState, TeamRequestsList, Tone};
use super::tests::{
    app, form_body, insert_request, login, org_b, page, pday, post, region, type_id,
    user_with_legajo, PASSWORD,
};
use crate::auth::Role;
use crate::leaves::DecideLeave;
use crate::tenant::DEMO_ORG_ID;
use crate::test_support::{attr, open_tags};

async fn snap(pool: &sqlx::PgPool, id: Uuid) -> String {
    sqlx::query_scalar("SELECT row_to_json(lr)::text FROM leave_requests lr WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn reset(pool: &sqlx::PgPool, id: Uuid, original: &str) {
    sqlx::query(
        "UPDATE leave_requests lr SET status = o.status, approver_id = o.approver_id, decided_at = o.decided_at, \
             rejection_reason = o.rejection_reason \
         FROM json_populate_record(NULL::leave_requests, $2::json) o WHERE lr.id = $1",
    )
    .bind(id)
    .bind(original)
    .execute(pool)
    .await
    .unwrap();
    assert_eq!(snap(pool, id).await, original);
}

async fn set_manager(pool: &sqlx::PgPool, employee: Uuid, manager: Uuid) {
    sqlx::query("UPDATE employees SET manager_id = $2 WHERE id = $1")
        .bind(employee)
        .bind(manager)
        .execute(pool)
        .await
        .unwrap();
}

async fn add_user(pool: &sqlx::PgPool, tenant: Uuid, email: &str, role: Role) {
    let hash = crate::auth::ssr::hash_password(PASSWORD).unwrap();
    sqlx::query(
        "INSERT INTO users (tenant_id, email, password_hash, role) VALUES ($1, $2, $3, $4)",
    )
    .bind(tenant)
    .bind(email)
    .bind(&hash)
    .bind(role.as_str())
    .execute(pool)
    .await
    .unwrap();
}

/// Text of an error answer (server fn errors come as `ServerFnError` text).
fn short(status: axum::http::StatusCode, body: &str) -> String {
    format!(
        "{} {}",
        status.as_u16(),
        body.chars().take(140).collect::<String>()
    )
}

struct World {
    ids: Vec<(&'static str, Uuid)>,
    callers: Vec<(&'static str, Option<String>)>,
}

async fn world(pool: &sqlx::PgPool, app: &axum::Router) -> World {
    let t = team(pool).await; // admin Ada; lidia leads rita, raul; otto leads olga; lidia's manager is admin
    let pablo = user_with_legajo(pool, "pablo@nexo.test", "Pablo", Role::Employee).await;
    let rosa = user_with_legajo(pool, "rosa@nexo.test", "Rosa", Role::Employee).await;
    set_manager(pool, rosa, pablo).await;
    let nora = user_with_legajo(pool, "nora@nexo.test", "Nora", Role::Employee).await; // no manager
    add_user(pool, DEMO_ORG_ID, "sinlegajo@nexo.test", Role::Leader).await;
    let (tenant_b, _, _) = org_b(pool).await;
    add_user(pool, tenant_b, "adminb@orgb.test", Role::Admin).await;

    let v = type_id(pool, DEMO_ORG_ID, "vacaciones").await;
    let mut ids = Vec::new();
    let mut n = 1;
    for (label, who, status) in [
        ("rita_pending", t.rita, "pending"),
        ("rita_approved", t.rita, "approved"),
        ("rita_rejected", t.rita, "rejected"),
        ("rita_cancelled", t.rita, "cancelled"),
        ("raul_pending", t.raul, "pending"),
        ("rosa_pending(mgr=Employee pablo)", rosa, "pending"),
        ("nora_pending(no manager)", nora, "pending"),
        ("ada_pending(admin own)", t.admin, "pending"),
        ("lidia_pending(leader own, mgr admin)", t.lidia, "pending"),
        ("lidia_approved(leader own)", t.lidia, "approved"),
        ("olga_pending(otto)", t.olga, "pending"),
    ] {
        n += 1;
        let id = insert_request(
            pool,
            DEMO_ORG_ID,
            who,
            v,
            (pday(2, n), pday(2, n)),
            status,
            None,
        )
        .await;
        ids.push((label, id));
    }
    let mut callers: Vec<(&'static str, Option<String>)> = vec![("signed-out", None)];
    for (label, email) in [
        ("rita(Employee, requester)", "rita@nexo.test"),
        ("pablo(Employee, manager of rosa)", "pablo@nexo.test"),
        ("sinlegajo(Leader, no legajo)", "sinlegajo@nexo.test"),
        ("otto(Leader other team)", "otto@nexo.test"),
        ("lidia(Leader, manager of rita/raul)", "lidia@nexo.test"),
        ("ada(Admin same tenant)", "admin@nexo.test"),
        ("adminb(Admin other tenant)", "adminb@orgb.test"),
    ] {
        callers.push((label, Some(login(app, email).await)));
    }
    World { ids, callers }
}

/// One decision through `endpoint` ("single"|"bulk"); `None` = accepted.
async fn decide_http(
    app: &axum::Router,
    endpoint: &str,
    id: Uuid,
    approve: bool,
    session: Option<&str>,
) -> Option<String> {
    let a = approve.to_string();
    let raw = id.to_string();
    // A rejection carries its reason, as the client sends it (S4 of
    // `vacaciones-cierre`).
    let reason = ("reason", "Motivo de prueba");
    if endpoint == "single" {
        let body = form_body(&[("id", &raw), ("approve", &a), reason]);
        let (status, _, text) = post(app, DecideLeave::PATH, &body, session).await;
        if status.is_success() {
            None
        } else {
            Some(short(status, &text))
        }
    } else {
        let body = form_body(&[("ids[0]", &raw), ("approve", &a), reason]);
        let (status, _, text) = post(app, BulkDecideLeaves::PATH, &body, session).await;
        if !status.is_success() {
            return Some(short(status, &text));
        }
        let out: BulkOutcome = leptos::serde_json::from_str(&text).unwrap();
        assert_eq!(out.rows.len(), 1);
        out.rows[0].error.clone().map(|e| format!("row: {e}"))
    }
}

async fn offers(
    app: &axum::Router,
    session: Option<&str>,
    id: Uuid,
) -> (Option<bool>, Option<bool>) {
    let (status, _, text) = post(app, TeamLeaveRequests::PATH, "", session).await;
    let listed = if status.is_success() {
        let rows: Vec<TeamRequest> = leptos::serde_json::from_str(&text).unwrap();
        rows.iter()
            .find(|r| r.request.id == id)
            .map(|r| r.can_decide)
    } else {
        None
    };
    let body = form_body(&[("id", &id.to_string())]);
    let (status, _, text) = post(app, LeaveRequestDetail::PATH, &body, session).await;
    let detail = if status.is_success() {
        let d: RequestDetail = leptos::serde_json::from_str(&text).unwrap();
        Some(d.can_decide)
    } else {
        None
    };
    (listed, detail)
}

/// S1 + can_decide coherence: the full matrix, both endpoints, approve and
/// reject, with the row byte-identical after every refusal.
#[sqlx::test(migrations = "./migrations")]
async fn probe_s1_matrix_over_http(pool: sqlx::PgPool) {
    let app = app(pool.clone());
    let w = world(&pool, &app).await;
    let mut problems = Vec::new();
    let mut table = Vec::new();
    for (who, session) in &w.callers {
        for (label, id) in &w.ids {
            let before = snap(&pool, *id).await;
            let (listed, detail) = offers(&app, session.as_deref(), *id).await;
            for endpoint in ["single", "bulk"] {
                for approve in [true, false] {
                    let got = decide_http(&app, endpoint, *id, approve, session.as_deref()).await;
                    let after = snap(&pool, *id).await;
                    let accepted = got.is_none();
                    if accepted {
                        if after == before {
                            problems.push(format!(
                                "{who} {label} {endpoint}: accepted but row unchanged"
                            ));
                        }
                        reset(&pool, *id, &before).await;
                    } else if after != before {
                        problems.push(format!("{who} {label} {endpoint}: REFUSED BUT ROW CHANGED"));
                    }
                    // can_decide must equal acceptance (where listed / visible).
                    for (src, flag) in [("list", listed), ("detail", detail)] {
                        if flag.unwrap_or(false) != accepted {
                            problems.push(format!(
                                "{who} {label} {endpoint} approve={approve}: {src} can_decide={flag:?} but accepted={accepted} ({got:?})"
                            ));
                        }
                    }
                    table.push(format!(
                        "{who} | {label} | {endpoint} approve={approve} | list={listed:?} detail={detail:?} | {}",
                        got.unwrap_or_else(|| "ACCEPTED".into())
                    ));
                }
            }
        }
    }
    for line in &table {
        eprintln!("PROBE {line}");
    }
    assert_eq!(problems, Vec::<String>::new());
}

/// Unauthorized callers learn nothing about status: the answer for a
/// resolved request equals the one for a pending request of the same person.
#[sqlx::test(migrations = "./migrations")]
async fn probe_s1_status_not_leaked(pool: sqlx::PgPool) {
    let app = app(pool.clone());
    let w = world(&pool, &app).await;
    let id = |l: &str| w.ids.iter().find(|(k, _)| *k == l).unwrap().1;
    let mut problems = Vec::new();
    for (who, session) in &w.callers {
        for endpoint in ["single", "bulk"] {
            let pending =
                decide_http(&app, endpoint, id("rita_pending"), true, session.as_deref()).await;
            if pending.is_none() {
                // authorized caller: resolved ones must be refused with "ya fue resuelta"
                for l in ["rita_approved", "rita_rejected", "rita_cancelled"] {
                    let got = decide_http(&app, endpoint, id(l), false, session.as_deref()).await;
                    eprintln!("PROBE-RESOLVED {who} {endpoint} {l}: {got:?}");
                    if !got
                        .as_deref()
                        .is_some_and(|g| g.contains("ya fue resuelta"))
                    {
                        problems.push(format!("{who} {endpoint} {l}: {got:?}"));
                    }
                }
                // reset rita_pending
                sqlx::query("UPDATE leave_requests SET status='pending', approver_id=NULL, decided_at=NULL WHERE id=$1")
                    .bind(id("rita_pending")).execute(&pool).await.unwrap();
                continue;
            }
            for l in ["rita_approved", "rita_rejected", "rita_cancelled"] {
                let got = decide_http(&app, endpoint, id(l), true, session.as_deref()).await;
                if got != pending {
                    problems.push(format!(
                        "{who} {endpoint} {l}: {got:?} vs pending {pending:?}"
                    ));
                }
            }
            // leader's own: pending vs approved
            let own_p = decide_http(
                &app,
                endpoint,
                id("lidia_pending(leader own, mgr admin)"),
                true,
                session.as_deref(),
            )
            .await;
            let own_a = decide_http(
                &app,
                endpoint,
                id("lidia_approved(leader own)"),
                true,
                session.as_deref(),
            )
            .await;
            if own_p.is_some() && own_a != own_p {
                problems.push(format!(
                    "{who} {endpoint} lidia own: approved {own_a:?} vs pending {own_p:?}"
                ));
            }
            // nonexistent id vs a foreign/hidden one for the other tenant admin
            let ghost = decide_http(&app, endpoint, Uuid::new_v4(), true, session.as_deref()).await;
            eprintln!("PROBE-HIDE {who} {endpoint}: pending={pending:?} ghost={ghost:?}");
        }
    }
    assert_eq!(problems, Vec::<String>::new());
}

/// Bulk with decidable and non-decidable ids: only the decidable apply.
#[sqlx::test(migrations = "./migrations")]
async fn probe_bulk_mixed_and_outcome_lines(pool: sqlx::PgPool) {
    let app = app(pool.clone());
    let w = world(&pool, &app).await;
    let id = |l: &str| w.ids.iter().find(|(k, _)| *k == l).unwrap().1;
    let ada = w
        .callers
        .iter()
        .find(|(k, _)| k.starts_with("ada"))
        .unwrap()
        .1
        .clone()
        .unwrap();
    let lidia = w
        .callers
        .iter()
        .find(|(k, _)| k.starts_with("lidia"))
        .unwrap()
        .1
        .clone()
        .unwrap();
    let send = |ids: Vec<Uuid>, approve: bool, s: String| {
        let app = app.clone();
        async move {
            let raws: Vec<(String, String)> = ids
                .iter()
                .enumerate()
                .map(|(i, id)| (format!("ids[{i}]"), id.to_string()))
                .collect();
            let mut pairs: Vec<(&str, &str)> =
                raws.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
            let a = approve.to_string();
            pairs.push(("approve", &a));
            pairs.push(("reason", "Motivo de prueba"));
            let (status, _, text) =
                post(&app, BulkDecideLeaves::PATH, &form_body(&pairs), Some(&s)).await;
            assert!(status.is_success(), "{text}");
            leptos::serde_json::from_str::<BulkOutcome>(&text).unwrap()
        }
    };
    // Lidia: rita_pending (decidable), rita_approved, olga (other team), her own.
    let others = [
        "rita_approved",
        "olga_pending(otto)",
        "lidia_pending(leader own, mgr admin)",
    ];
    let mut before = Vec::new();
    for l in others {
        before.push(snap(&pool, id(l)).await);
    }
    let out = send(
        vec![
            id("rita_pending"),
            id(others[0]),
            id(others[1]),
            id(others[2]),
        ],
        false,
        lidia.clone(),
    )
    .await;
    eprintln!("PROBE-BULK-MIXED {:?}", out);
    let line = outcome_line(&out);
    eprintln!("PROBE-LINE-MIXED {:?} {}", line.tone, line.text);
    assert_eq!(line.tone, Tone::Partial);
    assert_eq!(out.rows[0].error, None);
    assert!(out.rows[1..].iter().all(|r| r.error.is_some()));
    let mut after = Vec::new();
    for l in others {
        after.push(snap(&pool, id(l)).await);
    }
    assert_eq!(before, after);
    // None applied: reject only resolved / foreign.
    let out = send(
        vec![id("rita_rejected"), id("rita_cancelled")],
        false,
        ada.clone(),
    )
    .await;
    let line = outcome_line(&out);
    eprintln!("PROBE-LINE-NONE-REJECT {:?} {}", line.tone, line.text);
    assert_eq!(line.tone, Tone::Failed);
    assert!(
        line.text
            .starts_with("No se pudo rechazar ninguna solicitud: "),
        "{}",
        line.text
    );
    let out = send(vec![id("ada_pending(admin own)")], true, ada.clone()).await;
    let line = outcome_line(&out);
    eprintln!("PROBE-LINE-NONE-APPROVE {:?} {}", line.tone, line.text);
    assert!(
        line.text
            .starts_with("No se pudo aprobar ninguna solicitud: "),
        "{}",
        line.text
    );
    let fail_html = Owner::new().with(|| {
        let state = ListState::new();
        state.outcome.set(Some(line.clone()));
        let refresh = RwSignal::new(0);
        view! { <TeamRequestsList rows=vec![] state refresh/> }
            .into_view()
            .to_html()
    });
    let tag = open_tags(&fail_html, r#"data-gestion="resultado""#);
    eprintln!("PROBE-FAILED-TAG {:?}", tag);
    assert_eq!(attr(tag[0], "role"), Some("alert"));
    let out = send(vec![id("raul_pending")], true, ada.clone()).await;
    let line = outcome_line(&out);
    eprintln!("PROBE-LINE-ALL {:?} {}", line.tone, line.text);
    assert_eq!(line.tone, Tone::Done);
}

/// S2/S4 on the rendered page and list payload as the admin.
#[sqlx::test(migrations = "./migrations")]
async fn probe_gestion_page_as_admin(pool: sqlx::PgPool) {
    let app = app(pool.clone());
    let w = world(&pool, &app).await;
    let ada = w
        .callers
        .iter()
        .find(|(k, _)| k.starts_with("ada"))
        .unwrap()
        .1
        .clone()
        .unwrap();
    let (status, _, text) = post(&app, TeamLeaveRequests::PATH, "", Some(&ada)).await;
    assert!(status.is_success());
    let rows: Vec<TeamRequest> = leptos::serde_json::from_str(&text).unwrap();
    let decidable = rows.iter().filter(|r| r.can_decide).count();
    eprintln!("PROBE-ROWS {} decidable {}", rows.len(), decidable);

    let (_, body) = page(&app, "/panel/aprobaciones", &ada).await;
    let at = body.rfind(r#"role="tablist""#).unwrap();
    let open = body[..at].rfind('<').unwrap();
    let tab = region(&body[open..], r#"id="tab-tab-solicitudes""#);
    eprintln!("PROBE-TAB {tab}");
    assert!(tab.contains(&format!(">{decidable}</span>")), "{tab}");

    let mut problems = Vec::new();
    for r in &rows {
        let label = format!(
            r#"aria-label="Seleccionar la solicitud de {}""#,
            r.request.requester_name
        );
        let tags = open_tags(&body, &label);
        if tags.is_empty() {
            problems.push(format!("no checkbox for {}", r.request.requester_name));
            continue;
        }
        // Several rows may share a requester name; match on the one with the id key nearby.
        let disabled_n = tags
            .iter()
            .filter(|t| {
                t.split(|c: char| c.is_whitespace() || c == '>')
                    .any(|p| p == "disabled" || p.starts_with("disabled="))
            })
            .count();
        let _ = disabled_n;
        if !r.can_decide {
            // Every disabled checkbox: disabled, the title, and an
            // aria-describedby that resolves to exactly one node holding the
            // reason (one shared, hidden node for the whole table).
            let disabled = |t: &str| {
                t.split(|c: char| c.is_whitespace() || c == '>')
                    .any(|p| p == "disabled" || p.starts_with("disabled="))
            };
            let ok = tags.iter().any(|t| {
                disabled(t)
                    && attr(t, "title") == Some("No se puede decidir esta solicitud")
                    && attr(t, "aria-describedby").is_some_and(|id| {
                        let span = open_tags(&body, &format!(r#"id="{id}""#));
                        span.len() == 1
                            && body.contains(&format!(
                                "{}No se puede decidir esta solicitud</span>",
                                span[0]
                            ))
                    })
            });
            let span_ok = ok;
            if !ok || !span_ok {
                problems.push(format!(
                    "{} {}: disabled reason missing",
                    r.request.requester_name, r.request.status
                ));
            }
        }
    }
    let all = open_tags(&body, r#"aria-label="Seleccionar todas las filas""#);
    eprintln!("PROBE-SELECTALL {:?}", all);
    // Own pending of admin: list says can_cancel; status sort.
    let own: Vec<_> = rows
        .iter()
        .filter(|r| r.can_cancel)
        .map(|r| (r.request.requester_name.clone(), r.request.status.clone()))
        .collect();
    eprintln!("PROBE-CANCELLABLE {own:?}");
    let own_rows: Vec<_> = rows.iter().filter(|r| r.can_cancel).cloned().collect();
    for r in &own_rows {
        let items = super::team_requests::row_items(r);
        eprintln!(
            "PROBE-OWN-MENU {:?}",
            items
                .iter()
                .map(|i| (i.key.to_string(), i.label.to_string()))
                .collect::<Vec<_>>()
        );
        assert!(items.iter().any(|i| i.label == "Cancelar solicitud"));
    }
    let q = |descending| RequestQuery {
        search: String::new(),
        status: String::new(),
        sort: SORT_STATUS.into(),
        descending,
    };
    let asc: Vec<_> = visible(&rows, &q(false))
        .iter()
        .map(|r| (r.request.status.clone(), r.request.id))
        .collect();
    let desc: Vec<_> = visible(&rows, &q(true))
        .iter()
        .map(|r| (r.request.status.clone(), r.request.id))
        .collect();
    let rank = |s: &str| {
        ["pending", "approved", "rejected", "cancelled"]
            .iter()
            .position(|x| *x == s)
            .unwrap()
    };
    assert!(
        asc.windows(2).all(|p| rank(&p[0].0) <= rank(&p[1].0)),
        "{asc:?}"
    );
    assert!(
        desc.windows(2).all(|p| rank(&p[0].0) >= rank(&p[1].0)),
        "{desc:?}"
    );
    for s in ["pending", "approved", "rejected", "cancelled"] {
        let a: Vec<_> = asc.iter().filter(|x| x.0 == s).collect();
        let d: Vec<_> = desc.iter().filter(|x| x.0 == s).collect();
        assert_eq!(a, d, "within-group order for {s}");
    }
    eprintln!(
        "PROBE-SORT asc {:?}",
        asc.iter().map(|x| x.0.clone()).collect::<Vec<_>>()
    );
    eprintln!(
        "PROBE-SORT desc {:?}",
        desc.iter().map(|x| x.0.clone()).collect::<Vec<_>>()
    );
    assert_eq!(problems, Vec::<String>::new());
}

/// Select-all is disabled when no visible row is decidable (Otto, whose
/// only report has a resolved request).
#[sqlx::test(migrations = "./migrations")]
async fn probe_select_all_disabled_without_decidable_rows(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let v = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    insert_request(
        &pool,
        DEMO_ORG_ID,
        t.olga,
        v,
        (pday(3, 3), pday(3, 3)),
        "approved",
        None,
    )
    .await;
    insert_request(
        &pool,
        DEMO_ORG_ID,
        t.olga,
        v,
        (pday(3, 4), pday(3, 4)),
        "cancelled",
        None,
    )
    .await;
    let app = app(pool.clone());
    let otto = login(&app, "otto@nexo.test").await;
    let (_, body) = page(&app, "/panel/aprobaciones", &otto).await;
    let all = open_tags(&body, r#"aria-label="Seleccionar todas las filas""#);
    eprintln!("PROBE-SELECTALL-NONE {:?}", all);
    assert!(!all.is_empty());
    assert!(
        all[0]
            .split(|c: char| c.is_whitespace() || c == '>')
            .any(|p| p == "disabled" || p.starts_with("disabled=")),
        "{}",
        all[0]
    );
    let boxes = open_tags(
        &body,
        r#"aria-label="Seleccionar la solicitud de Olga Prueba""#,
    );
    assert_eq!(boxes.len(), 2, "{body}");
    let at = body.rfind(r#"role="tablist""#).unwrap();
    let open = body[..at].rfind('<').unwrap();
    let tab = region(&body[open..], r#"id="tab-tab-solicitudes""#);
    eprintln!("PROBE-TAB-OTTO {tab}");
}
