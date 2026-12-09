//! The "Políticas" panel (S1): a summary line, then one card per section,
//! each with its own "Guardar cambios". The panel owns every state a save
//! touches after its answer (busy, error, success, generation, refresh):
//! the cards are rebuilt by each refresh, so an answer never writes into a
//! card that is gone, and the refresh comes last.

use std::future::Future;

use leptos::prelude::*;

use super::approver_card::ApproverCard;
use super::balance_card::BalanceCard;
use super::blocked_card::BlockedCard;
use super::history_card::HistoryCard;
use super::holiday_card::HolidayCard;
use super::hours_card::HoursCard;
use super::quota_card::QuotaCard;
use super::rules_card::RulesCard;
use super::server::admin_leave_policy;
use super::types::PolicyPage;
use super::zone_card::ZoneCard;
use crate::ui::{Skeleton, SkeletonKind};

/// What one section's save leaves behind.
#[derive(Clone, Copy)]
pub struct SectionState {
    /// Its save is on its way.
    pub busy: RwSignal<bool>,
    /// The problem of its last save (checked here or by the server).
    pub error: RwSignal<Option<String>>,
    /// Its last save went through.
    pub saved: RwSignal<bool>,
    /// Bumped by every save: only the latest one's answer counts.
    generation: RwSignal<u64>,
}

impl SectionState {
    pub fn new() -> Self {
        Self {
            busy: RwSignal::new(false),
            error: RwSignal::new(None),
            saved: RwSignal::new(false),
            generation: RwSignal::new(0),
        }
    }

    /// Shows `message` without asking the server (a value the form can
    /// already tell is wrong).
    pub fn refuse(self, message: &str) {
        self.saved.set(false);
        self.error.set(Some(message.to_owned()));
    }

    /// Runs `call` on the server: success marks the section saved and
    /// re-fetches the page (last); a failure shows in the section. A newer
    /// save, or a page that is gone, makes the answer count for nothing.
    pub fn save<F, Fut>(self, refresh: RwSignal<i64>, call: F)
    where
        F: FnOnce() -> Fut + 'static,
        Fut: Future<Output = Result<(), ServerFnError>> + 'static,
    {
        if self.busy.get_untracked() {
            return;
        }
        self.generation.update(|n| *n += 1);
        let generation = self.generation.get_untracked();
        self.error.set(None);
        self.saved.set(false);
        self.busy.set(true);
        leptos::task::spawn_local(async move {
            let result = call().await;
            if self.generation.try_get_untracked() != Some(generation) {
                return;
            }
            self.busy.try_set(false);
            match result {
                Ok(()) => {
                    self.saved.try_set(true);
                    refresh.try_update(|n| *n += 1);
                }
                Err(err) => {
                    self.error
                        .try_set(Some(super::super::super::request::error_text(&err)));
                }
            }
        });
    }
}

impl Default for SectionState {
    fn default() -> Self {
        Self::new()
    }
}

/// The panel's shared state.
#[derive(Clone, Copy)]
pub struct PolicyState {
    /// Bumped after every save: the page re-fetches.
    pub refresh: RwSignal<i64>,
    pub balance: SectionState,
    pub rules: SectionState,
    pub zone: SectionState,
    /// "Cupo por área" (S6).
    pub quotas: SectionState,
    /// "Fechas bloqueadas" (S7): its saves and deletes.
    pub blocked: SectionState,
    /// "Feriados" (S8): its saves, deletes and loads.
    pub holidays: SectionState,
    /// The year "Feriados" shows, as an offset of the one in force.
    pub holiday_year: RwSignal<String>,
    /// What the last "Cargar los nacionales que falten" added.
    pub holidays_loaded: RwSignal<Option<String>>,
    /// "Aprobadores" (S8 of `odd/tasks/vacaciones-cierre.md`): its saves
    /// and deletes.
    pub approvers: SectionState,
    /// "Bolsa de horas" (S3 of `odd/tasks/licencias-referencia.md`): its
    /// switch and its extra-hours loads.
    pub hours: SectionState,
}

impl PolicyState {
    pub fn new() -> Self {
        Self {
            refresh: RwSignal::new(0),
            balance: SectionState::new(),
            rules: SectionState::new(),
            zone: SectionState::new(),
            quotas: SectionState::new(),
            blocked: SectionState::new(),
            holidays: SectionState::new(),
            holiday_year: RwSignal::new("0".to_owned()),
            holidays_loaded: RwSignal::new(None),
            approvers: SectionState::new(),
            hours: SectionState::new(),
        }
    }
}

impl Default for PolicyState {
    fn default() -> Self {
        Self::new()
    }
}

/// The cards of `page`.
#[component]
pub fn PolicySections(page: PolicyPage, state: PolicyState) -> impl IntoView {
    let PolicyPage {
        current_period,
        balance_now,
        pending,
        rules,
        time_zone,
        zones,
        history,
        carry_over_since,
        first_year_since,
        quotas,
        blocked,
        holidays,
        approver_rules,
        substitutes,
        people,
        areas,
        approvers,
        hours_bank,
        hours_movements,
    } = page;
    view! {
        <div data-politicas="secciones" class="mt-6 flex flex-col gap-6">
            <BalanceCard
                current_period
                now=balance_now
                carry_over_since
                first_year_since
                pending
                state=state.balance
                refresh=state.refresh
            />
            <RulesCard rules state=state.rules refresh=state.refresh/>
            <QuotaCard quotas state=state.quotas refresh=state.refresh/>
            <BlockedCard blocked state=state.blocked refresh=state.refresh/>
            <HolidayCard
                holidays
                state=state.holidays
                year=state.holiday_year
                loaded=state.holidays_loaded
                refresh=state.refresh
            />
            <ApproverCard
                rules=approver_rules
                substitutes=substitutes
                people=people.clone()
                areas=areas
                approvers=approvers
                state=state.approvers
                refresh=state.refresh
            />
            <HoursCard
                enabled=hours_bank
                movements=hours_movements
                people=people
                state=state.hours
                refresh=state.refresh
            />
            <ZoneCard time_zone zones state=state.zone refresh=state.refresh/>
            <HistoryCard history/>
        </div>
    }
}

/// The panel (`?tab=politicas`); the console's gate already let only
/// admins in, and every server fn checks again.
#[component]
pub fn PoliciesPanel() -> impl IntoView {
    let state = PolicyState::new();
    let page = Resource::new(move || state.refresh.get(), |_| admin_leave_policy());
    view! {
        <div data-politicas="panel">
            <div class="mt-6 min-w-0">
                <h2 id="politicas-title" class="text-2xl font-semibold text-ink">"Políticas"</h2>
                <p class="mt-1 text-ink-muted">
                    "Definí cómo se calculan los saldos y qué pasa cuando alguien pide vacaciones \
                     fuera de las reglas. Sin cambios, rige lo que dice la ley."
                </p>
            </div>
            <Transition fallback=|| view! { <Skeleton kind=SkeletonKind::Card class="mt-6"/> }>
                {move || Suspend::new(async move {
                    match page.await {
                        Ok(page) => view! { <PolicySections page state/> }.into_any(),
                        Err(err) => view! {
                            <p role="alert" class="mt-6 rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                                {super::super::super::request::error_text(&err)}
                            </p>
                        }
                        .into_any(),
                    }
                })}
            </Transition>
        </div>
    }
}

/// The success line or the error of a section, in place; the errors in
/// `inline` are shown next to their field instead.
pub fn outcome(state: SectionState, inline: &'static [&'static str]) -> impl IntoView {
    move || {
        if let Some(error) = state.error.get().filter(|e| !inline.contains(&e.as_str())) {
            Some(
                view! {
                    <p role="alert" class="rounded-control bg-danger-subtle px-3 py-2 text-sm text-danger-fg">
                        {error}
                    </p>
                }
                .into_any(),
            )
        } else if state.saved.get() && state.error.with(Option::is_none) {
            Some(
                view! {
                    <p role="status" data-politicas="guardado" class="text-sm text-success-fg">
                        {super::types::SAVED}
                    </p>
                }
                .into_any(),
            )
        } else {
            None
        }
    }
}
