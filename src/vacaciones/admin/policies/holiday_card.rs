//! "Feriados" (S8 of `odd/tasks/politicas-empresa.md`): the company's
//! holidays of the year on screen (the one before, the one in force in the
//! company's zone or the next), by date. Add, edit and delete (with the
//! in-card confirmation of "Fechas bloqueadas"), and "Cargar los
//! nacionales que falten" for a year the national catalog has a list for.
//! The year on screen and the last load's answer live on the panel, so a
//! refresh keeps them.

use leptos::prelude::*;

use super::holiday_form::{editor, inline, Form};
use super::holiday_types::{
    kind_label, list_day, loaded_text, no_catalog, HolidayInput, HolidayRow, HolidayYears,
};
use super::limits::full_day;
use super::page::SectionState;
use super::server::{delete_holiday, load_national_holidays};
use crate::leaves::holidays::{national, national_note};
use crate::ui::{Button, ButtonSize, ButtonVariant, Card, SelectField, SelectOption};

/// The answer of the card's last save, delete or load, in place; the
/// errors of a field show next to it instead.
fn outcome(state: SectionState, loaded: RwSignal<Option<String>>) -> impl IntoView {
    move || {
        if let Some(error) = state.error.get().filter(|e| !inline(e)) {
            return Some(view! {
                <p role="alert" class="rounded-control bg-danger-subtle px-3 py-2 text-sm text-danger-fg">
                    {error}
                </p>
            }
            .into_any());
        }
        (state.saved.get() && state.error.with(Option::is_none)).then(|| {
            let text = loaded
                .get()
                .unwrap_or_else(|| super::types::SAVED.to_owned());
            view! { <p role="status" data-politicas="guardado" class="text-sm text-success-fg">{text}</p> }
                .into_any()
        })
    }
}

/// The card's own state and the panel's.
#[derive(Clone, Copy)]
struct Ctx {
    form: Form,
    state: SectionState,
    loaded: RwSignal<Option<String>>,
    refresh: RwSignal<i64>,
}

/// "¿Eliminar …?" in the holiday's own row.
fn confirmation(ctx: Ctx, row: &HolidayRow) -> AnyView {
    let (id, state) = (row.id, ctx.state);
    let busy = Signal::derive(move || state.busy.get());
    let question = format!("¿Eliminar «{}» del {}?", row.name, full_day(row.day));
    view! {
        <td colspan="4" class="py-2">
            <div data-feriados="confirmar-eliminar" class="flex flex-col gap-3">
                <div class="rounded-control bg-surface-muted p-3">
                    <p class="text-sm font-semibold text-ink">{question}</p>
                    <p class="text-sm text-ink-muted">"Deja de verse en los calendarios de ausencias."</p>
                </div>
                <div class="flex flex-wrap gap-2">
                    <Button
                        variant=ButtonVariant::Outline
                        size=ButtonSize::Sm
                        disabled=busy
                        on:click=move |_| ctx.form.confirm.set(None)
                    >
                        "Volver"
                    </Button>
                    <Button
                        variant=ButtonVariant::Danger
                        size=ButtonSize::Sm
                        disabled=busy
                        on:click=move |_| state.save(ctx.refresh, move || delete_holiday(id.to_string()))
                    >
                        "Sí, eliminar"
                    </Button>
                </div>
            </div>
        </td>
    }
    .into_any()
}

/// One holiday: its date, name and kind, with "Editar" and "Eliminar".
fn row_view(ctx: Ctx, row: HolidayRow) -> impl IntoView {
    let (id, day) = (row.id, row.day.to_string());
    let cells = move || {
        if ctx.form.confirm.get() == Some(id) {
            return confirmation(ctx, &row);
        }
        let edit = HolidayInput::from(&row);
        view! {
            <td class="py-2 pr-4 whitespace-nowrap text-ink">{list_day(row.day)}</td>
            <td class="py-2 pr-4 text-ink">{row.name.clone()}</td>
            <td class="py-2 pr-4 whitespace-nowrap text-ink">{kind_label(&row.kind).to_owned()}</td>
            <td class="py-2 text-right whitespace-nowrap">
                <Button
                    variant=ButtonVariant::Text
                    size=ButtonSize::Sm
                    attr:aria-label=format!("Editar {}", row.name)
                    on:click=move |_| ctx.form.show(ctx.state, ctx.loaded, edit.clone())
                >
                    "Editar"
                </Button>
                <Button
                    variant=ButtonVariant::Text
                    size=ButtonSize::Sm
                    attr:aria-label=format!("Eliminar {}", row.name)
                    on:click=move |_| {
                        ctx.state.error.set(None);
                        ctx.state.saved.set(false);
                        ctx.loaded.set(None);
                        ctx.form.open.set(None);
                        ctx.form.confirm.set(Some(id));
                    }
                >
                    "Eliminar"
                </Button>
            </td>
        }
        .into_any()
    };
    view! { <tr data-feriado=day class="border-t border-line align-top">{cells}</tr> }
}

/// The list of `year`, or why it is empty.
fn list(ctx: Ctx, year: i32, rows: Vec<HolidayRow>) -> AnyView {
    if rows.is_empty() {
        return view! {
            <p data-politicas="sin-feriados" class="mt-4 text-sm text-ink-muted">
                {format!("No hay feriados cargados para {year}.")}
            </p>
        }
        .into_any();
    }
    let rows = rows
        .into_iter()
        .map(|row| row_view(ctx, row))
        .collect_view();
    view! {
        <div class="mt-4 overflow-x-auto">
            <table data-politicas="feriados" class="w-full text-left text-sm">
                <thead>
                    <tr class="text-ink-muted">
                        <th scope="col" class="pb-2 pr-4 font-medium">"Fecha"</th>
                        <th scope="col" class="pb-2 pr-4 font-medium">"Nombre"</th>
                        <th scope="col" class="pb-2 pr-4 font-medium">"Tipo"</th>
                        <th scope="col" class="pb-2 font-medium"><span class="sr-only">"Acciones"</span></th>
                    </tr>
                </thead>
                <tbody>{rows}</tbody>
            </table>
        </div>
    }
    .into_any()
}

/// "Cargar los nacionales que falten": disabled, with the reason, for a
/// year without a national list.
fn load_button(ctx: Ctx, year: i32) -> impl IntoView {
    let state = ctx.state;
    let catalog = national(year).is_some();
    let disabled = Signal::derive(move || !catalog || state.busy.get());
    let load = move |_| {
        ctx.form.open.set(None);
        ctx.form.confirm.set(None);
        ctx.loaded.set(None);
        let loaded = ctx.loaded;
        state.save(ctx.refresh, move || async move {
            let added = load_national_holidays(year).await?;
            loaded.try_set(Some(loaded_text(year, added)));
            Ok(())
        });
    };
    let reason = (!catalog).then(|| {
        view! {
            <p id="politicas-feriados-sin-lista" data-politicas="sin-lista-nacional" class="text-sm text-ink-muted">
                {no_catalog(year)}
            </p>
        }
    });
    view! {
        <Button
            variant=ButtonVariant::Outline
            disabled=disabled
            attr:aria-describedby=(!catalog).then_some("politicas-feriados-sin-lista")
            on:click=load
        >
            "Cargar los nacionales que falten"
        </Button>
        {reason}
    }
}

#[component]
pub fn HolidayCard(
    holidays: HolidayYears,
    state: SectionState,
    /// The year on screen as an offset of the one in force ("-1", "0",
    /// "1"), kept by the panel.
    year: RwSignal<String>,
    /// What the last load added, kept by the panel.
    loaded: RwSignal<Option<String>>,
    refresh: RwSignal<i64>,
) -> impl IntoView {
    let ctx = Ctx {
        form: Form::new(),
        state,
        loaded,
        refresh,
    };
    let HolidayYears { current_year, rows } = holidays;
    let options: Vec<SelectOption> = [-1, 0, 1]
        .into_iter()
        .map(|offset| SelectOption::new(offset.to_string(), (current_year + offset).to_string()))
        .collect();
    let body = move || {
        let offset = year.get().parse::<i32>().unwrap_or(0).clamp(-1, 1);
        let shown = current_year + offset;
        let of_year: Vec<HolidayRow> = rows
            .iter()
            .filter(|row| chrono::Datelike::year(&row.day) == shown)
            .cloned()
            .collect();
        let note = national_note(shown).map(|note| {
            view! {
                <p data-politicas="nota-feriados" class="mt-4 rounded-control bg-warning-subtle px-3 py-2 text-sm text-warning-fg">
                    {note}
                </p>
            }
        });
        let closed_outcome = move || {
            ctx.form
                .open
                .get()
                .is_none()
                .then(|| outcome(state, loaded))
        };
        let bottom = move || match ctx.form.open.get() {
            Some(_) => editor(ctx.form, state, refresh, shown, outcome(state, loaded)).into_any(),
            None => view! {
                <div class="mt-4 flex flex-wrap items-center gap-2">
                    <Button
                        variant=ButtonVariant::Outline
                        on:click=move |_| ctx.form.show(state, loaded, HolidayInput::default())
                    >
                        "Agregar feriado"
                    </Button>
                    {load_button(ctx, shown)}
                </div>
            }
            .into_any(),
        };
        view! {
            {note}
            {list(ctx, shown, of_year)}
            <div aria-live="polite" class="mt-2 empty:hidden">{closed_outcome}</div>
            {bottom}
        }
    };
    view! {
        <section data-politicas="feriados-card" aria-labelledby="politicas-feriados">
            <Card>
                <h3 id="politicas-feriados" class="text-lg font-semibold text-ink">"Feriados"</h3>
                <p class="mt-1 text-sm text-ink-muted">
                    "Los feriados y días no laborables de la empresa, con los nacionales ya \
                     cargados. Se ven en los calendarios de ausencias; no cambian los días que \
                     cuenta una solicitud, los saldos ni las reglas al pedir."
                </p>
                <div class="mt-4 w-full sm:w-40">
                    <SelectField label="Año" value=year options id="politicas-feriados-anio"/>
                </div>
                {body}
            </Card>
        </section>
    }
}
