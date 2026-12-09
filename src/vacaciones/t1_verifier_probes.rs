//! Independent verifier probes for T1 of `odd/tasks/vacaciones-cierre.md`
//! (S1, S2, S3, S6, S10), with seeds of their own: they drive the public
//! surface — HTTP server-fn endpoints with real sessions, the rendered
//! Gestión page — plus the stored rows and migration 0020 the spec is
//! about. Deliberately apart from the module's own tests.

use axum::http::StatusCode;
use chrono::{Datelike, Days, NaiveDate};
use leptos::server_fn::ServerFn;
use uuid::Uuid;

use super::detail::{LeaveRequestDetail, RequestDetail};
use super::gestion_tests::team;
use super::team::{
    BulkDecideLeaves, BulkOutcome, CreateLeaveRequestFor, TeamLeaveRequests, TeamRequest,
    TeamRequestsCsv,
};
use super::tests::{app, form_body, insert_request, login, org_b, page, post, region, type_id};
use crate::leaves::{CreateLeaveRequest, DecideLeave};
use crate::tenant::DEMO_ORG_ID;
use crate::test_support::{attr, open_tags};

const INACTIVE_DECIDE: &str =
    "Esa persona tiene el legajo inactivo: su solicitud ya no se puede resolver.";

fn today() -> NaiveDate {
    crate::leaves::clock_tests::demo_today()
}

fn fday(n: u64) -> NaiveDate {
    today() + Days::new(40 + n)
}

fn dm(day: NaiveDate) -> String {
    format!("{}/{}", day.day(), day.month())
}

fn own_refusal(start: NaiveDate, end: NaiveDate) -> String {
    format!(
        "Ya tenés una solicitud para esos días (del {} al {}).",
        dm(start),
        dm(end)
    )
}

fn their_refusal(start: NaiveDate, end: NaiveDate) -> String {
    format!(
        "Ya tiene una solicitud para esos días (del {} al {}).",
        dm(start),
        dm(end)
    )
}

fn body_for(code: &str, start: NaiveDate, end: NaiveDate, reason: Option<&str>) -> String {
    let (s, e) = (start.to_string(), end.to_string());
    let mut pairs: Vec<(&str, &str)> = vec![
        ("input[leave_type_code]", code),
        ("input[start_date]", s.as_str()),
        ("input[end_date]", e.as_str()),
    ];
    if let Some(text) = reason {
        pairs.push(("input[reason]", text));
    }
    form_body(&pairs)
}

async fn create_own(
    app: &axum::Router,
    session: &str,
    code: &str,
    start: NaiveDate,
    end: NaiveDate,
    reason: Option<&str>,
) -> (StatusCode, String, Option<Uuid>) {
    let body = body_for(code, start, end, reason);
    let (status, _, text) = post(app, CreateLeaveRequest::PATH, &body, Some(session)).await;
    let id = (status == StatusCode::OK)
        .then(|| leptos::serde_json::from_str(&text).ok())
        .flatten();
    (status, text, id)
}

async fn create_for(
    app: &axum::Router,
    session: &str,
    employee: Uuid,
    code: &str,
    start: NaiveDate,
    end: NaiveDate,
) -> (StatusCode, String, Option<Uuid>) {
    let emp = employee.to_string();
    let body = body_for(code, start, end, None);
    let body = format!("employee_id={emp}&{body}");
    let (status, _, text) = post(app, CreateLeaveRequestFor::PATH, &body, Some(session)).await;
    let id = (status == StatusCode::OK)
        .then(|| leptos::serde_json::from_str(&text).ok())
        .flatten();
    (status, text, id)
}

async fn detail_of(app: &axum::Router, session: &str, id: Uuid) -> RequestDetail {
    let id_s = id.to_string();
    let body = form_body(&[("id", id_s.as_str())]);
    let (status, _, text) = post(app, LeaveRequestDetail::PATH, &body, Some(session)).await;
    assert_eq!(status, StatusCode::OK, "detail of {id}: {text}");
    leptos::serde_json::from_str(&text).unwrap()
}

/// `(rows, md5 of the person's rows)`: byte-level "nothing was written".
async fn digest(pool: &sqlx::PgPool, employee: Uuid) -> (i64, String) {
    sqlx::query_as::<sqlx::Postgres, (i64, String)>(
        "SELECT COUNT(*), COALESCE(md5(string_agg(concat_ws('|', id::text, status, \
         COALESCE(reason, ''), COALESCE(created_by::text, ''), start_date::text, \
         end_date::text, COALESCE(exception_reason, '')), ',' ORDER BY id)), 'none') \
         FROM leave_requests WHERE employee_id = $1",
    )
    .bind(employee)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn status_of(pool: &sqlx::PgPool, id: Uuid) -> String {
    sqlx::query_scalar("SELECT status FROM leave_requests WHERE id = $1")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn user_id(pool: &sqlx::PgPool, email: &str) -> Uuid {
    sqlx::query_scalar("SELECT id FROM users WHERE email = $1")
        .bind(email)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn probe_s1_overlap_refusals_over_http(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let vacation = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    let permiso = type_id(&pool, DEMO_ORG_ID, "enfermedad").await;
    let app = app(pool.clone());
    let rita = login(&app, "rita@nexo.test").await;
    let raul = login(&app, "raul@nexo.test").await;
    let lidia = login(&app, "lidia@nexo.test").await;
    let admin = login(&app, "admin@nexo.test").await;

    let pending = (fday(10), fday(14));
    insert_request(
        &pool,
        DEMO_ORG_ID,
        t.rita,
        vacation,
        pending,
        "pending",
        None,
    )
    .await;
    let approved = (fday(30), fday(31));
    insert_request(
        &pool,
        DEMO_ORG_ID,
        t.rita,
        permiso,
        approved,
        "approved",
        None,
    )
    .await;
    insert_request(
        &pool,
        DEMO_ORG_ID,
        t.rita,
        vacation,
        (fday(40), fday(41)),
        "rejected",
        None,
    )
    .await;
    insert_request(
        &pool,
        DEMO_ORG_ID,
        t.rita,
        vacation,
        (fday(50), fday(51)),
        "cancelled",
        None,
    )
    .await;
    // The same legajo in another company: no day of this one is blocked.
    let (b_tenant, b_vacation, _) = org_b(&pool).await;
    insert_request(
        &pool,
        b_tenant,
        t.rita,
        b_vacation,
        (fday(60), fday(61)),
        "approved",
        None,
    )
    .await;
    // A pending range spanning the turn of the year (S10: nothing pinned).
    let year = today().year();
    let new_year = (
        NaiveDate::from_ymd_opt(year, 12, 29).unwrap(),
        NaiveDate::from_ymd_opt(year + 1, 1, 3).unwrap(),
    );
    insert_request(
        &pool,
        DEMO_ORG_ID,
        t.rita,
        vacation,
        new_year,
        "pending",
        None,
    )
    .await;
    let before = digest(&pool, t.rita).await;

    // Refused for oneself: every shape, any type, the exact message.
    for (label, range, existing) in [
        ("touches the start", (fday(6), fday(10)), pending),
        ("touches the end", (fday(14), fday(18)), pending),
        ("contained", (fday(11), fday(12)), pending),
        ("containing", (fday(8), fday(16)), pending),
        ("the same days", pending, pending),
        ("an approved one", (fday(31), fday(33)), approved),
        (
            "spans the year boundary",
            (
                NaiveDate::from_ymd_opt(year, 12, 31).unwrap(),
                NaiveDate::from_ymd_opt(year + 1, 1, 2).unwrap(),
            ),
            new_year,
        ),
    ] {
        for code in ["vacaciones", "enfermedad"] {
            let (status, text, id) = create_own(&app, &rita, code, range.0, range.1, None).await;
            assert_eq!(
                status,
                StatusCode::INTERNAL_SERVER_ERROR,
                "{label} ({code}): {text}"
            );
            assert_eq!(id, None, "{label} ({code}): nothing is written");
            assert!(
                text.contains(&own_refusal(existing.0, existing.1)),
                "{label} ({code}): {text}"
            );
        }
    }
    assert_eq!(digest(&pool, t.rita).await, before, "no refusal wrote");

    // On behalf (leader and admin): the same refusal, about them.
    for session in [&lidia, &admin] {
        let (status, text, id) =
            create_for(&app, session, t.rita, "vacaciones", fday(12), fday(13)).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
        assert_eq!(id, None);
        assert!(
            text.contains(&their_refusal(pending.0, pending.1)),
            "on behalf: {text}"
        );
    }
    assert_eq!(digest(&pool, t.rita).await, before);

    // Free: the adjacent days, over rejected, cancelled and another
    // company's rows; the same days asked by someone else.
    for (label, range) in [
        ("the day before", (fday(9), fday(9))),
        ("the day after", (fday(15), fday(15))),
        ("over a rejected one", (fday(40), fday(41))),
        ("over a cancelled one", (fday(50), fday(51))),
        ("another company's days", (fday(60), fday(61))),
    ] {
        let (status, text, _) = create_own(&app, &rita, "vacaciones", range.0, range.1, None).await;
        assert_eq!(status, StatusCode::OK, "{label}: {text}");
    }
    let (status, text, _) = create_own(&app, &raul, "vacaciones", pending.0, pending.1, None).await;
    assert_eq!(status, StatusCode::OK, "another person: {text}");
    let demo_rows: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM leave_requests WHERE tenant_id = $1 AND employee_id = $2",
    )
    .bind(DEMO_ORG_ID)
    .bind(t.rita)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(demo_rows, 10, "5 seeded + 5 accepted");
}

#[sqlx::test(migrations = "./migrations")]
async fn probe_s1_database_backstop_and_a_race_over_http(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let vacation = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    let app = app(pool.clone());
    let olga = login(&app, "olga@nexo.test").await;

    insert_request(
        &pool,
        DEMO_ORG_ID,
        t.rita,
        vacation,
        (fday(10), fday(14)),
        "approved",
        None,
    )
    .await;
    for (label, start, end) in [
        ("shares a day", fday(14), fday(20)),
        ("fully contains it", fday(1), fday(30)),
    ] {
        let err = sqlx::query(
            "INSERT INTO leave_requests \
                 (tenant_id, employee_id, leave_type_id, start_date, end_date) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(DEMO_ORG_ID)
        .bind(t.rita)
        .bind(vacation)
        .bind(start)
        .bind(end)
        .execute(&pool)
        .await
        .expect_err("the exclusion constraint refuses it");
        let db = err.as_database_error().unwrap();
        assert_eq!(db.code().as_deref(), Some("23P01"), "{label}: {err}");
        assert_eq!(
            db.constraint(),
            Some("leave_requests_no_overlap"),
            "{label}"
        );
        assert!(
            crate::leaves::create::ssr::overlap_violation(&err),
            "{label}: the server converts it, never a raw error"
        );
    }

    // Two overlapping creates at once, over HTTP: exactly one lands and
    // the loser gets the refusal, never a database error.
    let (a, b) = tokio::join!(
        create_own(&app, &olga, "vacaciones", fday(10), fday(12), None),
        create_own(&app, &olga, "enfermedad", fday(11), fday(13), None)
    );
    let landed = usize::from(a.0 == StatusCode::OK) + usize::from(b.0 == StatusCode::OK);
    assert_eq!(landed, 1, "exactly one lands: {a:?} {b:?}");
    let (_, loser_text, _) = if a.0 == StatusCode::OK { b } else { a };
    assert!(
        loser_text.contains("Ya tenés una solicitud para esos días"),
        "{loser_text}"
    );
    assert!(!loser_text.contains("database"), "{loser_text}");
    let rows: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM leave_requests WHERE employee_id = $1")
            .bind(t.olga)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(rows, 1);
}

// --- S1: migration 0020 on a database at 0019 (own seeds) --------------

const ORG_C: &str = "00000000-0000-0000-0000-00000000d100";
const NIA: &str = "00000000-0000-0000-0000-00000000d201";
const OSA: &str = "00000000-0000-0000-0000-00000000d202";
const PIA: &str = "00000000-0000-0000-0000-00000000d203";
const NIA_C: &str = "00000000-0000-0000-0000-00000000d204";
const C1: &str = "00000000-0000-0000-0000-00000000d301";
const C2: &str = "00000000-0000-0000-0000-00000000d302";
const C3: &str = "00000000-0000-0000-0000-00000000d303";
const E1: &str = "00000000-0000-0000-0000-00000000d311";
const E2: &str = "00000000-0000-0000-0000-00000000d312";
const X1: &str = "00000000-0000-0000-0000-00000000d321";
const X2: &str = "00000000-0000-0000-0000-00000000d322";

/// `(status, reason, approver, cancelled_at set, cancelled_by, created_by)`.
async fn state_of(
    pool: &sqlx::PgPool,
    id: &str,
) -> (
    String,
    String,
    Option<Uuid>,
    bool,
    Option<Uuid>,
    Option<Uuid>,
) {
    sqlx::query_as(
        "SELECT status, reason, approver_id, cancelled_at IS NOT NULL, cancelled_by, created_by \
         FROM leave_requests WHERE id = $1",
    )
    .bind(Uuid::parse_str(id).unwrap())
    .fetch_one(pool)
    .await
    .unwrap()
}

/// A request row to seed in the migration probe: which row, its days, its
/// state and what migration 0020 has to keep of it.
struct Seed<'a> {
    id: &'a str,
    employee: &'a str,
    start: &'a str,
    end: &'a str,
    status: &'a str,
    reason: &'a str,
    created: &'a str,
    /// Approved by `PIA`, on `created`.
    approved: bool,
    /// RR.HH.'s exception, by `PIA`, on `created`.
    exception: bool,
}

async fn seed_row(pool: &sqlx::PgPool, tenant: Uuid, seed: Seed<'_>) {
    let Seed {
        id,
        employee,
        start,
        end,
        status,
        reason,
        created,
        approved,
        exception,
    } = seed;
    sqlx::query(
        "INSERT INTO leave_requests \
             (id, tenant_id, employee_id, leave_type_id, start_date, end_date, status, reason, \
              created_at, approver_id, decided_at, exception_reason, exception_by, exception_at) \
         SELECT $1, $2, $3::uuid, id, $4::date, $5::date, $6, $7, $8::timestamptz, \
                CASE WHEN $9 THEN $10::uuid END, CASE WHEN $9 THEN $8::timestamptz END, \
                CASE WHEN $11 THEN 'Excepción' END, CASE WHEN $11 THEN $10::uuid END, \
                CASE WHEN $11 THEN $8::timestamptz END \
         FROM leave_types WHERE tenant_id = $2 AND code = 'vacaciones'",
    )
    .bind(Uuid::parse_str(id).unwrap())
    .bind(tenant)
    .bind(employee)
    .bind(start)
    .bind(end)
    .bind(status)
    .bind(reason)
    .bind(created)
    .bind(approved)
    .bind(PIA)
    .bind(exception)
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrations = false)]
async fn probe_s1_migration_0020_on_a_0019_database(pool: sqlx::PgPool) {
    let migrator = sqlx::migrate!("./migrations");
    for migration in migrator.iter().filter(|m| m.version <= 19) {
        sqlx::raw_sql(&migration.sql)
            .execute(&pool)
            .await
            .unwrap_or_else(|e| panic!("migration {}: {e}", migration.version));
    }
    let org_c = Uuid::parse_str(ORG_C).unwrap();
    let pia = Uuid::parse_str(PIA).unwrap();
    sqlx::raw_sql(&format!(
        "INSERT INTO organizations (id, name, slug) VALUES ('{ORG_C}', 'Org C T1', 'org-c-t1'); \
         INSERT INTO leave_types (tenant_id, code, name, deducts_balance) \
             VALUES ('{ORG_C}', 'vacaciones', 'Vacaciones C', TRUE) ON CONFLICT DO NOTHING; \
         INSERT INTO users (id, tenant_id, email, password_hash, role) \
             VALUES ('{PIA}', '{DEMO_ORG_ID}', 'pia@t1-probe.test', 'x', 'admin'); \
         INSERT INTO employees (id, tenant_id, first_name, last_name, email, position, hire_date) VALUES \
             ('{NIA}', '{DEMO_ORG_ID}', 'Nia', 'Uno', 'nia@t1-probe.test', 'Analista', '2019-03-01'), \
             ('{OSA}', '{DEMO_ORG_ID}', 'Osa', 'Dos', 'osa@t1-probe.test', 'Analista', '2019-03-01'), \
             ('{NIA_C}', '{ORG_C}', 'Nia', 'Uno', 'nia-c@t1-probe.test', 'Analista', '2019-03-01');"
    ))
    .execute(&pool)
    .await
    .unwrap();
    // The chain: A (kept), B and C cancelled (C only overlaps B).
    seed_row(
        &pool,
        DEMO_ORG_ID,
        Seed {
            id: C1,
            employee: NIA,
            start: "2027-01-04",
            end: "2027-01-08",
            status: "pending",
            reason: "Comentario c1",
            created: "2026-12-01 09:00:00+00",
            approved: false,
            exception: false,
        },
    )
    .await;
    seed_row(
        &pool,
        DEMO_ORG_ID,
        Seed {
            id: C2,
            employee: NIA,
            start: "2027-01-07",
            end: "2027-01-11",
            status: "approved",
            reason: "Comentario c2",
            created: "2026-12-01 09:05:00+00",
            approved: true,
            exception: false,
        },
    )
    .await;
    seed_row(
        &pool,
        DEMO_ORG_ID,
        Seed {
            id: C3,
            employee: NIA,
            start: "2027-01-10",
            end: "2027-01-14",
            status: "pending",
            reason: "Comentario c3",
            created: "2026-12-01 09:10:00+00",
            approved: false,
            exception: true,
        },
    )
    .await;
    // An equal-created_at tie: the lower id stays.
    seed_row(
        &pool,
        DEMO_ORG_ID,
        Seed {
            id: E1,
            employee: NIA,
            start: "2027-02-01",
            end: "2027-02-03",
            status: "pending",
            reason: "Comentario e1",
            created: "2026-12-02 09:00:00+00",
            approved: false,
            exception: false,
        },
    )
    .await;
    seed_row(
        &pool,
        DEMO_ORG_ID,
        Seed {
            id: E2,
            employee: NIA,
            start: "2027-02-02",
            end: "2027-02-04",
            status: "pending",
            reason: "Comentario e2",
            created: "2026-12-02 09:00:00+00",
            approved: false,
            exception: false,
        },
    )
    .await;
    // Rejected and cancelled rows never count, however early.
    seed_row(
        &pool,
        DEMO_ORG_ID,
        Seed {
            id: X1,
            employee: NIA,
            start: "2027-01-05",
            end: "2027-01-06",
            status: "rejected",
            reason: "Comentario x1",
            created: "2026-11-01 08:00:00+00",
            approved: false,
            exception: false,
        },
    )
    .await;
    seed_row(
        &pool,
        DEMO_ORG_ID,
        Seed {
            id: X2,
            employee: NIA,
            start: "2027-01-06",
            end: "2027-01-07",
            status: "cancelled",
            reason: "Comentario x2",
            created: "2026-11-01 08:00:00+00",
            approved: false,
            exception: false,
        },
    )
    .await;
    // Another person on the very same days, and another company's row.
    seed_row(
        &pool,
        DEMO_ORG_ID,
        Seed {
            id: OSA,
            employee: OSA,
            start: "2027-01-04",
            end: "2027-01-08",
            status: "approved",
            reason: "Comentario osa",
            created: "2026-12-01 09:02:00+00",
            approved: true,
            exception: false,
        },
    )
    .await;
    seed_row(
        &pool,
        org_c,
        Seed {
            id: NIA_C,
            employee: NIA_C,
            start: "2027-01-04",
            end: "2027-01-08",
            status: "pending",
            reason: "Comentario nia-c",
            created: "2026-12-01 09:03:00+00",
            approved: false,
            exception: false,
        },
    )
    .await;
    let seeded: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM leave_requests")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(seeded, 9);

    let m20 = migrator.iter().find(|m| m.version == 20).expect("0020");
    sqlx::raw_sql(&m20.sql).execute(&pool).await.unwrap();

    let after: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM leave_requests")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(after, seeded, "no row is lost");
    assert_eq!(
        state_of(&pool, C1).await,
        (
            "pending".into(),
            "Comentario c1".into(),
            None,
            false,
            None,
            None
        ),
        "the earliest of the chain stays as it was"
    );
    assert_eq!(
        state_of(&pool, C2).await,
        (
            "cancelled".into(),
            "Comentario c2".into(),
            Some(pia),
            true,
            None,
            None
        ),
        "cancelled by the migration, approver and comment untouched"
    );
    assert_eq!(
        state_of(&pool, C3).await,
        (
            "cancelled".into(),
            "Comentario c3".into(),
            None,
            true,
            None,
            Some(pia)
        ),
        "cancelled too (it only overlaps B), and RR.HH.'s exception names the author"
    );
    assert_eq!(
        state_of(&pool, E1).await,
        (
            "pending".into(),
            "Comentario e1".into(),
            None,
            false,
            None,
            None
        ),
        "the lower id of the tie stays"
    );
    assert_eq!(
        state_of(&pool, E2).await,
        (
            "cancelled".into(),
            "Comentario e2".into(),
            None,
            true,
            None,
            None
        )
    );
    assert_eq!(
        state_of(&pool, X1).await,
        (
            "rejected".into(),
            "Comentario x1".into(),
            None,
            false,
            None,
            None
        ),
        "a rejected row is left alone"
    );
    assert_eq!(
        state_of(&pool, X2).await,
        (
            "cancelled".into(),
            "Comentario x2".into(),
            None,
            false,
            None,
            None
        ),
        "a cancelled row is left alone (no cancelled_at is invented)"
    );
    assert_eq!(
        state_of(&pool, OSA).await,
        (
            "approved".into(),
            "Comentario osa".into(),
            Some(pia),
            false,
            None,
            None
        ),
        "another person's overlap is not Nia's problem"
    );
    assert_eq!(
        state_of(&pool, NIA_C).await,
        (
            "pending".into(),
            "Comentario nia-c".into(),
            None,
            false,
            None,
            None
        ),
        "another company's row is not cancelled"
    );

    // The rules 0020 installs, on the database it just fixed.
    let vacation: Uuid = sqlx::query_scalar(
        "SELECT id FROM leave_types WHERE tenant_id = $1 AND code = 'vacaciones'",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    for (label, start, end, reason) in [
        ("shares a day", "2027-01-04", "2027-01-09", "x"),
        ("fully contains it", "2027-01-01", "2027-01-31", "x"),
    ] {
        let err = sqlx::query(
            "INSERT INTO leave_requests \
                 (tenant_id, employee_id, leave_type_id, start_date, end_date, status, reason) \
             VALUES ($1, $2::uuid, $3, $4::date, $5::date, 'pending', $6)",
        )
        .bind(DEMO_ORG_ID)
        .bind(NIA)
        .bind(vacation)
        .bind(start)
        .bind(end)
        .bind(reason)
        .execute(&pool)
        .await
        .expect_err(label);
        assert_eq!(
            err.as_database_error().unwrap().constraint(),
            Some("leave_requests_no_overlap"),
            "{label}"
        );
    }
    let err = sqlx::query(
        "INSERT INTO leave_requests \
             (tenant_id, employee_id, leave_type_id, start_date, end_date, status, reason) \
         VALUES ($1, $2::uuid, $3, '2027-03-01', '2027-03-02', 'pending', $4)",
    )
    .bind(DEMO_ORG_ID)
    .bind(NIA)
    .bind(vacation)
    .bind("ó".repeat(251).as_str())
    .execute(&pool)
    .await
    .expect_err("251 characters do not fit");
    assert_eq!(
        err.as_database_error().unwrap().constraint(),
        Some("leave_requests_reason_length")
    );
    sqlx::query(
        "INSERT INTO leave_requests \
             (tenant_id, employee_id, leave_type_id, start_date, end_date, status, reason) \
         VALUES ($1, $2::uuid, $3, '2027-03-05', '2027-03-06', 'pending', $4)",
    )
    .bind(DEMO_ORG_ID)
    .bind(NIA)
    .bind(vacation)
    .bind("ó".repeat(250).as_str())
    .execute(&pool)
    .await
    .expect("250 characters fit");
}

// --- S2 ------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn probe_s2_creation_checks_over_http(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let app = app(pool.clone());
    let rita = login(&app, "rita@nexo.test").await;
    let lidia = login(&app, "lidia@nexo.test").await;
    let admin = login(&app, "admin@nexo.test").await;

    // The comment: 250 characters pass, 251 do not.
    let (status, text, id) = create_own(
        &app,
        &rita,
        "enfermedad",
        fday(2),
        fday(4),
        Some(&"ó".repeat(250)),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(id.is_some());
    let before = digest(&pool, t.rita).await;
    let (status, text, id) = create_own(
        &app,
        &rita,
        "enfermedad",
        fday(6),
        fday(8),
        Some(&"ó".repeat(251)),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert_eq!(id, None);
    assert!(
        text.contains("El comentario puede tener hasta 250 caracteres."),
        "{text}"
    );
    assert_eq!(digest(&pool, t.rita).await, before);

    // 365 days pass, 366 do not.
    let (status, text, _) = create_own(
        &app,
        &rita,
        "enfermedad",
        today() + Days::new(60),
        today() + Days::new(424),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "365 days: {text}");
    let before = digest(&pool, t.rita).await;
    let (status, text, id) = create_own(
        &app,
        &rita,
        "enfermedad",
        today() + Days::new(500),
        today() + Days::new(865),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert_eq!(id, None);
    assert!(
        text.contains("Una solicitud puede durar hasta 365 días."),
        "{text}"
    );
    assert_eq!(digest(&pool, t.rita).await, before);

    // Yesterday in the company's zone: refused for oneself and for a
    // leader on behalf; an admin on behalf loads the history.
    let yesterday = today().pred_opt().unwrap();
    let before = digest(&pool, t.rita).await;
    let (status, text, id) =
        create_own(&app, &rita, "enfermedad", yesterday, yesterday, None).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert_eq!(id, None);
    assert!(
        text.contains("No podés pedir fechas que ya pasaron."),
        "{text}"
    );
    let (status, text, id) =
        create_for(&app, &lidia, t.rita, "enfermedad", yesterday, yesterday).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert_eq!(id, None);
    assert!(
        text.contains("No podés pedir fechas que ya pasaron."),
        "{text}"
    );
    assert_eq!(digest(&pool, t.rita).await, before);
    let (status, text, id) =
        create_for(&app, &admin, t.rita, "enfermedad", yesterday, yesterday).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "an admin loads the past for someone else: {text}"
    );
    let loaded = id.expect("its row");
    let (start, status_row): (NaiveDate, String) =
        sqlx::query_as("SELECT start_date, status FROM leave_requests WHERE id = $1")
            .bind(loaded)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!((start, status_row.as_str()), (yesterday, "pending"));

    // An inactive legajo: their own request, one for them, and an
    // inactive actor loading for someone else.
    sqlx::query("UPDATE employees SET status = 'inactive' WHERE id = $1")
        .bind(t.rita)
        .execute(&pool)
        .await
        .unwrap();
    let (status, text, id) = create_own(
        &app,
        &rita,
        "enfermedad",
        today() + Days::new(450),
        today() + Days::new(451),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert_eq!(id, None);
    // S11 of vacaciones-cierre: an inactive legajo's session is signed out
    // before `ensure_active_user` (covered in create_checks_tests) runs.
    assert!(text.contains("Necesitás iniciar sesión."), "{text}");
    let (status, text, id) = create_for(
        &app,
        &lidia,
        t.rita,
        "enfermedad",
        today() + Days::new(452),
        today() + Days::new(453),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert_eq!(id, None);
    assert!(
        text.contains("Esa persona tiene el legajo inactivo."),
        "{text}"
    );
    sqlx::query("UPDATE employees SET status = 'inactive' WHERE id = $1")
        .bind(t.lidia)
        .execute(&pool)
        .await
        .unwrap();
    let raul_before = digest(&pool, t.raul).await;
    let (status, text, id) = create_for(
        &app,
        &lidia,
        t.raul,
        "enfermedad",
        today() + Days::new(454),
        today() + Days::new(455),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert_eq!(id, None);
    // S11: the inactive actor's session is signed out.
    assert!(
        text.contains("Necesitás iniciar sesión."),
        "the actor is inactive: {text}"
    );
    assert_eq!(
        digest(&pool, t.raul).await,
        raul_before,
        "nothing was written"
    );
}

// --- S3 ------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn probe_s3_author_trail_over_http(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let app = app(pool.clone());
    let rita = login(&app, "rita@nexo.test").await;
    let lidia = login(&app, "lidia@nexo.test").await;
    let admin = login(&app, "admin@nexo.test").await;

    // Own: the requester's account.
    let (_, _, id) = create_own(&app, &rita, "enfermedad", fday(1), fday(2), None).await;
    let id = id.unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, Option<Uuid>>(
            "SELECT created_by FROM leave_requests WHERE id = $1"
        )
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap(),
        Some(user_id(&pool, "rita@nexo.test").await),
        "an own request stores the requester's user"
    );
    assert_eq!(detail_of(&app, &rita, id).await.loaded_by, None);

    // On behalf: the acting user, and the detail names them.
    let (_, _, by_lidia) = create_for(&app, &lidia, t.rita, "enfermedad", fday(4), fday(5)).await;
    let by_lidia = by_lidia.unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, Option<Uuid>>(
            "SELECT created_by FROM leave_requests WHERE id = $1"
        )
        .bind(by_lidia)
        .fetch_one(&pool)
        .await
        .unwrap(),
        Some(user_id(&pool, "lidia@nexo.test").await)
    );
    for session in [&rita, &lidia] {
        assert_eq!(
            detail_of(&app, session, by_lidia)
                .await
                .loaded_by
                .as_deref(),
            Some("Lidia Prueba"),
            "Cargada por, only when the author differs"
        );
    }

    // An admin for their own legajo: their own request.
    let (_, _, admin_self) =
        create_for(&app, &admin, t.admin, "enfermedad", fday(6), fday(7)).await;
    let admin_self = admin_self.unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, Option<Uuid>>(
            "SELECT created_by FROM leave_requests WHERE id = $1"
        )
        .bind(admin_self)
        .fetch_one(&pool)
        .await
        .unwrap(),
        Some(user_id(&pool, "admin@nexo.test").await)
    );
    assert_eq!(detail_of(&app, &admin, admin_self).await.loaded_by, None);

    // An account the company cannot name: "Recursos Humanos".
    let hash = crate::auth::ssr::hash_password(super::tests::PASSWORD).unwrap();
    sqlx::query(
        "INSERT INTO users (tenant_id, email, password_hash, role) VALUES ($1, $2, $3, 'admin')",
    )
    .bind(DEMO_ORG_ID)
    .bind("rrhh-t1@nexo.test")
    .bind(&hash)
    .execute(&pool)
    .await
    .unwrap();
    let hr = login(&app, "rrhh-t1@nexo.test").await;
    let (_, _, by_hr) = create_for(&app, &hr, t.rita, "enfermedad", fday(8), fday(9)).await;
    let by_hr = by_hr.unwrap();
    assert_eq!(
        sqlx::query_scalar::<_, Option<Uuid>>(
            "SELECT created_by FROM leave_requests WHERE id = $1"
        )
        .bind(by_hr)
        .fetch_one(&pool)
        .await
        .unwrap(),
        Some(user_id(&pool, "rrhh-t1@nexo.test").await)
    );
    assert_eq!(
        detail_of(&app, &rita, by_hr).await.loaded_by.as_deref(),
        Some("Recursos Humanos")
    );

    // A request from before authors were kept: nothing at all.
    let permiso = type_id(&pool, DEMO_ORG_ID, "enfermedad").await;
    let legacy = insert_request(
        &pool,
        DEMO_ORG_ID,
        t.rita,
        permiso,
        (fday(11), fday(12)),
        "pending",
        None,
    )
    .await;
    assert_eq!(detail_of(&app, &rita, legacy).await.loaded_by, None);
}

#[test]
fn probe_s3_the_drawer_shows_cargada_por_only_with_an_author() {
    use super::detail_tests::{drawer, sample};
    let mut detail = sample(false);
    detail.loaded_by = Some("Lidia Prueba".into());
    let html = drawer(Ok(detail), None);
    assert!(html.contains(">Cargada por</dt>"), "{html}");
    assert!(html.contains("Lidia Prueba"), "{html}");
    let html = drawer(Ok(sample(false)), None);
    assert!(!html.contains("Cargada por"), "{html}");
}

// --- S6 ------------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn probe_s6_inactive_people_over_http(pool: sqlx::PgPool) {
    let t = team(&pool).await;
    let permiso = type_id(&pool, DEMO_ORG_ID, "enfermedad").await;
    let rita_pending = insert_request(
        &pool,
        DEMO_ORG_ID,
        t.rita,
        permiso,
        (fday(1), fday(2)),
        "pending",
        None,
    )
    .await;
    let rita_approved = insert_request(
        &pool,
        DEMO_ORG_ID,
        t.rita,
        permiso,
        (fday(3), fday(4)),
        "approved",
        None,
    )
    .await;
    let rita_rejected = insert_request(
        &pool,
        DEMO_ORG_ID,
        t.rita,
        permiso,
        (fday(5), fday(6)),
        "rejected",
        None,
    )
    .await;
    let raul_pending = insert_request(
        &pool,
        DEMO_ORG_ID,
        t.raul,
        permiso,
        (fday(1), fday(2)),
        "pending",
        None,
    )
    .await;
    sqlx::query("UPDATE employees SET status = 'inactive' WHERE id = $1")
        .bind(t.rita)
        .execute(&pool)
        .await
        .unwrap();

    let app = app(pool.clone());
    let lidia = login(&app, "lidia@nexo.test").await;

    // The list: the pending one is gone, the resolved ones stay, marked.
    let (status, _, text) = post(&app, TeamLeaveRequests::PATH, "", Some(&lidia)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let rows: Vec<TeamRequest> = leptos::serde_json::from_str(&text).unwrap();
    assert!(
        rows.iter().all(|r| r.request.id != rita_pending),
        "not offered: {text}"
    );
    for id in [rita_approved, rita_rejected] {
        let found = rows
            .iter()
            .find(|r| r.request.id == id)
            .expect("the resolved ones stay");
        assert!(found.inactive, "marked inactive");
        assert!(!found.can_decide);
    }
    let active = rows
        .iter()
        .find(|r| r.request.id == raul_pending)
        .expect("Raúl stays");
    assert!(!active.inactive && active.can_decide);

    // The page: the badge counts only what can be decided, the row and
    // its bulk selection are gone, the resolved ones keep their mark.
    let (status, body) = page(&app, "/panel/aprobaciones", &lidia).await;
    assert_eq!(status, StatusCode::OK);
    // The badge arrives as a streamed chunk after the fallback anchor:
    // exactly one badge, counting what can be decided (Raúl's 1, never
    // Rita's 2).
    let badges: Vec<&str> = open_tags(&body, "tabular-nums")
        .into_iter()
        .filter(|tag| tag.contains("rounded-pill"))
        .collect();
    assert_eq!(badges.len(), 1, "one badge: {badges:?}");
    let at = body.find(badges[0]).unwrap();
    let after = &body[at + badges[0].len()..];
    assert!(
        after.starts_with("1</span>"),
        "the badge counts 1, not the inactive pending: {badges:?} {after:?}"
    );

    let list = region(&body, r#"data-gestion="lista""#);
    let keys: Vec<String> = open_tags(list, "data-row-key=")
        .iter()
        .map(|tag| attr(tag, "data-row-key").unwrap().to_string())
        .collect();
    assert!(
        !keys.contains(&rita_pending.to_string()),
        "not selectable: {list}"
    );
    for id in [rita_approved, rita_rejected, raul_pending] {
        assert!(keys.contains(&id.to_string()), "{id} stays in the list");
    }
    let rita_row = region(list, &format!(r#"data-row-key="{rita_approved}""#));
    assert!(
        rita_row.contains(r#"data-gestion="inactivo""#) && rita_row.contains(">Inactivo<"),
        "{rita_row}"
    );

    // The detail offers no decision; the server refuses it, alone or in
    // bulk, and writes nothing.
    assert!(!detail_of(&app, &lidia, rita_pending).await.can_decide);
    let before = status_of(&pool, rita_pending).await;
    let id_s = rita_pending.to_string();
    let (status, _, text) = post(
        &app,
        DecideLeave::PATH,
        &form_body(&[("id", id_s.as_str()), ("approve", "true")]),
        Some(&lidia),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert!(text.contains(INACTIVE_DECIDE), "{text}");
    let (status, _, text) = post(
        &app,
        BulkDecideLeaves::PATH,
        &form_body(&[("ids[0]", id_s.as_str()), ("approve", "true")]),
        Some(&lidia),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let outcome: BulkOutcome = leptos::serde_json::from_str(&text).unwrap();
    assert_eq!(
        outcome.rows[0].error.as_deref(),
        Some(INACTIVE_DECIDE),
        "{text}"
    );
    assert_eq!(
        status_of(&pool, rita_pending).await,
        before,
        "nothing was written"
    );

    // The CSV: exactly one BOM, it parses, the resolved ones are there
    // with "Inactivo", the pending one is not.
    let query = form_body(&[
        ("query[search]", ""),
        ("query[status]", ""),
        ("query[sort]", "estado"),
        ("query[descending]", "false"),
    ]);
    let (status, _, text) = post(&app, TeamRequestsCsv::PATH, &query, Some(&lidia)).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let csv: String = leptos::serde_json::from_str(&text).unwrap();
    assert_eq!(csv.matches('\u{FEFF}').count(), 1, "exactly one BOM, first");
    assert!(csv.starts_with('\u{FEFF}'), "a BOM first");
    let lines: Vec<Vec<&str>> = csv
        .strip_prefix('\u{FEFF}')
        .unwrap()
        .split("\r\n")
        .filter(|line| !line.is_empty())
        .map(|line| line.split(',').collect())
        .collect();
    assert_eq!(
        lines[0],
        [
            "Nombre",
            "Correo",
            "Área",
            "Legajo",
            "Tipo de licencia",
            "Estado",
            "Solicitada el",
            "Desde",
            "Hasta",
            "Duración",
            "Comentario",
            "Excepción",
            "Motivo del rechazo",
            "Anulada por",
            "Anulada el",
            "Motivo de la anulación"
        ]
    );
    let mut people: Vec<(&str, &str, &str)> = lines[1..]
        .iter()
        .map(|fields| (fields[0], fields[3], fields[5]))
        .collect();
    people.sort();
    assert_eq!(
        people,
        [
            ("Raúl Prueba", "Activo", "Pendiente"),
            ("Rita Prueba", "Inactivo", "Aprobada"),
            ("Rita Prueba", "Inactivo", "Rechazada"),
        ]
    );
}

// --- S10 -----------------------------------------------------------------

#[sqlx::test(migrations = "./migrations")]
async fn probe_s10_a_broken_state_is_logged_without_personal_data(pool: sqlx::PgPool) {
    let _ = team(&pool).await;
    let app = app(pool.clone());
    let lidia = login(&app, "lidia@nexo.test").await;
    // The operation reads a table that is not there anymore.
    sqlx::raw_sql("ALTER TABLE leave_requests RENAME TO leave_requests_t1_broken")
        .execute(&pool)
        .await
        .unwrap();
    eprintln!("== t1 probe: log lines of a deliberately failing call ==");
    let (status, _, text) = post(&app, TeamLeaveRequests::PATH, "", Some(&lidia)).await;
    eprintln!("== t1 probe: end of the failing call ==");
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert!(
        !text.contains("Rita") && !text.contains("rita@nexo.test") && !text.contains("Raúl"),
        "no personal data reaches the client: {text}"
    );
}
