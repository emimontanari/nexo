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
//! [`QuotaChecks`] is the page's record of the last answer, asked once per
//! (person, start, end) with `spawn_local`; an answer about other dates
//! than the last asked is dropped, and a page torn down meanwhile simply
//! drops it (`try_*`).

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
    use crate::auth::ssr::{pool, require_user};

    let user = require_user().await?;
    let pool = pool().await?;
    let target = super::absences::ssr::target(&pool, &user, &employee_id).await?;
    let (from, to) = super::absences::ssr::range(&start, &end)?;
    let warning = match target {
        Some(person) => {
            crate::leaves::quota::ssr::area_quota_warning(&pool, user.tenant_id, person, from, to)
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
}

/// What an answer is about: the person (`""`: the viewer) and the ISO
/// start and end as typed.
pub(super) type QuotaKey = (String, String, String);

/// The page's record of the last quota asked for.
#[derive(Clone, Copy)]
pub(super) struct QuotaChecks {
    /// The key last asked for; an answer about another one is stale.
    asked: RwSignal<Option<QuotaKey>>,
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
        if self.asked.try_get_untracked().flatten().as_ref() == Some(&key) {
            self.answer.try_set(Some((key, warning)));
        }
    }

    /// Asks the server about `key` unless it is the one last asked.
    /// Effects run only in the browser.
    pub fn fetch(self, key: QuotaKey) {
        if self.asked.get_untracked().as_ref() == Some(&key) {
            return;
        }
        self.asked.set(Some(key.clone()));
        leptos::task::spawn_local(async move {
            let (person, start, end) = key.clone();
            // An error says nothing: the quota only ever warns.
            let warning = area_quota(start, end, person)
                .await
                .ok()
                .and_then(|answer| answer.warning);
            self.answered(key, warning);
        });
    }
}

#[cfg(all(test, feature = "ssr"))]
impl QuotaChecks {
    /// Tests only: `warning` as the server's answer about `key`.
    pub fn preset(&self, key: QuotaKey, warning: Option<LeaveWarning>) {
        self.asked.set(Some(key.clone()));
        self.answered(key, warning);
    }
}

impl Default for QuotaChecks {
    fn default() -> Self {
        Self::new()
    }
}
