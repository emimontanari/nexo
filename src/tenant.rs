//! Multi-tenant foundation: every data row belongs to one organization
//! (`organizations`, migration 0010). The tenant of a request is the
//! organization of the signed-in user (`AuthUser::tenant_id`).
//!
//! Nexo has no sign-up path yet: organizations are created by migration
//! 0010 (the demo one) or by a direct insert. Whatever the path, a trigger
//! of migration 0018 preloads every new organization with the national
//! holidays of [`crate::leaves::holidays`] (S8 of
//! `odd/tasks/politicas-empresa.md`), and one of 0026 with the reference
//! leave-type catalog (S1 of `odd/tasks/licencias-referencia.md`).

use uuid::Uuid;

/// The demo organization ("Nexo Demo", slug `nexo-demo`), inserted with
/// this fixed id by migration 0010. Pre-existing rows were backfilled into
/// it and the demo seed writes into it.
pub const DEMO_ORG_ID: Uuid = Uuid::from_u128(0x6e65786f_0000_4000_8000_000000000001);

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::DEMO_ORG_ID;
    use uuid::Uuid;

    /// The demo organization's fixed id, as written in migration 0010.
    const DEMO: &str = "6e65786f-0000-4000-8000-000000000001";

    #[test]
    fn demo_org_constant_matches_the_migration() {
        assert_eq!(DEMO_ORG_ID, Uuid::parse_str(DEMO).unwrap());
    }

    /// Every table holding tenant data. `sessions` is deliberately absent:
    /// a session's tenant is its user's.
    const DATA_TABLES: [&str; 15] = [
        "users",
        "departments",
        "employees",
        "leave_types",
        "leave_requests",
        "leave_entitlements",
        "attendance_events",
        "shifts",
        "shift_assignments",
        "posts",
        "post_comments",
        "post_reactions",
        "company_values",
        "recognitions",
        "redemptions",
    ];

    /// Every data table created after 0010, which therefore holds no
    /// legacy row.
    const LATER_DATA_TABLES: [&str; 19] = [
        "shift_patterns",
        "shift_pattern_days",
        // 0036: the schedule of a person (manual entries and pattern
        // assignments), one row per rule.
        "shift_entry_rules",
        "shift_pattern_assignments",
        // 0037: the record of the corrections of punches by authority.
        "attendance_corrections",
        // 0038: the corrections a person asks for, and their changes.
        "attendance_requests",
        "attendance_request_changes",
        // 0042: each company's grants of its editable roles, and the
        // record of their changes.
        "role_permissions",
        "role_changes",
        // 0044: the links to choose a password (invitation, reset).
        "access_links",
        // 0047: the segmentation (axes, values and each person's).
        "segment_axes",
        "segment_values",
        "employee_segments",
        // 0048: whom a publication is addressed to.
        "audiences",
        "audience_values",
        // 0056: who viewed each publication.
        "post_views",
        // 0057: the polls of the publications, their options and votes.
        "polls",
        "poll_options",
        "poll_votes",
    ];

    /// Rows written the pre-0010 way (no tenant_id), one or more per data
    /// table, using the catalogs migrations 0005/0006/0009 seed.
    const LEGACY_ROWS: &str = "
        INSERT INTO departments (id, name)
            VALUES ('00000000-0000-0000-0000-0000000000d1', 'Ventas');
        INSERT INTO employees (id, first_name, last_name, email, position, department_id, hire_date)
            VALUES ('00000000-0000-0000-0000-0000000000e1', 'Ana', 'Ríos', 'ana@legacy.dev',
                    'Analista', '00000000-0000-0000-0000-0000000000d1', '2024-01-01'),
                   ('00000000-0000-0000-0000-0000000000e2', 'Beto', 'Soto', 'beto@legacy.dev',
                    'Analista', NULL, '2024-01-01');
        INSERT INTO users (email, password_hash, role, employee_id)
            VALUES ('ana@legacy.dev', 'x', 'admin', '00000000-0000-0000-0000-0000000000e1');
        INSERT INTO sessions (token, user_id, expires_at)
            SELECT 'legacy-token', id, now() + interval '1 day' FROM users;
        INSERT INTO leave_requests (employee_id, leave_type_id, start_date, end_date)
            SELECT '00000000-0000-0000-0000-0000000000e1', id, '2026-01-05', '2026-01-06'
            FROM leave_types WHERE code = 'vacaciones';
        INSERT INTO leave_entitlements (employee_id, year, days)
            VALUES ('00000000-0000-0000-0000-0000000000e1', 2026, 20);
        INSERT INTO attendance_events (employee_id, kind)
            VALUES ('00000000-0000-0000-0000-0000000000e1', 'in');
        INSERT INTO shift_assignments (employee_id, date, shift_id)
            SELECT '00000000-0000-0000-0000-0000000000e1', '2026-01-05', id
            FROM shifts WHERE name = 'Mañana';
        INSERT INTO posts (id, author_id, body)
            VALUES ('00000000-0000-0000-0000-0000000000a1',
                    '00000000-0000-0000-0000-0000000000e1', 'Hola');
        INSERT INTO post_comments (post_id, author_id, body)
            VALUES ('00000000-0000-0000-0000-0000000000a1',
                    '00000000-0000-0000-0000-0000000000e2', 'Chau');
        INSERT INTO post_reactions (post_id, employee_id)
            VALUES ('00000000-0000-0000-0000-0000000000a1',
                    '00000000-0000-0000-0000-0000000000e2');
        INSERT INTO recognitions (from_employee_id, to_employee_id, value_id, message, points)
            SELECT '00000000-0000-0000-0000-0000000000e1',
                   '00000000-0000-0000-0000-0000000000e2', id, 'Bien', 10
            FROM company_values WHERE name = 'Excelencia';
        INSERT INTO redemptions (employee_id, points, description)
            VALUES ('00000000-0000-0000-0000-0000000000e2', 10, 'Café');
    ";

    /// Inserts an organization and returns its id.
    async fn organization(pool: &sqlx::PgPool, slug: &str) -> Uuid {
        let (id,): (Uuid,) =
            sqlx::query_as("INSERT INTO organizations (name, slug) VALUES ($1, $1) RETURNING id")
                .bind(slug)
                .fetch_one(pool)
                .await
                .expect("inserting an organization");
        id
    }

    /// Asserts the schema contract on every data table: `tenant_id` exists,
    /// is NOT NULL and references `organizations`.
    async fn assert_tenant_columns(pool: &sqlx::PgPool, tables: &[&str]) {
        for table in tables {
            let nullable: Option<String> = sqlx::query_scalar(
                "SELECT is_nullable FROM information_schema.columns \
                 WHERE table_schema = 'public' AND table_name = $1 \
                   AND column_name = 'tenant_id'",
            )
            .bind(table)
            .fetch_optional(pool)
            .await
            .unwrap();
            assert_eq!(
                nullable.as_deref(),
                Some("NO"),
                "{table}.tenant_id must exist and be NOT NULL"
            );

            let references: i64 = sqlx::query_scalar(
                "SELECT COUNT(*) FROM pg_constraint c \
                 JOIN pg_attribute a \
                   ON a.attrelid = c.conrelid AND a.attnum = ANY(c.conkey) \
                 WHERE c.contype = 'f' \
                   AND c.conrelid = $1::regclass \
                   AND c.confrelid = 'organizations'::regclass \
                   AND a.attname = 'tenant_id'",
            )
            .bind(table)
            .fetch_one(pool)
            .await
            .unwrap();
            assert_eq!(
                references, 1,
                "{table}.tenant_id must reference organizations"
            );
        }
    }

    #[sqlx::test(migrations = false)]
    async fn migration_0010_backfills_existing_rows_into_the_demo_org(pool: sqlx::PgPool) {
        let migrator = sqlx::migrate!("./migrations");

        // A database as it stood before 0010, holding data in every table.
        for migration in migrator.iter().filter(|m| m.version < 10) {
            sqlx::raw_sql(&migration.sql)
                .execute(&pool)
                .await
                .unwrap_or_else(|e| panic!("migration {} failed: {e}", migration.version));
        }
        sqlx::raw_sql(LEGACY_ROWS)
            .execute(&pool)
            .await
            .expect("pre-0010 rows");

        for migration in migrator.iter().filter(|m| m.version == 10) {
            sqlx::raw_sql(&migration.sql)
                .execute(&pool)
                .await
                .unwrap_or_else(|e| panic!("migration {} failed: {e}", migration.version));
        }

        let demo = Uuid::parse_str(DEMO).unwrap();
        let slug: Option<String> =
            sqlx::query_scalar("SELECT slug FROM organizations WHERE id = $1")
                .bind(demo)
                .fetch_optional(&pool)
                .await
                .expect("the organizations table must exist");
        assert_eq!(slug.as_deref(), Some("nexo-demo"), "the demo org exists");

        assert_tenant_columns(&pool, &DATA_TABLES).await;

        // Every pre-existing row now belongs to the demo organization.
        for table in DATA_TABLES {
            let (total, in_demo): (i64, i64) = sqlx::query_as(&format!(
                "SELECT COUNT(*), COUNT(*) FILTER (WHERE tenant_id = $1) FROM {table}"
            ))
            .bind(demo)
            .fetch_one(&pool)
            .await
            .unwrap();
            assert!(total > 0, "{table} must hold legacy rows for this test");
            assert_eq!(
                in_demo, total,
                "every legacy {table} row must be backfilled to the demo org"
            );
        }

        // Sessions survive the migration (their tenant is their user's).
        let sessions: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sessions")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(sessions, 1);

        // Later migrations: 0011 invalidates the legacy plaintext-token
        // sessions and must leave every backfilled data row untouched. 0013
        // adds `icon` and `archived_at` to leave_types: its rows keep every
        // column they had (checked here) and get their icon (below). 0014
        // adds `opening_leave_days` to employees and `cancelled_by` /
        // `cancelled_at` to leave_requests: the other columns stay as they
        // were (checked here) and the new ones are empty (below). 0017 adds
        // the área cap `max_absent` to departments, empty for every row.
        // 0019 adds the exception trail `exception_*` to leave_requests,
        // empty for every row (below). 0020 adds its author `created_by`,
        // unknown (empty) for every row that is no exception (below). 0022
        // adds `rejection_reason` and the annulment trail `annulled_*`,
        // `annulment_reason`, empty for every row (below). 0026 adds `hours`
        // and 0030 `bank_minutes_consumed`, empty for a days request. 0032
        // adds the mark's `workplace`, unknown (empty) for every legacy mark,
        // and 0037 its `voided_at`, empty: every legacy mark stays effective.
        // 0033 adds the template's `color` (defaulted) and `archived_at`
        // (empty: every seeded template stays active). 0034 adds its
        // `description` (empty for every row, below) and the table of extra
        // ranges (empty: every row keeps its one range where it was). 0039
        // dates the legajo's status (`status_changed_at`) and the account's
        // first sign-in (`first_sign_in_at`): every other column stays, and
        // both are backfilled (below). 0041 adds the área's `description`
        // (empty for every row) and links every legajo to the position of
        // its text (`position_id`, below); its text stays as it was. 0046
        // does the same with the sede (`location_id`, below). 0048 moves whom
        // a publication is addressed to from its área (`department_id`) to
        // its audience (`audience_id`): checked below. 0049 adds whether it
        // announces a recognition (`automatic`), false for this one (below).
        // 0050 adds when it was last edited (`edited_at`), empty (below),
        // and 0051 the same of a comment. 0052 adds the place of a pinned
        // one (`pin_seq`), empty: this one is not (below). 0053 adds the
        // place of each in the feed (`seq`), the first for this one (below).
        // 0054 adds which of the six a reaction is (`kind`): 👍 (below).
        // 0055 adds the place of a comment (`seq`), the first for this one,
        // and which one it is a reply to (`parent_id` and the two columns of
        // its key), none (below). 0057 adds whether a publication has a poll
        // (`has_poll`), false for this one (below), and 0058 when a scheduled
        // one comes out (`publish_at`), empty (below).
        let fingerprint = |table: &'static str| {
            let pool = pool.clone();
            let row = match table {
                "leave_types" => "(t.id, t.code, t.name, t.deducts_balance, t.tenant_id)",
                "employees" => {
                    "(to_jsonb(t) - 'opening_leave_days' - 'status_changed_at' - 'position_id' \
                      - 'location_id')"
                }
                "users" => "(to_jsonb(t) - 'first_sign_in_at')",
                "leave_requests" => {
                    "(to_jsonb(t) - 'cancelled_by' - 'cancelled_at' - 'exception_reason' \
                      - 'exception_by' - 'exception_at' - 'created_by' - 'rejection_reason' \
                      - 'annulled_by' - 'annulled_at' - 'annulment_reason' - 'hours' \
                      - 'bank_minutes_consumed')"
                }
                "departments" => "(to_jsonb(t) - 'max_absent' - 'description')",
                "attendance_events" => "(to_jsonb(t) - 'workplace' - 'voided_at')",
                "posts" => {
                    "(to_jsonb(t) - 'department_id' - 'audience_id' - 'automatic' - 'edited_at' \
                      - 'pin_seq' - 'seq' - 'has_poll' - 'publish_at')"
                }
                "post_comments" => {
                    "(to_jsonb(t) - 'edited_at' - 'seq' - 'parent_id' - 'is_reply' \
                      - 'parent_is_reply')"
                }
                "post_reactions" => "(to_jsonb(t) - 'kind')",
                // 0033 adds the template's colour and archive trail, 0034
                // its description; the seeded rows keep every other column.
                "shifts" => "(to_jsonb(t) - 'color' - 'archived_at' - 'description')",
                _ => "t",
            };
            async move {
                sqlx::query_as::<_, (i64, Option<String>)>(&format!(
                    "SELECT COUNT(*), md5(string_agg({row}::text, ',' ORDER BY {row}::text)) \
                     FROM {table} t"
                ))
                .fetch_one(&pool)
                .await
                .unwrap()
            }
        };
        let mut before = Vec::new();
        for table in DATA_TABLES {
            before.push(fingerprint(table).await);
        }
        // Every legacy publication is for the whole company.
        let to_an_area: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM posts WHERE department_id IS NOT NULL")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(to_an_area, 0);
        for migration in migrator.iter().filter(|m| m.version >= 11) {
            sqlx::raw_sql(&migration.sql)
                .execute(&pool)
                .await
                .unwrap_or_else(|e| panic!("migration {} failed: {e}", migration.version));
        }
        let sessions: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sessions")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(sessions, 0, "0011 must invalidate the legacy sessions");
        for (table, before) in DATA_TABLES.iter().zip(before) {
            // 0026 gives the catalog the reference types: it updates the
            // two seeded ones and archives "permiso" (asserted below).
            if *table == "leave_types" {
                continue;
            }
            assert_eq!(
                fingerprint(table).await,
                before,
                "{table} rows must survive the later migrations unchanged"
            );
        }
        let icons: Vec<(String, String, String, String, bool)> = sqlx::query_as(
            "SELECT code, name, icon, unit, archived_at IS NOT NULL              FROM leave_types ORDER BY code",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(
            icons,
            [
                ("bolsa_horas".into(), "Bolsa de horas".into(), "clock".into(), "hours".into(), false),
                ("cumpleanos".into(), "Día de Cumpleaños".into(), "cake".into(), "days".into(), false),
                ("enfermedad".into(), "Licencia por Enfermedad".into(), "stethoscope".into(), "days".into(), false),
                ("estudio".into(), "Días de estudio".into(), "graduation-cap".into(), "days".into(), false),
                ("excedencia".into(), "Licencia por Excedencia".into(), "briefcase".into(), "days".into(), false),
                ("maternidad".into(), "Licencia por maternidad".into(), "baby".into(), "days".into(), false),
                ("paternidad".into(), "Licencia por Paternidad".into(), "baby".into(), "days".into(), false),
                ("permiso".into(), "Permiso especial".into(), "briefcase".into(), "days".into(), true),
                ("vacaciones".into(), "Vacaciones".into(), "tree-palm".into(), "days".into(), false),
            ],
            "0013 gives the seeded types their icon; 0026 adds the reference catalog and archives permiso"
        );
        let (described, extra_ranges, patterns, pattern_days): (i64, i64, i64, i64) =
            sqlx::query_as(
                "SELECT (SELECT COUNT(*) FROM shifts WHERE description <> ''), \
                        (SELECT COUNT(*) FROM shift_ranges), \
                        (SELECT COUNT(*) FROM shift_patterns), \
                        (SELECT COUNT(*) FROM shift_pattern_days)",
            )
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(
            (described, extra_ranges),
            (0, 0),
            "0034 makes up no description and moves no range out of its row"
        );
        assert_eq!(
            (patterns, pattern_days),
            (0, 0),
            "0035 makes up no shift pattern and no day of one"
        );
        let (voided, corrections): (i64, i64) = sqlx::query_as(
            "SELECT (SELECT COUNT(*) FROM attendance_events WHERE voided_at IS NOT NULL), \
                    (SELECT COUNT(*) FROM attendance_corrections)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            (voided, corrections),
            (0, 0),
            "0037 voids no mark and makes up no correction"
        );
        let (requests, requested_changes): (i64, i64) = sqlx::query_as(
            "SELECT (SELECT COUNT(*) FROM attendance_requests), \
                    (SELECT COUNT(*) FROM attendance_request_changes)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            (requests, requested_changes),
            (0, 0),
            "0038 makes up no request of a correction"
        );
        let links: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM access_links")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(links, 0, "0044 makes up no access link");
        // 0039: nothing recorded a change of status before, so a legajo's
        // status dates from its creation; every account existing then was
        // created with its password, so it counts as signed in (since its
        // oldest session, or its creation: 0011 left no session here).
        let (undated, unsigned): (i64, i64) = sqlx::query_as(
            "SELECT (SELECT COUNT(*) FROM employees \
                     WHERE status_changed_at IS DISTINCT FROM created_at), \
                    (SELECT COUNT(*) FROM users \
                     WHERE first_sign_in_at IS DISTINCT FROM created_at)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            (undated, unsigned),
            (0, 0),
            "0039 dates every status at its legajo's creation and signs in every account"
        );
        // 0041: every legajo with a position points at the one of its
        // company named as its text (which stays as it was, above); no área
        // gets a description.
        let (unlinked, mismatched, described): (i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT COUNT(*) FROM employees \
                     WHERE btrim(position) <> '' AND position_id IS NULL), \
                    (SELECT COUNT(*) FROM employees e JOIN positions p ON p.id = e.position_id \
                     WHERE p.name <> e.position OR p.tenant_id <> e.tenant_id), \
                    (SELECT COUNT(*) FROM departments WHERE description IS NOT NULL)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            (unlinked, mismatched, described),
            (0, 0, 0),
            "0041 links every legajo to its position and describes no área"
        );
        // 0046: every legajo with a sede points at the one of its company
        // named as its text (which stays as it was, above).
        let (unlinked, mismatched): (i64, i64) = sqlx::query_as(
            "SELECT (SELECT COUNT(*) FROM employees \
                     WHERE location IS NOT NULL AND location_id IS NULL), \
                    (SELECT COUNT(*) FROM employees e JOIN locations l ON l.id = e.location_id \
                     WHERE l.name IS DISTINCT FROM e.location OR l.tenant_id <> e.tenant_id)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            (unlinked, mismatched),
            (0, 0),
            "0046 links every legajo to its sede"
        );
        // 0048: a publication for the whole company still is (those for an
        // área, in `crate::segments::migration_0048_tests`).
        let to_an_audience: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM posts WHERE audience_id IS NOT NULL")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(to_an_audience, 0);
        // 0049: its author wrote it, though they gave a recognition too
        // (those that announce one, in `crate::comms::migration_0049_tests`).
        let automatic: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM posts WHERE automatic")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(automatic, 0);
        // 0050 and 0051: nothing could be edited before them.
        let edited: (i64, i64) = sqlx::query_as(
            "SELECT (SELECT COUNT(*) FROM posts WHERE edited_at IS NOT NULL), \
                    (SELECT COUNT(*) FROM post_comments WHERE edited_at IS NOT NULL)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(edited, (0, 0));
        // 0052: nothing was pinned (those that were, in
        // `crate::comms::migration_0052_tests`).
        let pinned: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM posts WHERE pin_seq IS NOT NULL")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(pinned, 0);
        // 0053: the only one is the first (the order of several, in
        // `crate::comms::migration_0053_tests`).
        let places: Vec<i64> = sqlx::query_scalar("SELECT seq FROM posts")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(places, [1]);
        // 0054: the only reaction was a «me gusta».
        let kinds: Vec<String> = sqlx::query_scalar("SELECT kind FROM post_reactions")
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(kinds, ["like"]);
        // 0055: the only comment is the first, and a reply to none (the order
        // of several, in `crate::comms::migration_0055_tests`).
        let comments: Vec<(i64, Option<Uuid>, bool)> =
            sqlx::query_as("SELECT seq, parent_id, is_reply FROM post_comments")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(comments, [(1, None, false)]);
        // 0057: nothing had a poll before it.
        let polls: (i64, i64) = sqlx::query_as(
            "SELECT (SELECT COUNT(*) FROM posts WHERE has_poll), (SELECT COUNT(*) FROM polls)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(polls, (0, 0));
        // 0058: nothing was scheduled before it (`places`, above: it has one).
        let scheduled: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM posts WHERE publish_at IS NOT NULL")
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(scheduled, 0);
        let (openings, cancellations): (i64, i64) = sqlx::query_as(
            "SELECT (SELECT COUNT(*) FROM employees WHERE opening_leave_days <> 0), \
                    (SELECT COUNT(*) FROM leave_requests \
                     WHERE cancelled_by IS NOT NULL OR cancelled_at IS NOT NULL \
                        OR exception_reason IS NOT NULL OR exception_by IS NOT NULL \
                        OR exception_at IS NOT NULL OR created_by IS NOT NULL \
                        OR rejection_reason IS NOT NULL OR annulled_by IS NOT NULL \
                        OR annulled_at IS NOT NULL OR annulment_reason IS NOT NULL)",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            (openings, cancellations),
            (0, 0),
            "0014 makes up no opening balance and no cancellation, 0019 no exception, \
             0020 no author, 0022 no rejection reason nor annulment"
        );
    }

    #[sqlx::test(migrations = false)]
    async fn migration_0039_dates_every_status_and_signs_in_every_account(pool: sqlx::PgPool) {
        let migrator = sqlx::migrate!("./migrations");
        for migration in migrator.iter().filter(|m| m.version < 39) {
            sqlx::raw_sql(&migration.sql)
                .execute(&pool)
                .await
                .unwrap_or_else(|e| panic!("migration {} failed: {e}", migration.version));
        }
        // A legajo already inactive, an account with two sessions and one
        // that has none, as they stood before 0039.
        sqlx::raw_sql(&format!(
            "INSERT INTO employees (id, tenant_id, first_name, last_name, email, position, \
                 hire_date, status, created_at) \
             VALUES ('00000000-0000-0000-0000-0000000000e1', '{DEMO}', 'Ana', 'Ríos', \
                     'ana@antes.dev', 'Analista', '2024-01-01', 'inactive', \
                     '2025-03-01T12:00:00Z'); \
             INSERT INTO users (id, tenant_id, email, password_hash, role, created_at) \
             VALUES ('00000000-0000-0000-0000-0000000000a1', '{DEMO}', 'con@antes.dev', 'x', \
                     'admin', '2025-01-01T12:00:00Z'), \
                    ('00000000-0000-0000-0000-0000000000a2', '{DEMO}', 'sin@antes.dev', 'x', \
                     'employee', '2025-02-01T12:00:00Z'); \
             INSERT INTO sessions (token_hash, user_id, created_at, expires_at) \
             VALUES (decode(repeat('ab', 32), 'hex'), '00000000-0000-0000-0000-0000000000a1', \
                     '2025-06-02T12:00:00Z', now() + interval '1 day'), \
                    (decode(repeat('cd', 32), 'hex'), '00000000-0000-0000-0000-0000000000a1', \
                     '2025-06-01T12:00:00Z', now() + interval '1 day');"
        ))
        .execute(&pool)
        .await
        .expect("rows before 0039");
        for migration in migrator.iter().filter(|m| m.version >= 39) {
            sqlx::raw_sql(&migration.sql)
                .execute(&pool)
                .await
                .unwrap_or_else(|e| panic!("migration {} failed: {e}", migration.version));
        }
        let (status, changed): (String, String) = sqlx::query_as(
            "SELECT status, to_char(status_changed_at AT TIME ZONE 'UTC', 'YYYY-MM-DD HH24:MI') \
             FROM employees",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            (status.as_str(), changed.as_str()),
            ("inactive", "2025-03-01 12:00"),
            "the status is kept and dated at the legajo's creation"
        );
        let signed: Vec<(String, Option<String>)> = sqlx::query_as(
            "SELECT email, to_char(first_sign_in_at AT TIME ZONE 'UTC', 'YYYY-MM-DD HH24:MI') \
             FROM users ORDER BY email",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(
            signed,
            [
                (
                    "con@antes.dev".to_owned(),
                    Some("2025-06-01 12:00".to_owned())
                ),
                (
                    "sin@antes.dev".to_owned(),
                    Some("2025-02-01 12:00".to_owned())
                ),
            ],
            "since the oldest session, or since the account was created"
        );
        // A legajo written after 0039 is dated when it is created, and an
        // account starts without a sign-in.
        let (dated, unsigned): (bool, bool) = sqlx::query_as(
            "WITH e AS (INSERT INTO employees (tenant_id, first_name, last_name, email, \
                            position, hire_date) \
                        VALUES ($1, 'Beto', 'Soto', 'beto@despues.dev', 'Analista', '2026-01-01') \
                        RETURNING created_at, status_changed_at), \
                  u AS (INSERT INTO users (tenant_id, email, password_hash, role) \
                        VALUES ($1, 'nueva@despues.dev', 'x', 'employee') \
                        RETURNING first_sign_in_at) \
             SELECT (SELECT created_at = status_changed_at FROM e), \
                    (SELECT first_sign_in_at IS NULL FROM u)",
        )
        .bind(DEMO_ORG_ID)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert!(dated && unsigned);
    }

    #[sqlx::test(migrations = false)]
    async fn migration_0040_keeps_every_organization_as_it_shows_today(pool: sqlx::PgPool) {
        let migrator = sqlx::migrate!("./migrations");
        for migration in migrator.iter().filter(|m| m.version < 40) {
            sqlx::raw_sql(&migration.sql)
                .execute(&pool)
                .await
                .unwrap_or_else(|e| panic!("migration {} failed: {e}", migration.version));
        }
        // A second company, with a zone of its own, as it stood before 0040.
        sqlx::raw_sql(
            "INSERT INTO organizations (name, slug, time_zone) \
             VALUES ('Otra', 'otra', 'America/Santiago')",
        )
        .execute(&pool)
        .await
        .expect("a company before 0040");
        let fingerprint = |row: &'static str| {
            let pool = pool.clone();
            async move {
                sqlx::query_as::<_, (i64, Option<String>)>(&format!(
                    "SELECT COUNT(*), md5(string_agg({row}::text, ',' ORDER BY id)) \
                     FROM organizations t"
                ))
                .fetch_one(&pool)
                .await
                .unwrap()
            }
        };
        let before = fingerprint("to_jsonb(t)").await;
        assert_eq!(before.0, 2);
        for migration in migrator.iter().filter(|m| m.version >= 40) {
            sqlx::raw_sql(&migration.sql)
                .execute(&pool)
                .await
                .unwrap_or_else(|e| panic!("migration {} failed: {e}", migration.version));
        }
        // 0040 adds the support e-mail (empty until an admin saves it), the
        // language (es-AR, the only one) and the brand colour (empty: the
        // default blue); every other column stays as it was.
        assert_eq!(
            fingerprint("(to_jsonb(t) - 'support_email' - 'locale' - 'brand_color')").await,
            before
        );
        let added: Vec<(Option<String>, String, Option<String>)> = sqlx::query_as(
            "SELECT support_email, locale, brand_color FROM organizations ORDER BY id",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        assert_eq!(added, vec![(None, "es-AR".to_owned(), None); 2]);
        // The stored shape: an e-mail within an address' length, a known
        // language and an upper-case `#RRGGBB`.
        let demo = Uuid::parse_str(DEMO).unwrap();
        for (column, value, accepted) in [
            ("brand_color", "#0F766E", true),
            ("brand_color", "#0f766e", false),
            ("brand_color", "#0F766", false),
            ("brand_color", "0F766E", false),
            ("locale", "es-AR", true),
            ("locale", "en-US", false),
            ("support_email", "rrhh@nexo.dev", true),
            ("support_email", "ab", false),
        ] {
            let result = sqlx::query(&format!(
                "UPDATE organizations SET {column} = $2 WHERE id = $1"
            ))
            .bind(demo)
            .bind(value)
            .execute(&pool)
            .await;
            assert_eq!(result.is_ok(), accepted, "{column} = {value}");
        }
        let long = format!("{}@nexo.dev", "a".repeat(246));
        let result = sqlx::query("UPDATE organizations SET support_email = $2 WHERE id = $1")
            .bind(demo)
            .bind(&long)
            .execute(&pool)
            .await;
        assert!(result.is_err(), "255 characters");
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn fresh_database_has_demo_org_owning_the_seeded_catalogs(pool: sqlx::PgPool) {
        assert_tenant_columns(&pool, &DATA_TABLES).await;
        assert_tenant_columns(&pool, &LATER_DATA_TABLES).await;

        let demo = Uuid::parse_str(DEMO).unwrap();
        // 0042 grants the demo org's editable roles their 29 defaults, and
        // 0045 Colaborador's directory (T2 of `odd/tasks/personas.md`).
        for (table, expected) in [
            ("leave_types", 9),
            ("shifts", 4),
            ("company_values", 4),
            ("role_permissions", 30),
        ] {
            let in_demo: i64 = sqlx::query_scalar(&format!(
                "SELECT COUNT(*) FROM {table} WHERE tenant_id = $1"
            ))
            .bind(demo)
            .fetch_one(&pool)
            .await
            .unwrap();
            assert_eq!(
                in_demo, expected,
                "the {table} catalog belongs to the demo org"
            );
        }
    }

    #[sqlx::test(migrations = "./migrations")]
    async fn catalog_uniqueness_is_per_tenant_but_user_email_is_global(pool: sqlx::PgPool) {
        let demo = Uuid::parse_str(DEMO).unwrap();
        let other = organization(&pool, "empresa-b").await;

        // The same catalog key is free in another tenant…
        let per_tenant = [
            "INSERT INTO departments (tenant_id, name) VALUES ($1, 'Ventas')",
            "INSERT INTO leave_types (tenant_id, code, name) \
             VALUES ($1, 'mudanza', 'Mudanza')",
            "INSERT INTO shifts (tenant_id, name, start_time, end_time) \
             VALUES ($1, 'Mañana', '09:00', '17:00')",
            "INSERT INTO company_values (tenant_id, emoji, name) \
             VALUES ($1, '🏆', 'Excelencia')",
        ];
        sqlx::query(per_tenant[0])
            .bind(demo)
            .execute(&pool)
            .await
            .expect("a demo department");
        for sql in per_tenant {
            sqlx::query(sql)
                .bind(other)
                .execute(&pool)
                .await
                .unwrap_or_else(|e| panic!("another tenant may reuse the key ({sql}): {e}"));
        }
        // …but stays unique inside one tenant.
        for sql in per_tenant {
            let duplicate = sqlx::query(sql).bind(other).execute(&pool).await;
            assert!(
                duplicate.is_err(),
                "a duplicate key inside one tenant must be rejected ({sql})"
            );
        }

        // users.email stays globally unique (login is by email alone).
        for tenant in [demo, other] {
            let result = sqlx::query(
                "INSERT INTO users (tenant_id, email, password_hash, role) \
                 VALUES ($1, 'unico@nexo.dev', 'x', 'admin')",
            )
            .bind(tenant)
            .execute(&pool)
            .await;
            if tenant == demo {
                result.expect("the first user with that email");
            } else {
                assert!(
                    result.is_err(),
                    "the same email in another tenant must be rejected"
                );
            }
        }
    }
}
