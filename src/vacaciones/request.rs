//! The "Nueva solicitud" drawer: tipo, desde, hasta and an optional
//! comment, validated as the user types; "Enviar solicitud" stays disabled
//! until the form is valid. It sends through the existing
//! [`crate::leaves::create_leave_request`]; on success it closes, clears
//! and bumps `refresh` (balances and table re-fetch); a server error stays
//! inline in the drawer.
//!
//! With `team` ("Solicitar por alguien" in Gestión) it opens with "¿Para
//! quién es la solicitud?", limited to the people the viewer manages; the
//! type list shows that person's balances, the texts speak of them and it
//! sends through [`CreateLeaveRequestFor`]. The request starts pending
//! and is decided like any other.

use leptos::prelude::*;

use super::data::MyBalances;
use super::format::{check, type_help, type_option};
use super::team::{CreateLeaveRequestFor, TeamBalances};
use crate::leaves::{CreateLeaveRequest, LeaveRequestInput};
use crate::ui::{
    DateField, Drawer, DrawerFooter, DrawerSection, DrawerSubmit, SelectField, SelectOption,
    TextAreaField,
};

/// Id of the dialog (its title is `<id>-title`).
pub(super) const DRAWER_ID: &str = "vacaciones-solicitud";
/// Id of the "Solicitar por alguien" dialog.
pub(super) const BEHALF_DRAWER_ID: &str = "gestion-por-alguien";
/// Longest comment, as the artboard counts it.
const COMMENT_MAX: usize = 250;

/// The values of the drawer's fields.
#[derive(Clone, Copy)]
pub(super) struct RequestForm {
    /// Legajo id of the person it is for (only with `team`).
    pub person: RwSignal<String>,
    pub leave_type: RwSignal<String>,
    /// ISO date (`aaaa-mm-dd`), as the date input gives it.
    pub start: RwSignal<String>,
    /// ISO date (`aaaa-mm-dd`).
    pub end: RwSignal<String>,
    pub comment: RwSignal<String>,
}

impl RequestForm {
    pub fn new() -> Self {
        Self {
            person: RwSignal::new(String::new()),
            leave_type: RwSignal::new(String::new()),
            start: RwSignal::new(String::new()),
            end: RwSignal::new(String::new()),
            comment: RwSignal::new(String::new()),
        }
    }

    fn clear(self) {
        for field in [
            self.person,
            self.leave_type,
            self.start,
            self.end,
            self.comment,
        ] {
            field.set(String::new());
        }
    }
}

/// The server error's own message, without the transport prefix.
pub(super) fn error_text(err: &ServerFnError) -> String {
    match err {
        ServerFnError::ServerError(message) => message.clone(),
        other => other.to_string(),
    }
}

/// A text of the drawer about someone else: "Pedís … Volvés" becomes
/// "Pide … Vuelve" and "tu saldo", "su saldo".
fn about_them(text: String, behalf: bool) -> String {
    if behalf {
        text.replace("Pedís", "Pide")
            .replace("Volvés", "Vuelve")
            .replace("tu saldo", "su saldo")
    } else {
        text
    }
}

/// The request drawer; `open` is shared with the Solicitar button.
#[component]
pub(super) fn RequestDrawer(
    open: RwSignal<bool>,
    data: MyBalances,
    refresh: RwSignal<i64>,
    /// The fields' values (fresh and empty when absent).
    #[prop(optional)]
    form: Option<RequestForm>,
    /// Request on behalf of one of these people (their balances).
    #[prop(optional)]
    team: Option<TeamBalances>,
) -> impl IntoView {
    let form = form.unwrap_or_else(RequestForm::new);
    let year = data.year;
    let behalf = team.is_some();
    let own = StoredValue::new(data.balances);
    let team = StoredValue::new(team.map(|team| team.members).unwrap_or_default());
    // The balances the type list shows: the viewer's, or the chosen
    // person's (none until someone is chosen).
    let balances = Memo::new(move |_| {
        if !behalf {
            return own.get_value();
        }
        let person = form.person.get();
        team.with_value(|members| {
            members
                .iter()
                .find(|member| member.id.to_string() == person)
                .map(|member| member.balances.clone())
                .unwrap_or_default()
        })
    });
    let create = ServerAction::<CreateLeaveRequest>::new();
    let create_for = ServerAction::<CreateLeaveRequestFor>::new();
    let result = Signal::derive(move || {
        if behalf {
            create_for.value().get()
        } else {
            create.value().get()
        }
    });
    let forget = move || {
        create.value().set(None);
        create_for.value().set(None);
    };
    let pending = Signal::derive(move || create.pending().get() || create_for.pending().get());
    let state =
        Memo::new(move |_| check(&form.leave_type.get(), &form.start.get(), &form.end.get()));

    // Sent: close, clear, re-fetch; forget the result so it fires once.
    Effect::new(move |_| {
        if let Some(Ok(_)) = result.get() {
            forget();
            form.clear();
            open.set(false);
            refresh.set(refresh.get_untracked() + 1);
        }
    });

    let close = Callback::new(move |()| {
        open.set(false);
        forget();
    });
    let valid = move || state.get().valid && (!behalf || !form.person.get().is_empty());
    let submit = Callback::new(move |()| {
        if !valid() || pending.get_untracked() {
            return;
        }
        let comment = form.comment.get_untracked();
        let input = LeaveRequestInput {
            leave_type_code: form.leave_type.get_untracked(),
            start_date: form.start.get_untracked(),
            end_date: form.end.get_untracked(),
            reason: (!comment.trim().is_empty()).then_some(comment),
        };
        if behalf {
            create_for.dispatch(CreateLeaveRequestFor {
                employee_id: form.person.get_untracked(),
                input,
            });
        } else {
            create.dispatch(CreateLeaveRequest { input });
        }
    });
    let help = move || {
        let code = form.leave_type.get();
        let text = balances.with(|all| type_help(all.iter().find(|b| b.code == code), year));
        about_them(text, behalf)
    };
    let type_select = move || {
        let options = balances.with(|all| {
            all.iter()
                .map(|b| SelectOption::new(b.code.clone(), type_option(b)))
                .collect::<Vec<_>>()
        });
        view! {
            <SelectField
                label="¿Qué vas a pedir?"
                hide_label=true
                value=form.leave_type
                options=options
                placeholder="Elegí un tipo de licencia"
                required=true
                id="vac-tipo-campo"
            />
        }
    };
    let person_block = move || {
        behalf.then(|| {
            let people = team.with_value(|members| {
                members
                    .iter()
                    .map(|m| {
                        SelectOption::new(m.id.to_string(), format!("{} · {}", m.name, m.area))
                    })
                    .collect::<Vec<_>>()
            });
            view! {
                <DrawerSection title="¿Para quién es la solicitud?" id="vac-persona">
                    <SelectField
                        label="¿Para quién es la solicitud?"
                        hide_label=true
                        value=form.person
                        options=people
                        placeholder="Elegí una persona de tu equipo"
                        required=true
                        id="vac-persona-campo"
                    />
                </DrawerSection>
            }
        })
    };
    let (title, id) = if behalf {
        ("Solicitar por alguien", BEHALF_DRAWER_ID)
    } else {
        ("Nueva solicitud", DRAWER_ID)
    };
    let (start_help, end_help) = if behalf {
        (
            "Su primer día de ausencia.",
            "Su último día de ausencia. Vuelve el día hábil siguiente.",
        )
    } else {
        (
            "Tu primer día de ausencia.",
            "Tu último día de ausencia. Volvés el día hábil siguiente.",
        )
    };
    let start_error = Signal::derive(move || state.get().start_error);
    let end_error = Signal::derive(move || state.get().end_error);
    let sendable = Signal::derive(move || valid() && !pending.get());

    view! {
        <Drawer open=open on_close=close title=title id=id on_submit=submit>
            {person_block}
            <DrawerSection title="¿Qué vas a pedir?" id="vac-tipo">
                {type_select}
                <p class="text-sm text-ink-muted" aria-live="polite">{help}</p>
            </DrawerSection>
            <DrawerSection title="¿Qué día empezás?" id="vac-desde">
                <DateField
                    label="¿Qué día empezás?"
                    hide_label=true
                    value=form.start
                    required=true
                    help=start_help
                    error=start_error
                    id="vac-desde-campo"
                />
            </DrawerSection>
            <DrawerSection title="¿Qué día terminás?" id="vac-hasta">
                <DateField
                    label="¿Qué día terminás?"
                    hide_label=true
                    value=form.end
                    required=true
                    help=end_help
                    error=end_error
                    id="vac-hasta-campo"
                />
            </DrawerSection>
            <DrawerSection title="Comentario para quien aprueba (opcional)" id="vac-obs">
                <TextAreaField
                    label="Comentario para quien aprueba"
                    hide_label=true
                    optional=true
                    value=form.comment
                    max_length=COMMENT_MAX
                    rows=5
                    placeholder="Por ejemplo: quién te cubre o cómo ubicarte si surge algo urgente"
                    id="vac-obs-campo"
                />
            </DrawerSection>
            <DrawerFooter slot>
                <div class="flex flex-col gap-2">
                    {move || {
                        result
                            .get()
                            .and_then(Result::err)
                            .map(|err| view! {
                                <p
                                    role="alert"
                                    class="rounded-control bg-danger-subtle px-3 py-2 text-sm text-danger-fg"
                                >
                                    {error_text(&err)}
                                </p>
                            })
                    }}
                    <p class="text-center text-sm text-ink-muted" aria-live="polite">
                        {move || about_them(state.get().note, behalf)}
                    </p>
                    <DrawerSubmit valid=sendable>
                        {move || if pending.get() { "Enviando…" } else { "Enviar solicitud" }}
                    </DrawerSubmit>
                </div>
            </DrawerFooter>
        </Drawer>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::super::data::LeaveBalance;
    use super::*;
    use crate::test_support::{attr, has_class, nesting_violations, open_tags};

    fn data() -> MyBalances {
        let balance = |code: &str, name: &str, capped: bool| LeaveBalance {
            code: code.into(),
            name: name.into(),
            capped,
            entitlement_days: 15,
            available_days: capped.then_some(9),
            used_days: 3,
            pending_days: 0,
        };
        MyBalances {
            year: 2026,
            balances: vec![
                balance("vacaciones", "Vacaciones", true),
                balance("enfermedad", "Enfermedad", false),
            ],
        }
    }

    /// The drawer, open, with the fields set to `values`.
    fn render(values: [&'static str; 4]) -> String {
        Owner::new().with(move || {
            let form = RequestForm::new();
            for (field, value) in [form.leave_type, form.start, form.end, form.comment]
                .into_iter()
                .zip(values)
            {
                field.set(value.to_owned());
            }
            let open = RwSignal::new(true);
            let refresh = RwSignal::new(0);
            view! { <RequestDrawer open data=data() refresh form/> }
                .into_view()
                .to_html()
        })
    }

    #[test]
    fn empty_drawer_has_the_questions_and_a_disabled_submit() {
        let html = render(["", "", "", ""]);

        assert_eq!(nesting_violations(&html), Vec::<String>::new());
        let dialog = open_tags(&html, r#"role="dialog""#)[0];
        assert_eq!(attr(dialog, "id"), Some(DRAWER_ID));
        assert!(html.contains(">Nueva solicitud</h2>"), "{html}");
        for question in [
            "¿Qué vas a pedir?",
            "¿Qué día empezás?",
            "¿Qué día terminás?",
            "Comentario para quien aprueba (opcional)",
        ] {
            assert!(html.contains(&format!(">{question}</h3>")), "{question}");
        }
        // The questions are the visible labels; the fields' own labels
        // are for screen readers only.
        for id in [
            "vac-tipo-campo",
            "vac-desde-campo",
            "vac-hasta-campo",
            "vac-obs-campo",
        ] {
            let label = open_tags(&html, &format!(r#"for="{id}""#))[0];
            assert!(has_class(label, "sr-only"), "{label}");
        }
        assert!(
            html.contains(r#"<option value="vacaciones">Vacaciones · 9 días disponibles</option>"#),
            "{html}"
        );
        assert!(html.contains(">Enfermedad · sin tope</option>"), "{html}");
        assert!(
            html.contains(">Ves el saldo de cada tipo en la lista.</p>"),
            "{html}"
        );
        assert!(html.contains(">Tu primer día de ausencia.</p>"), "{html}");
        assert!(html.contains(">0/250</p>"), "{html}");
        assert!(
            html.contains(">Completá el tipo y las fechas para enviar la solicitud.</p>"),
            "{html}"
        );
        let submit = open_tags(&html, r#"type="submit""#)[0];
        assert!(submit.contains(" disabled"), "{submit}");
        assert!(html.contains("Enviar solicitud</button>"), "{html}");
        assert!(!html.contains(r#"aria-invalid="true""#), "{html}");
        assert!(!html.contains(r#"role="alert""#), "{html}");
    }

    #[test]
    fn end_before_start_marks_the_end_invalid() {
        let html = render(["vacaciones", "2026-12-28", "2026-12-23", "Viaje"]);

        let end = open_tags(&html, r#"id="vac-hasta-campo""#)[0];
        assert_eq!(attr(end, "aria-invalid"), Some("true"), "{end}");
        assert_eq!(
            attr(end, "aria-describedby"),
            Some("vac-hasta-campo-help vac-hasta-campo-error")
        );
        assert!(
            html.contains("La fecha de fin no puede ser anterior al 28/12/2026."),
            "{html}"
        );
        let start = open_tags(&html, r#"id="vac-desde-campo""#)[0];
        assert_eq!(attr(start, "aria-invalid"), None, "{start}");
        assert!(open_tags(&html, r#"type="submit""#)[0].contains(" disabled"));
        assert!(html.contains(">Corregí la fecha de fin para enviar la solicitud.</p>"));
        assert!(html.contains(">5/250</p>"), "{html}");
        assert!(
            html.contains(">Se descuentan días corridos de tu saldo 2026.</p>"),
            "{html}"
        );
    }

    #[test]
    fn valid_form_enables_the_submit() {
        let html = render(["enfermedad", "2026-12-28", "2027-01-03", ""]);

        let submit = open_tags(&html, r#"type="submit""#)[0];
        assert!(!submit.contains(" disabled"), "{submit}");
        assert!(has_class(submit, "bg-brand-600"), "{submit}");
        assert!(html.contains(">Pedís 7 días corridos. Volvés el lunes 4 de enero.</p>"));
        assert!(
            html.contains(">No descuenta de tu saldo anual.</p>"),
            "{html}"
        );
    }

    #[test]
    fn server_errors_lose_the_transport_prefix() {
        assert_eq!(
            error_text(&ServerFnError::new("Ese tipo de permiso no existe.")),
            "Ese tipo de permiso no existe."
        );
    }

    fn team() -> TeamBalances {
        let member = |name: &str, available: i64| super::super::team::MemberBalances {
            id: uuid::Uuid::new_v4(),
            name: name.into(),
            email: "x@nexo.test".into(),
            area: "Ventas".into(),
            balances: vec![LeaveBalance {
                code: "vacaciones".into(),
                name: "Vacaciones".into(),
                capped: true,
                entitlement_days: 15,
                available_days: Some(available),
                used_days: 15 - available,
                pending_days: 0,
            }],
        };
        TeamBalances {
            year: 2026,
            members: vec![member("Rita Ríos", 4), member("Raúl Paz", 11)],
        }
    }

    fn render_for(person: Option<usize>, values: [&'static str; 3]) -> String {
        Owner::new().with(move || {
            let team = team();
            let form = RequestForm::new();
            if let Some(index) = person {
                form.person.set(team.members[index].id.to_string());
            }
            for (field, value) in [form.leave_type, form.start, form.end]
                .into_iter()
                .zip(values)
            {
                field.set(value.to_owned());
            }
            let open = RwSignal::new(true);
            let refresh = RwSignal::new(0);
            let data = MyBalances {
                year: 2026,
                balances: Vec::new(),
            };
            view! { <RequestDrawer open data refresh form team/> }
                .into_view()
                .to_html()
        })
    }

    #[test]
    fn on_behalf_asks_for_whom_first_and_shows_their_balance() {
        let html = render_for(None, ["", "", ""]);
        assert_eq!(nesting_violations(&html), Vec::<String>::new());
        let dialog = open_tags(&html, r#"role="dialog""#)[0];
        assert_eq!(attr(dialog, "id"), Some(BEHALF_DRAWER_ID));
        assert!(html.contains(">Solicitar por alguien</h2>"), "{html}");
        let first = html
            .find(">¿Para quién es la solicitud?</h3>")
            .expect("person block");
        assert!(first < html.find(">¿Qué vas a pedir?</h3>").unwrap());
        assert!(html.contains(">Rita Ríos · Ventas</option>"), "{html}");
        assert!(html.contains(">Raúl Paz · Ventas</option>"), "{html}");
        assert!(
            !html.contains("días disponibles"),
            "no types before a person"
        );
        assert!(html.contains(">Su primer día de ausencia.</p>"), "{html}");

        // A person chosen: their balance; complete dates enable sending.
        let html = render_for(Some(1), ["vacaciones", "2026-12-28", "2027-01-03"]);
        assert!(
            html.contains(">Vacaciones · 11 días disponibles</option>"),
            "{html}"
        );
        assert!(html.contains(">Se descuentan días corridos de su saldo 2026.</p>"));
        assert!(html.contains(">Pide 7 días corridos. Vuelve el lunes 4 de enero.</p>"));
        assert!(!open_tags(&html, r#"type="submit""#)[0].contains(" disabled"));

        // Dates without a person: still disabled.
        let html = render_for(None, ["vacaciones", "2026-12-28", "2027-01-03"]);
        assert!(open_tags(&html, r#"type="submit""#)[0].contains(" disabled"));
    }
}
