//! Saving the policy (S2, S5 of `odd/tasks/politicas-empresa.md`): balance
//! rules take effect from the next period, a pending change is replaced or
//! cancelled, the change log keeps only what changed, companies are apart.
//! The checks of each value and the zone: `checks_tests`.

use uuid::Uuid;

use super::super::super::tests::{insert_request, org_b, pday, period, type_id, user_with_legajo};
use super::db::{in_force_since, load};
use super::request_tests::auth;
use super::save::{save_balance, save_rules, save_zone};
use super::types::{BalanceValues, RequestRulesInput};
use crate::auth::{AuthUser, Role};
use crate::leaves::policy::{BalanceChange, BalanceRules, CarryOver, FirstYear};
use crate::leaves::policy_store::set_balance_rules;
use crate::leaves::rules::RequestRules;
use crate::tenant::DEMO_ORG_ID;

pub(super) fn said<T>(result: Result<T, leptos::prelude::ServerFnError>) -> String {
    match result {
        Ok(_) => "ok".into(),
        Err(err) => super::super::super::request::error_text(&err),
    }
}

/// `(from period, carry, first year)` of `tenant`'s balance rows.
pub(super) async fn balance_rows(pool: &sqlx::PgPool, tenant: Uuid) -> Vec<(i32, String, String)> {
    sqlx::query_as(
        "SELECT effective_from_period, carry_over, first_year FROM leave_balance_policies \
         WHERE tenant_id = $1 ORDER BY effective_from_period",
    )
    .bind(tenant)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// Every policy row of `tenant` (rules, log, zone) as text.
pub(super) async fn snapshot(pool: &sqlx::PgPool, tenant: Uuid) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT concat_ws('|', 'b', effective_from_period, carry_over, first_year) \
           FROM leave_balance_policies WHERE tenant_id = $1 \
         UNION ALL SELECT concat_ws('|', 'r', r.*) FROM leave_request_rules r \
           WHERE tenant_id = $1 \
         UNION ALL SELECT concat_ws('|', 'c', field, old_value, new_value) \
           FROM leave_policy_changes WHERE tenant_id = $1 \
         UNION ALL SELECT concat_ws('|', 'z', time_zone) FROM organizations WHERE id = $1 \
         UNION ALL SELECT concat_ws('|', 'a', id, scope, employee_id, department_id, \
                                   approver_user_id) \
           FROM leave_approver_rules WHERE tenant_id = $1 \
         UNION ALL SELECT concat_ws('|', 's', id, approver_user_id, substitute_user_id, \
                                   from_date, to_date) \
           FROM leave_approver_substitutes WHERE tenant_id = $1 \
         ORDER BY 1",
    )
    .bind(tenant)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// `(user, field, from period, old, new)` of `tenant`'s log, in the order
/// it was recorded.
async fn log(
    pool: &sqlx::PgPool,
    tenant: Uuid,
) -> Vec<(Option<Uuid>, String, Option<i32>, String, String)> {
    sqlx::query_as(
        "SELECT changed_by, field, effective_from_period, old_value, new_value \
         FROM leave_policy_changes WHERE tenant_id = $1 ORDER BY seq",
    )
    .bind(tenant)
    .fetch_all(pool)
    .await
    .unwrap()
}

pub(super) fn law_input() -> RequestRulesInput {
    RequestRules::default().into()
}

pub(super) async fn admin(pool: &sqlx::PgPool) -> AuthUser {
    user_with_legajo(pool, "admin@nexo.test", "Ada", Role::Admin).await;
    auth(pool, "admin@nexo.test").await
}

fn change(from_period: i32, carry_over: CarryOver, first_year: FirstYear) -> BalanceChange {
    BalanceChange {
        from_period,
        rules: BalanceRules {
            carry_over,
            first_year,
        },
    }
}

/// Each value rules since the oldest row of the unbroken run that keeps
/// it up to `period`; `None` when no row applies (the law's value).
#[test]
fn each_value_says_since_which_period_it_rules() {
    use CarryOver::{All, Third};
    use FirstYear::{Full, Proportional};
    let changes = [
        change(2024, Third, Full),
        change(2025, Third, Proportional),
        change(2027, All, Proportional),
    ];
    let carry = |p| in_force_since(&changes, p, |r| r.carry_over);
    let first = |p| in_force_since(&changes, p, |r| r.first_year);
    assert_eq!((carry(2023), first(2023)), (None, None));
    assert_eq!((carry(2024), first(2024)), (Some(2024), Some(2024)));
    assert_eq!((carry(2026), first(2026)), (Some(2024), Some(2025)));
    assert_eq!((carry(2027), first(2027)), (Some(2027), Some(2025)));
    assert_eq!(in_force_since(&[], 2026, |r| r.carry_over), None);
}

/// The page carries the period each value rules since: only past and
/// current rows count, a pending one does not.
#[sqlx::test(migrations = "./migrations")]
async fn the_page_says_since_when_each_value_rules(pool: sqlx::PgPool) {
    let p = period();
    let page = load(&pool, DEMO_ORG_ID).await.unwrap();
    assert_eq!((page.carry_over_since, page.first_year_since), (None, None));
    let rules = |carry_over, first_year| BalanceRules {
        carry_over,
        first_year,
    };
    set_balance_rules(
        &pool,
        DEMO_ORG_ID,
        p - 1,
        rules(CarryOver::Third, FirstYear::Full),
    )
    .await;
    set_balance_rules(
        &pool,
        DEMO_ORG_ID,
        p,
        rules(CarryOver::Third, FirstYear::Proportional),
    )
    .await;
    set_balance_rules(
        &pool,
        DEMO_ORG_ID,
        p + 1,
        rules(CarryOver::None, FirstYear::Proportional),
    )
    .await;
    let page = load(&pool, DEMO_ORG_ID).await.unwrap();
    assert_eq!(
        (page.carry_over_since, page.first_year_since),
        (Some(p - 1), Some(p))
    );
    assert_eq!(page.pending.map(|v| v.carry_over), Some("none".to_owned()));
}

/// `(base, carried)` of `employee` in `period`.
async fn balance(pool: &sqlx::PgPool, employee: Uuid, period: i32) -> (i64, i64) {
    let s = crate::leaves::ssr::summary(pool, DEMO_ORG_ID, employee, period)
        .await
        .unwrap();
    (s.base_days, s.carried_days)
}

#[sqlx::test(migrations = "./migrations")]
async fn a_balance_change_takes_effect_from_the_next_period(pool: sqlx::PgPool) {
    let admin = admin(&pool).await;
    // Hired Mar 1 of P: 14 days in P, 2 of them taken.
    let ana = user_with_legajo(&pool, "ana@nexo.test", "Ana", Role::Employee).await;
    let vacation = type_id(&pool, DEMO_ORG_ID, "vacaciones").await;
    let taken = (pday(11, 2), pday(11, 3));
    insert_request(&pool, DEMO_ORG_ID, ana, vacation, taken, "approved", None).await;
    let p = period();
    let now = balance(&pool, ana, p).await;
    assert_eq!(
        balance(&pool, ana, p + 1).await,
        (14, 12),
        "the law: all 12"
    );
    assert_eq!(load(&pool, DEMO_ORG_ID).await.unwrap().pending, None);

    assert_eq!(
        said(save_balance(&pool, &admin, "third", "proportional").await),
        "ok"
    );
    assert_eq!(
        balance_rows(&pool, DEMO_ORG_ID).await,
        [(p + 1, "third".into(), "proportional".into())]
    );
    assert_eq!(balance(&pool, ana, p).await, now, "P untouched");
    assert_eq!(balance(&pool, ana, p + 1).await, (14, 4), "a third of 14");
    let page = load(&pool, DEMO_ORG_ID).await.unwrap();
    assert_eq!(page.current_period, p);
    let values = |carry: &str, first: &str| BalanceValues {
        carry_over: carry.into(),
        first_year: first.into(),
    };
    assert_eq!(page.balance_now, values("all", "proportional"));
    assert_eq!(page.pending, Some(values("third", "proportional")));

    // Saved again before P+1: the pending row is replaced.
    assert_eq!(
        said(save_balance(&pool, &admin, "none", "full").await),
        "ok"
    );
    assert_eq!(
        balance_rows(&pool, DEMO_ORG_ID).await,
        [(p + 1, "none".into(), "full".into())]
    );
    assert_eq!(balance(&pool, ana, p + 1).await, (14, 0));
    assert_eq!(balance(&pool, ana, p).await, now);

    // Back to the values in force: the pending change is cancelled.
    assert_eq!(
        said(save_balance(&pool, &admin, "all", "proportional").await),
        "ok"
    );
    assert_eq!(balance_rows(&pool, DEMO_ORG_ID).await, []);
    assert_eq!(balance(&pool, ana, p + 1).await, (14, 12));
    assert_eq!(load(&pool, DEMO_ORG_ID).await.unwrap().pending, None);
}

#[sqlx::test(migrations = "./migrations")]
async fn the_change_log_keeps_only_what_changed(pool: sqlx::PgPool) {
    let ada = admin(&pool).await;
    let p = period();
    save_balance(&pool, &ada, "third", "proportional")
        .await
        .unwrap();
    let carry = (
        Some(ada.id),
        "carry_over".to_string(),
        Some(p + 1),
        "all".to_string(),
        "third".to_string(),
    );
    assert_eq!(log(&pool, DEMO_ORG_ID).await, std::slice::from_ref(&carry));
    // A save that changes nothing writes nothing.
    save_balance(&pool, &ada, "third", "proportional")
        .await
        .unwrap();
    save_rules(&pool, &ada, &law_input()).await.unwrap();
    assert_eq!(log(&pool, DEMO_ORG_ID).await.len(), 1);

    let rules = RequestRulesInput {
        monday: "block".into(),
        min_stretch_days: " 10 ".into(),
        window_from_month: "11".into(),
        ..law_input()
    };
    save_rules(&pool, &ada, &rules).await.unwrap();
    save_rules(&pool, &ada, &rules).await.unwrap();
    // Another admin changes the zone.
    user_with_legajo(&pool, "bruno@nexo.test", "Bruno", Role::Admin).await;
    let bruno = auth(&pool, "bruno@nexo.test").await;
    save_zone(&pool, &bruno, "America/Bogota").await.unwrap();
    save_zone(&pool, &bruno, "America/Bogota").await.unwrap();
    let row = |by: &AuthUser, field: &str, old: &str, new: &str| {
        (
            Some(by.id),
            field.to_string(),
            None,
            old.to_string(),
            new.to_string(),
        )
    };
    assert_eq!(
        log(&pool, DEMO_ORG_ID).await,
        [
            carry,
            // One save records its fields in the order of the form.
            row(&ada, "monday", "warn", "block"),
            row(&ada, "min_stretch_days", "7", "10"),
            row(&ada, "window_from", "10-01", "11-01"),
            row(
                &bruno,
                "time_zone",
                "America/Argentina/Buenos_Aires",
                "America/Bogota"
            ),
        ]
    );

    // The page: newest first, with who and the field in words.
    let history = load(&pool, DEMO_ORG_ID).await.unwrap().history;
    assert_eq!(history.len(), 5);
    assert_eq!(history[0].field, "time_zone");
    assert_eq!(history[0].who, "Bruno Prueba");
    assert_eq!(history[4].field, "carry_over");
    assert_eq!(history[4].from_period, Some(p + 1));
    assert_eq!(history[4].who, "Ada Prueba");
    assert!(history[0].when.len() == 16, "{}", history[0].when);
}

#[sqlx::test(migrations = "./migrations")]
async fn companies_are_kept_apart(pool: sqlx::PgPool) {
    let (tenant_b, ..) = org_b(&pool).await;
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (tenant_id, email, password_hash, role) \
         VALUES ($1, 'admin@b.test', 'x', 'admin') RETURNING id",
    )
    .bind(tenant_b)
    .fetch_one(&pool)
    .await
    .unwrap();
    let admin_b = auth(&pool, "admin@b.test").await;
    assert_eq!(admin_b.id, id);
    let demo = snapshot(&pool, DEMO_ORG_ID).await;

    save_balance(&pool, &admin_b, "none", "full").await.unwrap();
    let rules = RequestRulesInput {
        notice: "block".into(),
        ..law_input()
    };
    save_rules(&pool, &admin_b, &rules).await.unwrap();
    save_zone(&pool, &admin_b, "Europe/Madrid").await.unwrap();

    assert_eq!(
        snapshot(&pool, DEMO_ORG_ID).await,
        demo,
        "the demo company untouched"
    );
    assert_eq!(load(&pool, DEMO_ORG_ID).await.unwrap().history, []);
    let page_b = load(&pool, tenant_b).await.unwrap();
    assert_eq!(page_b.history.len(), 4);
    assert_eq!(page_b.time_zone, "Europe/Madrid");
    assert_eq!(page_b.rules.notice, "block");
    assert_eq!(balance_rows(&pool, tenant_b).await.len(), 1);
}
