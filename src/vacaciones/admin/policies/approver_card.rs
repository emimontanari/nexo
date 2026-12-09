//! "Aprobadores" (S8 of `odd/tasks/vacaciones-cierre.md`): who approves for
//! a person or for an área, and who covers an approver while they are away.
//! Two lists with the in-row delete confirmation of the catalog's cards, and
//! one form each. The card's own state is rebuilt by the panel's refresh
//! after a save; a save's answer lands on the panel's [`SectionState`].

use leptos::ev::SubmitEvent;
use leptos::prelude::*;
use uuid::Uuid;

use super::approvers::{
    full_day, state_label, ApproverOption, ApproverRuleInput, ApproverRuleRow, SubstituteInput,
    SubstituteRow, TargetOption, APPROVER_INVALID, AREA, PERSON, SAME_PERSON, SCOPES,
    SUBSTITUTE_DATES, TARGET_REQUIRED,
};
use super::limits::DATES_ORDER;
use super::page::{outcome, SectionState};
use super::server::{
    delete_approver_rule, delete_approver_substitute, save_approver_rule, save_approver_substitute,
};
use crate::ui::{
    Button, ButtonSize, ButtonType, ButtonVariant, Card, DateField, SelectField, SelectOption,
};

/// The card's fields.
#[derive(Clone, Copy)]
pub(super) struct Form {
    /// A rule's scope: [`PERSON`] or [`AREA`].
    pub scope: RwSignal<String>,
    pub target: RwSignal<String>,
    pub approver: RwSignal<String>,
    /// The rule whose deletion is being confirmed.
    pub confirm_rule: RwSignal<Option<Uuid>>,
    /// The substitution's: who is covered, who covers them, from and to.
    pub cover: RwSignal<String>,
    pub substitute: RwSignal<String>,
    pub from: RwSignal<String>,
    pub to: RwSignal<String>,
    pub confirm_substitute: RwSignal<Option<Uuid>>,
}

impl Form {
    pub(super) fn new() -> Self {
        Self {
            scope: RwSignal::new(PERSON.to_owned()),
            target: RwSignal::new(String::new()),
            approver: RwSignal::new(String::new()),
            confirm_rule: RwSignal::new(None),
            cover: RwSignal::new(String::new()),
            substitute: RwSignal::new(String::new()),
            from: RwSignal::new(String::new()),
            to: RwSignal::new(String::new()),
            confirm_substitute: RwSignal::new(None),
        }
    }
}

/// The options of `targets` as the select takes them.
fn options(targets: &[TargetOption]) -> Vec<SelectOption> {
    targets
        .iter()
        .map(|target| SelectOption::new(target.id.to_string(), target.name.clone()))
        .collect()
}

/// The error of a field, while it is one of `messages`.
fn field_error(state: SectionState, messages: &'static [&'static str]) -> Signal<Option<String>> {
    Signal::derive(move || state.error.get().filter(|e| messages.contains(&e.as_str())))
}

/// The errors shown next to their field.
const INLINE: &[&str] = &[
    TARGET_REQUIRED,
    APPROVER_INVALID,
    SAME_PERSON,
    SUBSTITUTE_DATES,
    DATES_ORDER,
];

#[component]
pub(super) fn ApproverCard(
    rules: Vec<ApproverRuleRow>,
    substitutes: Vec<SubstituteRow>,
    people: Vec<TargetOption>,
    areas: Vec<TargetOption>,
    approvers: Vec<ApproverOption>,
    state: SectionState,
    refresh: RwSignal<i64>,
    /// The fields (fresh and empty when absent).
    #[prop(optional)]
    form: Option<Form>,
) -> impl IntoView {
    let form = form.unwrap_or_else(Form::new);
    let busy = Signal::derive(move || state.busy.get());
    // A person's id is not an área's: changing the scope clears the target.
    Effect::new(move |_| {
        form.scope.get();
        form.target.try_set(String::new());
    });
    let approver_options: Vec<SelectOption> = approvers
        .iter()
        .map(|option| SelectOption::new(option.id.to_string(), option.name.clone()))
        .collect();
    let on_rule = move |ev: SubmitEvent| {
        ev.prevent_default();
        if state.busy.get_untracked() {
            return;
        }
        let input = ApproverRuleInput {
            scope: form.scope.get_untracked(),
            target: form.target.get_untracked(),
            approver: form.approver.get_untracked(),
        };
        match input.parse() {
            Err(message) => state.refuse(message),
            Ok(_) => state.save(refresh, move || save_approver_rule(input)),
        }
    };
    let on_substitute = move |ev: SubmitEvent| {
        ev.prevent_default();
        if state.busy.get_untracked() {
            return;
        }
        let input = SubstituteInput {
            approver: form.cover.get_untracked(),
            substitute: form.substitute.get_untracked(),
            from: form.from.get_untracked(),
            to: form.to.get_untracked(),
        };
        match input.parse() {
            Err(message) => state.refuse(message),
            Ok(_) => state.save(refresh, move || save_approver_substitute(input)),
        }
    };
    let scopes: Vec<SelectOption> = SCOPES
        .iter()
        .map(|(code, label)| SelectOption::new(*code, *label))
        .collect();
    let target_select = {
        move || {
            let (list, label, placeholder) = if form.scope.get() == AREA {
                (&areas, "Área", "Elegí un área")
            } else {
                (&people, "Persona", "Elegí una persona")
            };
            view! {
                <SelectField
                    label=label
                    value=form.target
                    options=options(list)
                    placeholder=placeholder
                    required=true
                    error=field_error(state, &[TARGET_REQUIRED])
                    id="politicas-aprobador-objetivo"
                />
            }
        }
    };
    let rules_list = if rules.is_empty() {
        view! {
            <p data-politicas="sin-aprobadores" class="mt-4 text-sm text-ink-muted">
                "Todavía no fijaste ningún aprobador: aprueba el líder directo de cada persona."
            </p>
        }
        .into_any()
    } else {
        let rows = rules
            .iter()
            .map(|row| {
                let id = row.id;
                let scope = if row.scope == AREA { "Área" } else { "Persona" };
                let (target, approver) = (row.target.clone(), row.approver.clone());
                let confirming = move || form.confirm_rule.get() == Some(id);
                let cells = move || {
                    if confirming() {
                        return view! {
                            <td colspan="4" class="py-2">
                                <div data-aprobadores="confirmar-eliminar" class="flex flex-col gap-3">
                                    <div class="rounded-control bg-surface-muted p-3">
                                        <p class="text-sm font-semibold text-ink">
                                            {format!("¿Quitar el aprobador de {target}?")}
                                        </p>
                                        <p class="text-sm text-ink-muted">
                                            "Volverá a aprobar el líder directo de cada persona. No se puede deshacer."
                                        </p>
                                    </div>
                                    <div class="flex flex-wrap gap-2">
                                        <Button
                                            variant=ButtonVariant::Outline
                                            size=ButtonSize::Sm
                                            disabled=busy
                                            on:click=move |_| form.confirm_rule.set(None)
                                        >
                                            "Volver"
                                        </Button>
                                        <Button
                                            variant=ButtonVariant::Danger
                                            size=ButtonSize::Sm
                                            disabled=busy
                                            on:click=move |_| {
                                                state.save(refresh, move || delete_approver_rule(id.to_string()))
                                            }
                                        >
                                            "Sí, quitar"
                                        </Button>
                                    </div>
                                </div>
                            </td>
                        }
                        .into_any();
                    }
                    view! {
                        <td class="py-2 pr-4 text-ink">{scope}</td>
                        <td class="py-2 pr-4 text-ink">{target.clone()}</td>
                        <td class="py-2 pr-4 text-ink">{approver.clone()}</td>
                        <td class="py-2 text-right whitespace-nowrap">
                            <Button
                                variant=ButtonVariant::Text
                                size=ButtonSize::Sm
                                attr:aria-label=format!("Quitar el aprobador de {target}")
                                on:click=move |_| {
                                    state.error.set(None);
                                    state.saved.set(false);
                                    form.confirm_rule.set(Some(id));
                                }
                            >
                                "Eliminar"
                            </Button>
                        </td>
                    }
                    .into_any()
                };
                view! {
                    <tr data-aprobador=id.to_string() class="border-t border-line align-top">
                        {cells}
                    </tr>
                }
            })
            .collect_view();
        view! {
            <div class="mt-4 overflow-x-auto">
                <table data-politicas="aprobadores" class="w-full text-left text-sm">
                    <thead>
                        <tr class="text-ink-muted">
                            <th scope="col" class="pb-2 pr-4 font-medium">"Alcance"</th>
                            <th scope="col" class="pb-2 pr-4 font-medium">"A quién"</th>
                            <th scope="col" class="pb-2 pr-4 font-medium">"Quién aprueba"</th>
                            <th scope="col" class="pb-2 font-medium">
                                <span class="sr-only">"Acciones"</span>
                            </th>
                        </tr>
                    </thead>
                    <tbody>{rows}</tbody>
                </table>
            </div>
        }
        .into_any()
    };
    let substitutes_list = if substitutes.is_empty() {
        view! {
            <p data-politicas="sin-sustituciones" class="mt-4 text-sm text-ink-muted">
                "No hay sustituciones."
            </p>
        }
        .into_any()
    } else {
        let rows = substitutes
            .iter()
            .map(|row| {
                let id = row.id;
                let (approver, substitute) = (row.approver.clone(), row.substitute.clone());
                let dates = format!("{} – {}", full_day(row.from), full_day(row.to));
                let standing = state_label(&row.state);
                let cells = move || {
                    if form.confirm_substitute.get() == Some(id) {
                        return view! {
                            <td colspan="5" class="py-2">
                                <div data-aprobadores="confirmar-sustitucion" class="flex flex-col gap-3">
                                    <div class="rounded-control bg-surface-muted p-3">
                                        <p class="text-sm font-semibold text-ink">
                                            {format!("¿Eliminar la sustitución de {approver}?")}
                                        </p>
                                        <p class="text-sm text-ink-muted">
                                            "Desde ese momento vuelve a aprobar esa persona. No se puede deshacer."
                                        </p>
                                    </div>
                                    <div class="flex flex-wrap gap-2">
                                        <Button
                                            variant=ButtonVariant::Outline
                                            size=ButtonSize::Sm
                                            disabled=busy
                                            on:click=move |_| form.confirm_substitute.set(None)
                                        >
                                            "Volver"
                                        </Button>
                                        <Button
                                            variant=ButtonVariant::Danger
                                            size=ButtonSize::Sm
                                            disabled=busy
                                            on:click=move |_| {
                                                state.save(refresh, move || delete_approver_substitute(id.to_string()))
                                            }
                                        >
                                            "Sí, eliminar"
                                        </Button>
                                    </div>
                                </div>
                            </td>
                        }
                        .into_any();
                    }
                    view! {
                        <td class="py-2 pr-4 text-ink">{approver.clone()}</td>
                        <td class="py-2 pr-4 text-ink">{substitute.clone()}</td>
                        <td class="py-2 pr-4 whitespace-nowrap text-ink">{dates.clone()}</td>
                        <td class="py-2 pr-4 text-ink">{standing}</td>
                        <td class="py-2 text-right whitespace-nowrap">
                            <Button
                                variant=ButtonVariant::Text
                                size=ButtonSize::Sm
                                attr:aria-label=format!("Eliminar la sustitución de {approver}")
                                on:click=move |_| {
                                    state.error.set(None);
                                    state.saved.set(false);
                                    form.confirm_substitute.set(Some(id));
                                }
                            >
                                "Eliminar"
                            </Button>
                        </td>
                    }
                    .into_any()
                };
                view! {
                    <tr data-sustitucion=id.to_string() class="border-t border-line align-top">
                        {cells}
                    </tr>
                }
            })
            .collect_view();
        view! {
            <div class="mt-4 overflow-x-auto">
                <table data-politicas="sustituciones" class="w-full text-left text-sm">
                    <thead>
                        <tr class="text-ink-muted">
                            <th scope="col" class="pb-2 pr-4 font-medium">"Quién"</th>
                            <th scope="col" class="pb-2 pr-4 font-medium">"Por quién"</th>
                            <th scope="col" class="pb-2 pr-4 font-medium">"Desde – hasta"</th>
                            <th scope="col" class="pb-2 pr-4 font-medium">"Estado"</th>
                            <th scope="col" class="pb-2 font-medium">
                                <span class="sr-only">"Acciones"</span>
                            </th>
                        </tr>
                    </thead>
                    <tbody>{rows}</tbody>
                </table>
            </div>
        }
        .into_any()
    };
    let rule_form = if approvers.is_empty() {
        view! {
            <p data-politicas="sin-usuarios" class="mt-4 text-sm text-ink-muted">
                "Tu empresa necesita un líder o una cuenta de administración activa para fijar un aprobador."
            </p>
        }
        .into_any()
    } else {
        view! {
            <form
                data-aprobadores="formulario"
                on:submit=on_rule
                class="mt-4 flex flex-col gap-3 rounded-control border border-line p-4"
            >
                <h4 class="font-medium text-ink">"Fijar un aprobador"</h4>
                <div class="grid gap-3 sm:grid-cols-3">
                    <SelectField
                        label="Alcance"
                        value=form.scope
                        options=scopes
                        id="politicas-aprobador-alcance"
                    />
                    {target_select}
                    <SelectField
                        label="Quién aprueba"
                        value=form.approver
                        options=approver_options.clone()
                        placeholder="Elegí quién aprueba"
                        required=true
                        error=field_error(state, &[APPROVER_INVALID])
                        id="politicas-aprobador-quien"
                    />
                </div>
                <div aria-live="polite" class="empty:hidden">{outcome(state, INLINE)}</div>
                <div>
                    <Button kind=ButtonType::Submit disabled=busy>
                        {move || if state.busy.get() { "Guardando…" } else { "Fijar aprobador" }}
                    </Button>
                </div>
            </form>
        }
        .into_any()
    };
    let substitute_form = if approvers.is_empty() {
        view! { <div></div> }.into_any()
    } else {
        view! {
            <form
                data-aprobadores="formulario-sustitucion"
                on:submit=on_substitute
                class="mt-4 flex flex-col gap-3 rounded-control border border-line p-4"
            >
                <h4 class="font-medium text-ink">"Designar un sustituto"</h4>
                <div class="grid gap-3 sm:grid-cols-2">
                    <SelectField
                        label="Quién"
                        value=form.cover
                        options=approver_options.clone()
                        placeholder="Elegí a quién reemplaza"
                        required=true
                        error=field_error(state, &[APPROVER_INVALID])
                        id="politicas-sustitucion-quien"
                    />
                    <SelectField
                        label="Por quién"
                        value=form.substitute
                        options=approver_options
                        placeholder="Elegí al sustituto"
                        required=true
                        error=field_error(state, &[SAME_PERSON])
                        id="politicas-sustitucion-por"
                    />
                    <DateField
                        label="Desde"
                        value=form.from
                        error=field_error(state, &[SUBSTITUTE_DATES])
                        id="politicas-sustitucion-desde"
                    />
                    <DateField
                        label="Hasta"
                        value=form.to
                        error=field_error(state, &[SUBSTITUTE_DATES, DATES_ORDER])
                        id="politicas-sustitucion-hasta"
                    />
                </div>
                <div aria-live="polite" class="empty:hidden">{outcome(state, INLINE)}</div>
                <div>
                    <Button kind=ButtonType::Submit disabled=busy>
                        {move || if state.busy.get() { "Guardando…" } else { "Designar sustituto" }}
                    </Button>
                </div>
            </form>
        }
        .into_any()
    };
    view! {
        <section data-politicas="aprobadores-card" aria-labelledby="politicas-aprobadores">
            <Card>
                <h3 id="politicas-aprobadores" class="text-lg font-semibold text-ink">"Aprobadores"</h3>
                <p class="mt-1 text-sm text-ink-muted">
                    "Por defecto aprueba el líder directo de cada persona. Acá podés fijar otro \
                     aprobador para una persona o para toda un área; el de la persona manda sobre \
                     el del área, y los dos sobre el líder. Si no hay líder, aprueba Recursos \
                     Humanos. Nadie aprueba lo propio. Rige de inmediato."
                </p>
                {rules_list}
                {rule_form}
                <h4 id="politicas-sustituciones" class="mt-6 text-base font-semibold text-ink">
                    "Sustituciones"
                </h4>
                <p class="mt-1 text-sm text-ink-muted">
                    "Mientras dura una sustitución, aprueba la persona que la cubre y la reemplazada \
                     no. Los dos días del rango cuentan. Rige de inmediato."
                </p>
                {substitutes_list}
                {substitute_form}
            </Card>
        </section>
    }
}
