//! "Cupo por área" (S6 of `odd/tasks/politicas-empresa.md`): one number
//! per área, empty for no cap, saved together. It rules at once and only
//! warns: whoever asks and whoever approves see when a request would leave
//! more people of the área away than the cap.

use leptos::ev::SubmitEvent;
use leptos::prelude::*;

use super::limits::{parse_quota, quota_code, AreaQuotaInput, AreaQuotaRow, QUOTA_INVALID};
use super::page::{outcome, SectionState};
use super::server::save_area_quotas;
use crate::ui::form::InputKind;
use crate::ui::{Button, ButtonType, Card, TextField};

#[component]
pub fn QuotaCard(
    quotas: Vec<AreaQuotaRow>,
    state: SectionState,
    refresh: RwSignal<i64>,
) -> impl IntoView {
    let rows: Vec<(AreaQuotaRow, RwSignal<String>)> = quotas
        .into_iter()
        .map(|row| {
            let value = RwSignal::new(quota_code(row.max));
            (row, value)
        })
        .collect();
    let empty = rows.is_empty();
    let rows = StoredValue::new(rows);
    let input = move || {
        rows.with_value(|rows| {
            rows.iter()
                .map(|(row, value)| AreaQuotaInput {
                    id: row.id.to_string(),
                    max: value.get(),
                })
                .collect::<Vec<_>>()
        })
    };
    let unchanged = move || {
        rows.with_value(|rows| {
            rows.iter()
                .all(|(row, value)| value.with(|text| text.trim() == quota_code(row.max)))
        })
    };
    let blocked = Signal::derive(move || unchanged() || state.busy.get());
    let on_submit = move |ev: SubmitEvent| {
        ev.prevent_default();
        if blocked.get_untracked() {
            return;
        }
        let quotas = input();
        if quotas.iter().any(|row| parse_quota(&row.max).is_err()) {
            state.refuse(QUOTA_INVALID);
        } else {
            state.save(refresh, move || save_area_quotas(quotas));
        }
    };
    let fields = rows.with_value(|rows| {
        rows.iter()
            .enumerate()
            .map(|(index, (row, value))| {
                let value = *value;
                // Shown under each field whose value is the problem.
                let error = Signal::derive(move || {
                    let refused = state.error.with(|e| e.as_deref() == Some(QUOTA_INVALID));
                    (refused && value.with(|text| parse_quota(text).is_err()))
                        .then(|| QUOTA_INVALID.to_owned())
                });
                view! {
                    <div data-cupo=row.name.clone()>
                        <TextField
                            label=format!("Máximo de personas ausentes en {}", row.name)
                            value=value
                            kind=InputKind::Number
                            placeholder="Sin tope"
                            error=error
                            id=format!("politicas-cupo-{index}")
                        />
                    </div>
                }
            })
            .collect_view()
    });
    let body = if empty {
        view! {
            <p data-politicas="sin-areas" class="mt-4 text-sm text-ink-muted">
                "Tu empresa todavía no tiene áreas cargadas."
            </p>
        }
        .into_any()
    } else {
        view! {
            <form on:submit=on_submit class="mt-4 flex flex-col gap-4">
                <div class="grid gap-3 sm:grid-cols-2">{fields}</div>
                <div aria-live="polite" class="empty:hidden">{outcome(state, &[QUOTA_INVALID])}</div>
                <div>
                    <Button kind=ButtonType::Submit disabled=blocked>
                        {move || if state.busy.get() { "Guardando…" } else { "Guardar cambios" }}
                    </Button>
                </div>
            </form>
        }
        .into_any()
    };
    view! {
        <section data-politicas="cupo" aria-labelledby="politicas-cupo">
            <Card>
                <h3 id="politicas-cupo" class="text-lg font-semibold text-ink">"Cupo por área"</h3>
                <p class="mt-1 text-sm text-ink-muted">
                    "Cuántas personas de cada área pueden estar ausentes el mismo día. Si una \
                     solicitud supera ese número algún día, le avisamos a quien pide y a quien \
                     aprueba, pero no se impide pedir. Cuentan las solicitudes aprobadas y \
                     pendientes de cualquier tipo de licencia. Dejalo vacío para no poner tope. \
                     Rige de inmediato."
                </p>
                {body}
            </Card>
        </section>
    }
}
