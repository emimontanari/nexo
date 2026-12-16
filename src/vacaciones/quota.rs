//! The área quota in the request drawer (S6 of
//! `odd/tasks/politicas-empresa.md`): whether a request would put more
//! people of the área away on some day than the company allows. Only a
//! warning, for every leave type.
//!
//! [`area_quota`] answers with the scope and authorization of
//! [`super::absences::area_overlaps`] (the viewer, or someone they manage
//! for "Solicitar por alguien"), inside the session's tenant, and carries
//! only the área, a count and a day: never who is away.
//!
//! [`QuotaChecks`] is the page's record of the last answer, asked with
//! `spawn_local` once per (person, start, end) and round (the page's
//! `refresh` count) while the drawer is open ([`quota_ask`],
//! [`next_ask`]): closing the drawer forgets the ask, so reopening it asks
//! again, and a failed request is forgotten too ([`after_failure`]), so
//! the next trigger asks again. An answer about other dates than the last
//! asked is dropped, and a page torn down meanwhile simply drops it
//! (`try_*`).

use chrono::NaiveDate;
use leptos::prelude::*;
use serde::{Deserialize, Serialize};

use crate::leaves::warnings::LeaveWarning;

/// The answer about one range.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuotaAnswer {
    /// The person asked about, as sent (empty: the viewer).
    pub person: String,
    pub start: NaiveDate,
    pub end: NaiveDate,
    /// [`LeaveWarning::AreaQuota`] when some day goes over the cap.
    pub warning: Option<LeaveWarning>,
}

/// Whether a request of `employee_id` (empty: the viewer; otherwise
/// someone the viewer manages) from `start` to `end` (ISO dates,
/// inclusive) would go over its área's cap. Never blocks.
#[server]
pub async fn area_quota(
    start: String,
    end: String,
    employee_id: String,
) -> Result<QuotaAnswer, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    // One's own request (no one named, or one's own id sent explicitly);
    // someone else's is checked by `target`
    // (`vacaciones.solicitar_por_otro`).
    let own = employee_id.trim().is_empty()
        || uuid::Uuid::parse_str(employee_id.trim()).is_ok_and(|id| Some(id) == user.employee_id);
    if own {
        grants.check_own(Permission::LeaveRequestOwn)?;
    }
    let result = async {
        let pool = pool().await?;
        let target = if own {
            user.employee_id
        } else {
            super::absences::ssr::target(&pool, &user, &grants, &employee_id).await?
        };
        let (from, to) = super::absences::ssr::range(&start, &end)?;
        let warning = match target {
            Some(person) => {
                crate::leaves::quota::ssr::area_quota_warning(
                    &pool,
                    user.tenant_id,
                    person,
                    from,
                    to,
                )
                .await?
            }
            None => None,
        };
        Ok(QuotaAnswer {
            person: employee_id,
            start: from,
            end: to,
            warning,
        })
    };
    crate::leaves::failures::logged("area_quota", user.tenant_id, result.await)
}

/// What an answer is about: the person (`""`: the viewer) and the ISO
/// start and end as typed.
pub(super) type QuotaKey = (String, String, String);

/// One ask: the key and its round (the page's `refresh` count).
pub(super) type QuotaAsk = (QuotaKey, i64);

/// What the drawer wants asked now: the dates on screen (`key`, once
/// they are ready) in the round of `refresh`; nothing while it is closed.
pub(super) fn quota_ask(open: bool, key: Option<QuotaKey>, refresh: i64) -> Option<QuotaAsk> {
    key.filter(|_| open).map(|key| (key, refresh))
}

/// The record after the drawer wants `want`, and whether to ask the
/// server: an ask other than the last one goes out; the same one does
/// not; nothing wanted (drawer closed, dates not ready) forgets the last
/// one, so the next ask goes out even for the same dates.
pub(super) fn next_ask(
    last: Option<&QuotaAsk>,
    want: Option<QuotaAsk>,
) -> (Option<QuotaAsk>, bool) {
    let send = want.is_some() && want.as_ref() != last;
    (want, send)
}

/// The record after the request about `failed` errs: forgotten when it is
/// still the last ask, so the next trigger asks again; a later ask stays.
pub(super) fn after_failure(last: Option<QuotaAsk>, failed: &QuotaAsk) -> Option<QuotaAsk> {
    last.filter(|last| last != failed)
}

/// The page's record of the last quota asked for.
#[derive(Clone, Copy)]
pub(super) struct QuotaChecks {
    /// The ask last sent; an answer about another key is stale.
    asked: RwSignal<Option<QuotaAsk>>,
    answer: RwSignal<Option<(QuotaKey, Option<LeaveWarning>)>>,
}

impl QuotaChecks {
    pub fn new() -> Self {
        Self {
            asked: RwSignal::new(None),
            answer: RwSignal::new(None),
        }
    }

    /// The warning about `key`, once answered (`None` meanwhile, on an
    /// error or without one).
    pub fn for_key(&self, key: &QuotaKey) -> Option<LeaveWarning> {
        self.answer.with(|answer| {
            answer
                .as_ref()
                .filter(|(about, _)| about == key)
                .and_then(|(_, warning)| warning.clone())
        })
    }

    /// Stores the answer about `key` unless another key was asked since.
    pub fn answered(&self, key: QuotaKey, warning: Option<LeaveWarning>) {
        let current = self
            .asked
            .try_with_untracked(|asked| asked.as_ref().is_some_and(|(asked, _)| *asked == key));
        if current == Some(true) {
            self.answer.try_set(Some((key, warning)));
        }
    }

    /// Records that the drawer wants `want` ([`next_ask`]); the ask to
    /// send, if any.
    pub fn ask(&self, want: Option<QuotaAsk>) -> Option<QuotaAsk> {
        let last = self.asked.get_untracked();
        let (next, send) = next_ask(last.as_ref(), want);
        if next != last {
            self.asked.set(next.clone());
        }
        next.filter(|_| send)
    }

    /// The request about `ask` failed ([`after_failure`]).
    pub fn failed(&self, ask: &QuotaAsk) {
        self.asked
            .try_update(|last| *last = after_failure(last.take(), ask));
    }

    /// Asks the server about `want` unless it is the ask last sent.
    /// Effects run only in the browser.
    pub fn fetch(self, want: Option<QuotaAsk>) {
        let Some(ask) = self.ask(want) else {
            return;
        };
        leptos::task::spawn_local(async move {
            let (person, start, end) = ask.0.clone();
            // An error shows nothing (the quota only ever warns) and is
            // asked again on the next trigger.
            match area_quota(start, end, person).await {
                Ok(answer) => self.answered(ask.0, answer.warning),
                Err(_) => self.failed(&ask),
            }
        });
    }
}

#[cfg(all(test, feature = "ssr"))]
impl QuotaChecks {
    /// Tests only: `warning` as the server's answer about `key`.
    pub fn preset(&self, key: QuotaKey, warning: Option<LeaveWarning>) {
        self.asked.set(Some((key.clone(), 0)));
        self.answered(key, warning);
    }
}

impl Default for QuotaChecks {
    fn default() -> Self {
        Self::new()
    }
}
