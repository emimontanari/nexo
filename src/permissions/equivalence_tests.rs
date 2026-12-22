//! Proof of equivalence (T7 of `odd/tasks/usuarios-roles-ajustes.md`),
//! closed by T9. T7 compared, for every row of the inventory of `super`
//! (today's guards, 171 rows) in every situation of [`Situation`], the
//! resolver with the DEFAULT grants against what the guard of the time
//! answered (`require_any_role`, `require_user`, `View::of`, the time
//! control's report, the approver chain...): identical except the three
//! named differences of `super` ((a), (b), (c)), which the user confirmed
//! on 15/12 (S16, S17).
//!
//! T9 moved each row out of the comparison once its guard asked the
//! resolver (the comparison would have been the resolver against itself)
//! and pinned it per situation in `super::characterization_tests`: 64 rows
//! in step 1, 51 in step 2 and the remaining 56 in steps 3 to 5 (24 of
//! Turnos, 11 of Control horario, 21 of Vacaciones) — 115 + 56 = 171. No
//! row is compared any more; the three named differences are pinned as
//! intended in `super::leader_tests` and in the characterization's
//! expectations. What stays here is the resolver's own scope property the
//! comparison relied on.

use std::collections::BTreeSet;

use uuid::Uuid;

use super::catalogue::{Permission as P, Reach, SystemRole};
use super::ssr::{resolve, Target};
use super::tests::{Situation, World};

/// Whether `permission` is one Líder holds by default.
fn leaders(permission: P) -> bool {
    permission.default_for(SystemRole::Leader)
}

/// The Líder permissions reach exactly the direct reports in each
/// situation, with the default grants (the sets the per-target rows use).
#[sqlx::test]
async fn leaders_reach_their_direct_reports_only(pool: sqlx::PgPool) {
    let w = World::build(&pool).await;
    for (situation, reports) in [
        (Situation::Admin, vec![]),
        (Situation::Leader, vec![w.r1, w.r1x]),
        (Situation::StoredLeaderWithoutReports, vec![]),
        (Situation::EmployeeWithReports, vec![w.r3]),
        (Situation::Plain, vec![]),
        (Situation::OtherAdmin, vec![]),
        (Situation::OtherLeader, vec![w.b_report]),
    ] {
        let grants = resolve(&pool, &w.get(situation).user).await.unwrap();
        let reports: BTreeSet<Uuid> = reports.into_iter().collect();
        assert_eq!(grants.reports(), &reports, "{situation:?}");
        for p in P::all().filter(|p| p.info().reach == Reach::Team && leaders(*p)) {
            for id in [w.r1, w.r1x, w.r3, w.lead, w.b_report] {
                let expected = grants.has_role(SystemRole::Admin) || reports.contains(&id);
                assert_eq!(
                    grants.can(p, Target::People(&[id])),
                    expected,
                    "{situation:?} {}",
                    p.key()
                );
            }
        }
    }
}
