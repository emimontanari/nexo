//! The drawer's estimate in the vacation period of the chosen start date
//! (S1 of `odd/tasks/vacaciones-periodo-lct.md`): when it is not the
//! period in force, the balances of that period are asked to the server
//! once per (person, period, refresh) and kept by the page, so a refresh
//! that rebuilds the drawer never drops an answer on a disposed signal.

use chrono::NaiveDate;
use leptos::prelude::*;

use super::data::LeaveBalance;
use crate::leaves::policy::MonthDay;

/// What an answer is about: the person (`""`: the viewer), the period and
/// the page's refresh count (balances change after every refresh).
pub(super) type PeriodKey = (String, i32, i64);

/// The balances of another period, as the server answered them.
type Answer = Result<Vec<LeaveBalance>, String>;

/// The page's record of the last balances asked for another period.
#[derive(Clone, Copy)]
pub(super) struct PeriodBalances {
    /// The key last asked for; an answer about another one is stale.
    asked: RwSignal<Option<PeriodKey>>,
    answer: RwSignal<Option<(PeriodKey, Answer)>>,
}

impl PeriodBalances {
    pub fn new() -> Self {
        Self {
            asked: RwSignal::new(None),
            answer: RwSignal::new(None),
        }
    }

    /// The answer about `key`, if it arrived.
    pub fn for_key(&self, key: &PeriodKey) -> Option<Answer> {
        self.answer.with(|answer| {
            answer
                .as_ref()
                .filter(|(about, _)| about == key)
                .map(|(_, balances)| balances.clone())
        })
    }

    /// Stores the answer about `key` unless another key was asked since.
    /// Stores the answer about `key` unless another key was asked since.
    /// `try_*`: a page torn down meanwhile simply drops it.
    pub fn answered(&self, key: PeriodKey, balances: Answer) {
        let asked = self.asked.try_get_untracked().flatten();
        if asked.is_none() || asked.as_ref() == Some(&key) {
            self.answer.try_set(Some((key, balances)));
        }
    }

    /// Asks the server for the balances of `key` unless it is already
    /// answered or on its way. Effects run only in the browser.
    pub fn fetch(self, key: PeriodKey) {
        let known = self
            .answer
            .with_untracked(|answer| answer.as_ref().is_some_and(|(about, _)| *about == key));
        if known || self.asked.get_untracked().as_ref() == Some(&key) {
            return;
        }
        self.asked.set(Some(key.clone()));
        leptos::task::spawn_local(async move {
            let (person, period, _) = key.clone();
            let answer = super::data::leave_balances_in_period(person, period.to_string())
                .await
                .map(|data| data.balances)
                .map_err(|err| super::request::error_text(&err));
            self.answered(key, answer);
        });
    }
}

/// The vacation period of `start` ("aaaa-mm-dd"), given the last day of
/// the period in force (the next one starts the day after, every year).
pub fn period_of_start(start: &str, current_end: NaiveDate) -> Option<i32> {
    let start = NaiveDate::parse_from_str(start.trim(), "%Y-%m-%d").ok()?;
    Some(MonthDay::after(current_end)?.period_of(start))
}
