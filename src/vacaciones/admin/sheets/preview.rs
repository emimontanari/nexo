//! The preview of a sheet: the totals, a row per line of the file with
//! what it applies or why it cannot, the choice to skip the wrong rows and
//! "Confirmar e importar", enabled only when something would be written.

use leptos::prelude::*;

use super::state::SheetState;
use super::types::{SheetKind, SheetReport, SheetRow};
use crate::ui::Button;

/// Why the confirm is disabled, when it is because of the rows.
fn blocked_reason(report: &SheetReport, valid_only: bool) -> Option<&'static str> {
    if report.valid == 0 {
        Some(super::types::NOTHING_VALID)
    } else if report.invalid > 0 && !valid_only {
        Some(
            "Corregí las filas con error y volvé a subir el archivo, o marcá la opción para \
             importar solo las válidas.",
        )
    } else {
        None
    }
}

fn totals(report: &SheetReport) -> String {
    format!(
        "{} válidas · {} con error · {} con aviso",
        report.valid, report.invalid, report.warnings
    )
}

fn row_view(row: SheetRow) -> impl IntoView {
    let wrong = row.error.is_some();
    let result = match row.error {
        Some(error) => {
            view! { <span class="text-danger-fg">{format!("Error: {error}")}</span> }.into_any()
        }
        None => view! {
            <span class="text-ink">{row.detail}</span>
            {row.warning.map(|warning| view! {
                <span class="mt-1 block text-warning-fg">{format!("Atención: {warning}")}</span>
            })}
        }
        .into_any(),
    };
    view! {
        <tr data-fila=row.line data-fila-error=wrong.then_some("") class="border-t border-line align-top">
            <td class="py-2 pr-4 text-ink-muted">{row.line}</td>
            <td class="py-2 pr-4 text-ink break-all">{row.email}</td>
            <td class="py-2">{result}</td>
        </tr>
    }
}

#[component]
pub fn SheetPreview(
    kind: SheetKind,
    state: SheetState,
    refresh: Option<RwSignal<u64>>,
) -> impl IntoView {
    let key = kind.key();
    let check_id = format!("planilla-{key}-solo-validas");
    move || {
        let report = state.report.get()?;
        let notice = report.notice.clone();
        let skip_choice = report.invalid > 0 && report.valid > 0;
        let summary = totals(&report);
        let rows = report.rows.clone().into_iter().map(row_view).collect_view();
        let reason = move || {
            state.report.with(|r| {
                r.as_ref()
                    .and_then(|r| blocked_reason(r, state.valid_only.get()))
            })
        };
        let check_id = check_id.clone();
        Some(view! {
            <div data-planilla-vista=key class="mt-4">
                <p data-planilla-totales="" class="text-sm font-medium text-ink">{summary}</p>
                {notice.map(|text| view! {
                    <p role="alert" class="mt-2 rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">{text}</p>
                })}
                <div class="mt-3 max-h-96 overflow-auto">
                    <table class="w-full text-left text-sm">
                        <thead>
                            <tr class="text-ink-muted">
                                <th scope="col" class="pb-2 pr-4 font-medium">"Fila"</th>
                                <th scope="col" class="pb-2 pr-4 font-medium">"Correo"</th>
                                <th scope="col" class="pb-2 font-medium">"Resultado"</th>
                            </tr>
                        </thead>
                        <tbody>{rows}</tbody>
                    </table>
                </div>
                {skip_choice.then(|| view! {
                    <div class="mt-4 flex items-center gap-2 text-sm">
                        <input
                            id=check_id.clone()
                            type="checkbox"
                            prop:checked=move || state.valid_only.get()
                            disabled=move || state.confirming.get()
                            on:change=move |ev| state.valid_only.set(event_target_checked(&ev))
                        />
                        <label for=check_id class="text-ink">
                            "Importar las filas válidas e ignorar las que tienen error"
                        </label>
                    </div>
                })}
                <div class="mt-4 flex flex-wrap items-center gap-3">
                    <Button
                        disabled=Signal::derive(move || !state.can_confirm())
                        attr:data-planilla-confirmar=key
                        on:click=move |_| state.confirm(kind, refresh)
                    >
                        "Confirmar e importar"
                    </Button>
                    {move || reason().map(|text| view! {
                        <p class="text-sm text-ink-muted">{text}</p>
                    })}
                </div>
            </div>
        })
    }
}
