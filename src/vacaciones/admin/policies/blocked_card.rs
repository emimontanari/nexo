//! "Fechas bloqueadas" (S7 of `odd/tasks/politicas-empresa.md`): the
//! periods in which the company gives no vacations, each with its name,
//! dates and level ("Avisa" or "Impide pedir"). Add, edit and delete (with
//! the in-card confirmation of the leave types' catalog) rule at once. The
//! card's own state (which period is open or being deleted) is rebuilt by
//! the panel's refresh after a save; the save's answer lands only on the
//! panel's [`SectionState`].

use leptos::prelude::*;

use super::blocked_form::{editor, Form, INLINE};
use super::limits::{full_day, BlockedDateInput, BlockedDateRow};
use super::page::{outcome, SectionState};
use super::server::delete_blocked_date;
use crate::leaves::rules::{Choice, RuleLevel};
use crate::ui::{Button, ButtonSize, ButtonVariant, Card};

/// "¿Eliminar …?" in the period's own row.
fn confirmation(
    form: Form,
    state: SectionState,
    refresh: RwSignal<i64>,
    row: &BlockedDateRow,
) -> AnyView {
    let id = row.id;
    let busy = Signal::derive(move || state.busy.get());
    view! {
        <td colspan="4" class="py-2">
            <div data-bloqueadas="confirmar-eliminar" class="flex flex-col gap-3">
                <div class="rounded-control bg-surface-muted p-3">
                    <p class="text-sm font-semibold text-ink">{format!("¿Eliminar «{}»?", row.name)}</p>
                    <p class="text-sm text-ink-muted">
                        "Las solicitudes que ya se hicieron no cambian. No se puede deshacer."
                    </p>
                </div>
                <div class="flex flex-wrap gap-2">
                    <Button
                        variant=ButtonVariant::Outline
                        size=ButtonSize::Sm
                        disabled=busy
                        on:click=move |_| form.confirm.set(None)
                    >
                        "Volver"
                    </Button>
                    <Button
                        variant=ButtonVariant::Danger
                        size=ButtonSize::Sm
                        disabled=busy
                        on:click=move |_| state.save(refresh, move || delete_blocked_date(id.to_string()))
                    >
                        "Sí, eliminar"
                    </Button>
                </div>
            </div>
        </td>
    }
    .into_any()
}

/// One period: its name, dates and level, with "Editar" and "Eliminar".
fn row_view(
    form: Form,
    state: SectionState,
    refresh: RwSignal<i64>,
    row: BlockedDateRow,
) -> impl IntoView {
    let id = row.id;
    let cells = move || {
        if form.confirm.get() == Some(id) {
            return confirmation(form, state, refresh, &row);
        }
        let level = RuleLevel::parse(&row.level).map_or("", Choice::label);
        let dates = format!("{} – {}", full_day(row.start), full_day(row.end));
        let edit = BlockedDateInput::from(&row);
        view! {
            <td class="py-2 pr-4 text-ink">{row.name.clone()}</td>
            <td class="py-2 pr-4 whitespace-nowrap text-ink">{dates}</td>
            <td class="py-2 pr-4 text-ink">{level}</td>
            <td class="py-2 text-right whitespace-nowrap">
                <Button
                    variant=ButtonVariant::Text
                    size=ButtonSize::Sm
                    attr:aria-label=format!("Editar {}", row.name)
                    on:click=move |_| form.show(state, edit.clone())
                >
                    "Editar"
                </Button>
                <Button
                    variant=ButtonVariant::Text
                    size=ButtonSize::Sm
                    attr:aria-label=format!("Eliminar {}", row.name)
                    on:click=move |_| {
                        state.error.set(None);
                        state.saved.set(false);
                        form.open.set(None);
                        form.confirm.set(Some(id));
                    }
                >
                    "Eliminar"
                </Button>
            </td>
        }
        .into_any()
    };
    view! { <tr data-bloqueada=id.to_string() class="border-t border-line align-top">{cells}</tr> }
}

#[component]
pub fn BlockedCard(
    blocked: Vec<BlockedDateRow>,
    state: SectionState,
    refresh: RwSignal<i64>,
) -> impl IntoView {
    let form = Form::new();
    let list = if blocked.is_empty() {
        view! {
            <p data-politicas="sin-bloqueadas" class="mt-4 text-sm text-ink-muted">
                "No hay fechas bloqueadas."
            </p>
        }
        .into_any()
    } else {
        let rows = blocked
            .into_iter()
            .map(|row| row_view(form, state, refresh, row))
            .collect_view();
        view! {
            <div class="mt-4 overflow-x-auto">
                <table data-politicas="bloqueadas" class="w-full text-left text-sm">
                    <thead>
                        <tr class="text-ink-muted">
                            <th scope="col" class="pb-2 pr-4 font-medium">"Nombre"</th>
                            <th scope="col" class="pb-2 pr-4 font-medium">"Desde – hasta"</th>
                            <th scope="col" class="pb-2 pr-4 font-medium">"Nivel"</th>
                            <th scope="col" class="pb-2 font-medium"><span class="sr-only">"Acciones"</span></th>
                        </tr>
                    </thead>
                    <tbody>{rows}</tbody>
                </table>
            </div>
        }
        .into_any()
    };
    // Outside the form, a delete's outcome shows under the list.
    let closed_outcome = move || form.open.get().is_none().then(|| outcome(state, INLINE));
    let bottom = move || match form.open.get() {
        Some(_) => editor(form, state, refresh).into_any(),
        None => view! {
            <div class="mt-4">
                <Button
                    variant=ButtonVariant::Outline
                    on:click=move |_| form.show(state, BlockedDateInput::default())
                >
                    "Agregar fecha bloqueada"
                </Button>
            </div>
        }
        .into_any(),
    };
    view! {
        <section data-politicas="fechas-bloqueadas" aria-labelledby="politicas-bloqueadas">
            <Card>
                <h3 id="politicas-bloqueadas" class="text-lg font-semibold text-ink">"Fechas bloqueadas"</h3>
                <p class="mt-1 text-sm text-ink-muted">
                    "Períodos en los que la empresa no da vacaciones, por ejemplo un cierre de \
                     balance. Aplican a los tipos de licencia que descuentan saldo. \"Avisa\" muestra \
                     un aviso a quien pide y a quien aprueba; \"Impide pedir\" no deja enviar la \
                     solicitud. Se ven en los calendarios de ausencias y rigen de inmediato."
                </p>
                {list}
                <div aria-live="polite" class="mt-2 empty:hidden">{closed_outcome}</div>
                {bottom}
            </Card>
        </section>
    }
}
