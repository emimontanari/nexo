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
//! and is decided like any other. Who holds `vacaciones.cargar_excepcion`
//! (an admin; a leader, when the company grants it), requesting for
//! someone else, may load a blocked request as RR.HH.'s exception, with a
//! reason ([`super::exception_view`]; S9 of
//! `odd/tasks/politicas-empresa.md`).

use leptos::prelude::*;

use super::absences::AreaOverlaps;
use super::absences::OverlapSummary;
use super::data::{LeaveBalance, MyBalances};
use super::exception_view::{exception_fields, ExceptionForm};
use super::format::{check_for, day_month, hours_summary, type_help};
use super::format::{request_summary, request_summary_in, type_option, type_option_in};
use super::period_estimate::{period_of_start, PeriodBalances};
use super::quota::{quota_ask, QuotaChecks};
use super::team::{CreateLeaveRequestFor, TeamBalances};
use super::warnings_view::rule_callouts;
use crate::leaves::hours::{UNIT_DAYS, UNIT_HOURS};
use crate::leaves::{CreateLeaveRequest, LeaveRequestInput};
use crate::ui::form::InputKind;
use crate::ui::{
    DateField, Drawer, DrawerFooter, DrawerSection, DrawerSubmit, SelectField, SelectOption,
    TextAreaField, TextField,
};

/// Id of the dialog (its title is `<id>-title`).
pub(super) const DRAWER_ID: &str = "vacaciones-solicitud";
/// Id of the "Solicitar por alguien" dialog.
pub(super) const BEHALF_DRAWER_ID: &str = "gestion-por-alguien";
/// Longest comment, as the artboard counts it and the server checks it.
const COMMENT_MAX: usize = crate::leaves::create::COMMENT_MAX;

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
    /// Total hours of an hours request, as typed (S2).
    pub hours: RwSignal<String>,
    pub comment: RwSignal<String>,
    /// The server's answer about the área's requests in the range.
    pub overlap: RwSignal<Option<OverlapSummary>>,
    /// RR.HH.'s exception (S9 of `odd/tasks/politicas-empresa.md`).
    pub exception: ExceptionForm,
}

impl RequestForm {
    pub fn new() -> Self {
        Self {
            person: RwSignal::new(String::new()),
            leave_type: RwSignal::new(String::new()),
            start: RwSignal::new(String::new()),
            end: RwSignal::new(String::new()),
            hours: RwSignal::new(String::new()),
            comment: RwSignal::new(String::new()),
            overlap: RwSignal::new(None),
            exception: ExceptionForm::new(),
        }
    }

    fn clear(self) {
        for field in [
            self.person,
            self.leave_type,
            self.start,
            self.end,
            self.hours,
            self.comment,
        ] {
            field.set(String::new());
        }
        self.exception.clear();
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
/// "Pide … Vuelve", "tu saldo", "su saldo" and "te quedan", "le quedan".
fn about_them(text: String, behalf: bool) -> String {
    if behalf {
        text.replace("Pedís", "Pide")
            .replace("Volvés", "Vuelve")
            .replace("tu saldo", "su saldo")
            .replace("te quedan", "le quedan")
    } else {
        text
    }
}

/// "2 personas de tu área ya pidieron días entre el 28/12 y el 3/1 (1
/// aprobada, 1 solicitada): Rita Ríos y Raúl Paz." ("de su área" on
/// someone's behalf); `None` when nobody else asked. The counts are
/// requests; no leave type is known or said (S6).
pub(super) fn overlap_text(summary: &OverlapSummary, behalf: bool) -> Option<String> {
    let people = summary.names.len();
    if people == 0 {
        return None;
    }
    let (who, asked) = if people == 1 {
        ("persona", "pidió")
    } else {
        ("personas", "pidieron")
    };
    let whose = if behalf { "su" } else { "tu" };
    let when = if summary.start == summary.end {
        format!("el {}", day_month(summary.start))
    } else {
        format!(
            "entre el {} y el {}",
            day_month(summary.start),
            day_month(summary.end)
        )
    };
    let count = |n: u32, one: &str, many: &str| {
        (n > 0).then(|| format!("{n} {}", if n == 1 { one } else { many }))
    };
    let states: Vec<String> = [
        count(summary.approved, "aprobada", "aprobadas"),
        count(summary.pending, "solicitada", "solicitadas"),
    ]
    .into_iter()
    .flatten()
    .collect();
    let names = match summary.names.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} y {last}", rest.join(", ")),
        None => String::new(),
    };
    Some(format!(
        "{people} {who} de {whose} área ya {asked} días {when} ({}): {names}.",
        states.join(", ")
    ))
}

/// An info (or error) box above the submit, as Humand's drawer shows them.
pub(super) fn callout(
    name: &'static str,
    danger: bool,
    title: Option<String>,
    text: String,
) -> AnyView {
    let (tone, colors) = if danger {
        ("danger", "bg-danger-subtle text-danger-fg")
    } else {
        ("info", "bg-info-subtle text-info-fg")
    };
    view! {
        <div
            data-callout=name
            data-tone=tone
            class=format!("rounded-control px-3 py-2 text-left text-sm {colors}")
        >
            {title.map(|title| view! { <p class="font-semibold">{title}</p> })}
            <p>{text}</p>
        </div>
    }
    .into_any()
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
    let (current, period_end) = (data.period, data.period_end);
    let rules = StoredValue::new(data.warning_rules);
    let behalf = team.is_some();
    // S9: whether the viewer may load RR.HH.'s exception
    // (`vacaciones.cargar_excepcion`), and their own legajo.
    let (excepts, own_legajo) = team.as_ref().map_or((false, None), |team| {
        (team.may_except, team.viewer_legajo.map(|id| id.to_string()))
    });
    // Kept by the page when it provides one, so a refresh never disposes it.
    let cache = use_context::<PeriodBalances>().unwrap_or_else(PeriodBalances::new);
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
    // The period of the chosen start when it is not the one in force (S1
    // of `odd/tasks/vacaciones-periodo-lct.md`): its balances are asked
    // once per (person, period, refresh); every type comes in the answer.
    let other = Memo::new(move |_| {
        let period = period_of_start(&form.start.get(), period_end).filter(|p| *p != current)?;
        let person = if behalf {
            form.person.get()
        } else {
            String::new()
        };
        (!behalf || !person.is_empty()).then(|| (person, period, refresh.get()))
    });
    Effect::new(move |_| {
        if let Some(key) = other.get() {
            cache.fetch(key);
        }
    });
    // What the estimate uses: the other period (named) and its balances
    // once answered, none meanwhile; otherwise the period in force's.
    let estimate = Memo::new(move |_| -> (Option<i32>, Option<Vec<LeaveBalance>>) {
        match other.get() {
            None => (None, Some(balances.get())),
            Some(key) => (Some(key.1), cache.for_key(&key).and_then(Result::ok)),
        }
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
    // The unit of the chosen type: an hours request also asks its hours.
    let unit = Memo::new(move |_| {
        let code = form.leave_type.get();
        balances.with(|all| {
            all.iter()
                .find(|b| b.code == code)
                .map(|b| b.unit.clone())
                .unwrap_or_else(|| UNIT_DAYS.to_owned())
        })
    });
    let state = Memo::new(move |_| {
        check_for(
            &form.leave_type.get(),
            &unit.get(),
            &form.hours.get(),
            &form.start.get(),
            &form.end.get(),
        )
    });

    // S7: who of the área already asked for these dates (informational,
    // never blocks). Asked once per (person, start, end); the answer is
    // shown only while it is about the dates on screen.
    let overlaps = ServerAction::<AreaOverlaps>::new();
    let asked = Memo::new(move |_| {
        let (start, end) = (form.start.get(), form.end.get());
        let person = if behalf {
            form.person.get()
        } else {
            String::new()
        };
        let ready =
            request_summary(None, &start, &end).is_some() && (!behalf || !person.is_empty());
        ready.then_some((person, start, end))
    });
    Effect::new(move |_| {
        if let Some((employee_id, start, end)) = asked.get() {
            overlaps.dispatch(AreaOverlaps {
                start,
                end,
                employee_id,
            });
        }
    });
    Effect::new(move |_| {
        if let Some(Ok(summary)) = overlaps.value().get() {
            form.overlap.set(Some(summary));
        }
    });
    // S6 of `odd/tasks/politicas-empresa.md`: the área quota of the same
    // (person, start, end), kept by the page; asked while the drawer is
    // open, again after reopening it, after a refresh or after a failed
    // request. Only a warning, for every type.
    let quota = use_context::<QuotaChecks>().unwrap_or_default();
    Effect::new(move |_| {
        quota.fetch(quota_ask(open.get(), asked.get(), refresh.get()));
    });
    let overlap_notice = move || {
        let (person, start, end) = asked.get()?;
        let summary = form.overlap.get()?;
        let day = |value: &str| chrono::NaiveDate::parse_from_str(value.trim(), "%Y-%m-%d").ok();
        let current = summary.person == person
            && Some(summary.start) == day(&start)
            && Some(summary.end) == day(&end);
        let text = overlap_text(&summary, behalf).filter(|_| current)?;
        Some(callout("solapamiento", false, None, text))
    };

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
    // S5: what a vacation request does not follow, from the rules sent
    // with the data (no round trip). A rule the company set to "impide
    // pedir" shows as an error and disables the submit (the server
    // refuses it anyway, `politicas-empresa` S3); the others only warn.
    let found = Memo::new(move |_| {
        if !valid() {
            return Vec::new();
        }
        let code = form.leave_type.get();
        // The type's own `deducts_balance`, as the approver's detail.
        let deducts = balances.with(|all| all.iter().any(|b| b.code == code && b.deducts_balance));
        let mut found =
            rules.with_value(|r| r.for_dates(&form.start.get(), &form.end.get(), deducts));
        found.extend(asked.get().and_then(|key| quota.for_key(&key)));
        found
    });
    let blocked = move || {
        rules.with_value(|r| found.with(|all| all.iter().any(|w| w.blocks(&r.advice.blocking))))
    };
    // S9: who holds the exception, requesting for someone else, may load a
    // blocked request as an exception, with its reason (the server decides
    // anyway).
    let offered = Memo::new(move |_| {
        excepts && blocked() && own_legajo.as_deref() != Some(form.person.get().as_str())
    });
    form.exception.follow(offered);
    // S4 of `licencias-referencia`: beyond a cap at "Impide pedir" the
    // server refuses it, so it is not sent (at "Avisa" it is).
    let over_cap = move || {
        valid()
            && estimate.with(|(_, shown)| {
                let code = form.leave_type.get();
                let (start, end) = (form.start.get(), form.end.get());
                shown
                    .as_ref()
                    .and_then(|all| all.iter().find(|b| b.code == code && b.cap_blocks))
                    .and_then(|b| {
                        if b.unit == UNIT_HOURS {
                            hours_summary(Some(b), &start, &end, &form.hours.get())
                        } else {
                            request_summary(Some(b), &start, &end)
                        }
                    })
                    .is_some_and(|summary| summary.over)
            })
    };
    let allowed = move || !over_cap() && (!blocked() || (offered.get() && form.exception.ready()));
    let submit = Callback::new(move |()| {
        if !valid() || !allowed() || pending.get_untracked() {
            return;
        }
        let comment = form.comment.get_untracked();
        let input = LeaveRequestInput {
            leave_type_code: form.leave_type.get_untracked(),
            start_date: form.start.get_untracked(),
            end_date: form.end.get_untracked(),
            reason: (!comment.trim().is_empty()).then_some(comment),
            hours: (unit.get_untracked() == UNIT_HOURS).then(|| form.hours.get_untracked()),
        };
        if behalf {
            create_for.dispatch(CreateLeaveRequestFor {
                employee_id: form.person.get_untracked(),
                input,
                exception_reason: (blocked() && offered.get_untracked())
                    .then(|| form.exception.reason.get_untracked()),
            });
        } else {
            create.dispatch(CreateLeaveRequest { input });
        }
    });
    let help = move || {
        let code = form.leave_type.get();
        let period = estimate.with(|(other, _)| other.unwrap_or(current));
        let text = balances.with(|all| type_help(all.iter().find(|b| b.code == code), period));
        about_them(text, behalf)
    };
    let type_select = move || {
        // Archived types keep their card but are not offered (S3).
        let options = estimate.with(|(other, shown)| {
            balances.with(|all| {
                all.iter()
                    .filter(|b| !b.archived)
                    .map(|b| {
                        let label = match (other, shown) {
                            (None, _) => type_option(b),
                            (Some(period), Some(list)) => {
                                list.iter().find(|x| x.code == b.code).map_or_else(
                                    || b.name.clone(),
                                    |x| type_option_in(x, Some(*period)),
                                )
                            }
                            (Some(_), None) => b.name.clone(),
                        };
                        SelectOption::new(b.code.clone(), label)
                    })
                    .collect::<Vec<_>>()
            })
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
    // S8: who decides it, said before sending (a substitute in force
    // included, "hasta el d/m").
    let approver = StoredValue::new(data.approver.clone());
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
    let warnings = move || rules.with_value(|r| rule_callouts(&r.advice, found.get()));
    let start_error = Signal::derive(move || state.get().start_error);
    let end_error = Signal::derive(move || state.get().end_error);
    let sendable = Signal::derive(move || valid() && allowed() && !pending.get());
    // Valid: the request in an info box (an error box over the balance);
    // otherwise what is missing.
    let summary = move || {
        let current = valid()
            .then(|| {
                let code = form.leave_type.get();
                let (start, end) = (form.start.get(), form.end.get());
                estimate.with(|(other, shown)| {
                    let balance = shown
                        .as_ref()
                        .and_then(|all| all.iter().find(|b| b.code == code));
                    if balance.is_some_and(|b| b.unit == UNIT_HOURS) {
                        hours_summary(balance, &start, &end, &form.hours.get())
                    } else {
                        request_summary_in(balance, &start, &end, *other)
                    }
                })
            })
            .flatten();
        match current {
            Some(summary) => callout(
                "resumen",
                summary.over,
                Some(about_them(summary.title, behalf)),
                about_them(summary.detail, behalf),
            ),
            None => view! {
                <p class="text-center text-sm text-ink-muted">
                    {about_them(state.get().note, behalf)}
                </p>
            }
            .into_any(),
        }
    };

    view! {
        <Drawer open=open on_close=close title=title id=id on_submit=submit>
            {person_block}
            <DrawerSection title="¿Qué vas a pedir?" id="vac-tipo">
                {type_select}
                <p class="text-sm text-ink-muted" aria-live="polite">{help}</p>
            </DrawerSection>
            {move || {
                (unit.get() == UNIT_HOURS).then(|| {
                    let error = Signal::derive(move || state.get().hours_error);
                    view! {
                        <DrawerSection title="¿Cuántas horas?" id="vac-horas">
                            <TextField
                                label="¿Cuántas horas?"
                                hide_label=true
                                value=form.hours
                                kind=InputKind::Number
                                required=true
                                help="Las horas que pedís en total, de 1 a 999."
                                error=error
                                id="vac-horas-campo"
                            />
                        </DrawerSection>
                    }
                })
            }}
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
                    <div aria-live="polite" class="flex flex-col gap-2">{summary}</div>
                    {move || approver.get_value().map(|who| view! {
                        <p data-vacaciones="aprobador" class="text-center text-sm text-ink-muted">
                            "Lo aprueba " <span class="font-semibold text-ink">{who}</span>
                        </p>
                    })}
                    <div data-vacaciones="solapamiento" aria-live="polite">{overlap_notice}</div>
                    <div data-vacaciones="avisos" aria-live="polite" class="empty:hidden">
                        {warnings}
                    </div>
                    {move || offered.get().then(|| exception_fields(form.exception))}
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
    use super::super::absences::OverlapSummary;
    use super::super::data::LeaveBalance;
    use super::*;
    use crate::test_support::{attr, has_class, nesting_violations, open_tags};
    use chrono::NaiveDate;

    fn data() -> MyBalances {
        let balance = |code: &str, name: &str, deducts: bool| LeaveBalance {
            unit: "days".to_owned(),
            used_minutes: 0,
            pending_minutes: 0,
            bank_minutes: None,
            cap: None,
            cap_blocks: false,
            policy_description: None,
            code: code.into(),
            name: name.into(),
            icon: "calendar-days".into(),
            archived: false,
            deducts_balance: deducts,
            base_days: 15,
            carried_days: 0,
            total_days: 15,
            remaining_days: deducts.then_some(9),
            carried_left_days: 0,
            carried_older: false,
            used_days: 3,
            pending_days: 0,
        };
        MyBalances {
            hours_bank: None,
            period: 2026,
            period_end: NaiveDate::from_ymd_opt(2027, 9, 30).unwrap(),
            period_start: None,
            projected: None,
            balances: vec![
                balance("vacaciones", "Vacaciones", true),
                balance("enfermedad", "Enfermedad", false),
            ],
            warning_rules: crate::leaves::warnings::WarningRules {
                advice: crate::leaves::policy::LeavePolicy::default().advice,
                today: NaiveDate::from_ymd_opt(2026, 10, 1).unwrap(),
                blocked: Vec::new(),
            },
            approver: None,
        }
    }

    /// The drawer, open, with the fields set to `values`.
    fn render(values: [&'static str; 4]) -> String {
        render_with(values, None)
    }

    /// The drawer, open, with the fields set to `values` and the approver
    /// the server sent (S8 of `odd/tasks/vacaciones-cierre.md`).
    fn render_approver(values: [&'static str; 4], approver: Option<&'static str>) -> String {
        Owner::new().with(move || {
            let form = RequestForm::new();
            for (field, value) in [form.leave_type, form.start, form.end, form.comment]
                .into_iter()
                .zip(values)
            {
                field.set(value.to_owned());
            }
            let mut data = data();
            data.approver = approver.map(str::to_owned);
            let open = RwSignal::new(true);
            let refresh = RwSignal::new(0);
            view! { <RequestDrawer open data refresh form/> }
                .into_view()
                .to_html()
        })
    }

    #[test]
    fn the_drawer_says_who_approves_it() {
        let html = render_approver(
            ["vacaciones", "2026-12-28", "2026-12-30", ""],
            Some("Otto Prueba (hasta el 5/1)"),
        );
        assert_eq!(nesting_violations(&html), Vec::<String>::new());
        let line = open_tags(&html, r#"data-vacaciones="aprobador""#);
        assert_eq!(line.len(), 1, "{html}");
        let at = html.find(line[0]).unwrap();
        assert!(html[at..].contains("Lo aprueba "), "{html}");
        assert!(html[at..].contains("Otto Prueba (hasta el 5/1)"), "{html}");
        // Without one (a request on someone's behalf) the line is absent.
        let html = render_approver(["vacaciones", "2026-12-28", "2026-12-30", ""], None);
        assert!(!html.contains("Lo aprueba "), "{html}");
    }

    /// The drawer, open, with the fields set to `values` and the área
    /// overlaps the server answered.
    fn render_with(values: [&'static str; 4], overlap: Option<OverlapSummary>) -> String {
        Owner::new().with(move || {
            let form = RequestForm::new();
            for (field, value) in [form.leave_type, form.start, form.end, form.comment]
                .into_iter()
                .zip(values)
            {
                field.set(value.to_owned());
            }
            form.overlap.set(overlap);
            let open = RwSignal::new(true);
            let refresh = RwSignal::new(0);
            view! { <RequestDrawer open data=data() refresh form/> }
                .into_view()
                .to_html()
        })
    }

    #[test]
    fn an_hours_type_asks_its_hours_and_shows_the_bank() {
        let render = |hours: &str| {
            Owner::new().with(move || {
                let mut data = data();
                data.balances.push(LeaveBalance {
                    code: "bolsa_horas".into(),
                    name: "Bolsa de horas".into(),
                    icon: "clock".into(),
                    archived: false,
                    deducts_balance: false,
                    unit: "hours".into(),
                    used_minutes: 0,
                    pending_minutes: 0,
                    bank_minutes: Some(6 * 60),
                    cap: None,
                    cap_blocks: false,
                    policy_description: None,
                    base_days: 0,
                    carried_days: 0,
                    total_days: 0,
                    remaining_days: None,
                    carried_left_days: 0,
                    carried_older: false,
                    used_days: 0,
                    pending_days: 0,
                });
                let form = RequestForm::new();
                form.leave_type.set("bolsa_horas".into());
                form.start.set("2026-12-28".into());
                form.end.set("2026-12-28".into());
                form.hours.set(hours.to_owned());
                let (open, refresh) = (RwSignal::new(true), RwSignal::new(0));
                view! { <RequestDrawer open data refresh form/> }
                    .into_view()
                    .to_html()
            })
        };
        // Without its hours the request cannot be sent.
        let html = render("");
        assert_eq!(nesting_violations(&html), Vec::<String>::new());
        assert!(html.contains(">¿Cuántas horas?</h3>"), "{html}");
        assert!(html.contains(r#"id="vac-horas-campo""#), "{html}");
        assert!(html.contains("Bolsa de horas · 6 h disponibles"), "{html}");
        assert!(open_tags(&html, r#"type="submit""#)[0].contains(" disabled"));
        // With them, it can, and the summary reads in hours.
        let html = render("6");
        assert!(!open_tags(&html, r#"type="submit""#)[0].contains(" disabled"));
        assert!(html.contains("Estás pidiendo 6 h el 28/12"), "{html}");
        assert!(html.contains("Te quedarán 0 h en la bolsa"), "{html}");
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
            html.contains(">Se descuentan días corridos de tu saldo del período 2026.</p>"),
            "{html}"
        );
    }

    #[test]
    fn valid_form_enables_the_submit() {
        let html = render(["enfermedad", "2026-12-28", "2027-01-03", ""]);

        let submit = open_tags(&html, r#"type="submit""#)[0];
        assert!(!submit.contains(" disabled"), "{submit}");
        assert!(has_class(submit, "bg-brand-600"), "{submit}");
        // The summary callout above the submit, as an info box.
        let callout = open_tags(&html, r#"data-callout="resumen""#)[0];
        assert_eq!(attr(callout, "data-tone"), Some("info"), "{callout}");
        assert!(has_class(callout, "bg-info-subtle"), "{callout}");
        assert!(
            html.contains(">Estás solicitando 7 días corridos</p>"),
            "{html}"
        );
        assert!(html.contains(">Volvés el lunes 4 de enero.</p>"), "{html}");
        assert!(!html.contains("Pedís"), "{html}");
        let footer_order = [
            html.find(r#"data-callout="resumen""#).unwrap(),
            html.find(r#"data-vacaciones="solapamiento""#).unwrap(),
            html.find(r#"type="submit""#).unwrap(),
        ];
        assert!(footer_order.is_sorted(), "callouts above the submit");
        assert!(
            html.contains(">No descuenta de tu saldo anual.</p>"),
            "{html}"
        );
    }

    fn summary(names: &[&str], approved: u32, pending: u32) -> OverlapSummary {
        let day = |y, m, d| chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap();
        OverlapSummary {
            start: day(2026, 12, 28),
            end: day(2027, 1, 3),
            person: String::new(),
            names: names.iter().map(|n| (*n).to_owned()).collect(),
            approved,
            pending,
        }
    }

    #[test]
    fn overlap_text_counts_people_and_states() {
        assert_eq!(
            overlap_text(&summary(&["Rita Ríos", "Raúl Paz"], 1, 1), false).as_deref(),
            Some(
                "2 personas de tu área ya pidieron días entre el 28/12 y el 3/1 \
                 (1 aprobada, 1 solicitada): Rita Ríos y Raúl Paz."
            )
        );
        let mut one_day = summary(&["Rita Ríos"], 0, 2);
        one_day.end = one_day.start;
        assert_eq!(
            overlap_text(&one_day, false).as_deref(),
            Some("1 persona de tu área ya pidió días el 28/12 (2 solicitadas): Rita Ríos.")
        );
        assert_eq!(
            overlap_text(&summary(&["Ana", "Bea", "Ciro"], 3, 0), true).as_deref(),
            Some(
                "3 personas de su área ya pidieron días entre el 28/12 y el 3/1 \
                 (3 aprobadas): Ana, Bea y Ciro."
            )
        );
        assert_eq!(overlap_text(&summary(&[], 0, 0), false), None);
    }

    #[test]
    fn drawer_shows_the_area_notice_for_the_chosen_dates() {
        let values = ["vacaciones", "2026-12-28", "2027-01-03", ""];
        let html = render_with(values, Some(summary(&["Rita Ríos", "Raúl Paz"], 1, 1)));

        assert_eq!(nesting_violations(&html), Vec::<String>::new());
        let region = open_tags(&html, r#"data-vacaciones="solapamiento""#)[0];
        assert_eq!(attr(region, "aria-live"), Some("polite"), "{region}");
        let notice = open_tags(&html, r#"data-callout="solapamiento""#)[0];
        assert!(has_class(notice, "bg-info-subtle"), "{notice}");
        assert!(
            html.contains(
                "2 personas de tu área ya pidieron días entre el 28/12 y el 3/1 \
                 (1 aprobada, 1 solicitada): Rita Ríos y Raúl Paz.</p>"
            ),
            "{html}"
        );
        // Informational: sending stays enabled.
        assert!(!open_tags(&html, r#"type="submit""#)[0].contains(" disabled"));

        // An answer about other dates (the user changed them) is not shown.
        let html = render_with(
            ["vacaciones", "2026-12-29", "2027-01-03", ""],
            Some(summary(&["Rita Ríos"], 1, 0)),
        );
        assert!(open_tags(&html, r#"data-callout="solapamiento""#).is_empty());
        assert_eq!(
            open_tags(&html, r#"data-vacaciones="solapamiento""#).len(),
            1
        );
        // Nobody else: no notice.
        let html = render_with(values, Some(summary(&[], 0, 0)));
        assert!(open_tags(&html, r#"data-callout="solapamiento""#).is_empty());
    }

    #[test]
    fn over_the_balance_shows_an_error_callout_but_can_be_sent() {
        let html = render(["vacaciones", "2026-12-01", "2026-12-20", ""]);

        let callout = open_tags(&html, r#"data-callout="resumen""#)[0];
        assert_eq!(attr(callout, "data-tone"), Some("danger"), "{callout}");
        assert!(has_class(callout, "bg-danger-subtle"), "{callout}");
        assert!(
            html.contains(">Estás solicitando 20 días corridos</p>"),
            "{html}"
        );
        assert!(
            html.contains(
                ">Supera tu saldo disponible de 9 días · Volvés el lunes 21 de diciembre.</p>"
            ),
            "{html}"
        );
        assert!(!open_tags(&html, r#"type="submit""#)[0].contains(" disabled"));
    }

    /// S4 of `odd/tasks/licencias-referencia.md`: beyond a cap at "Impide
    /// pedir" the drawer says it and does not send; at "Avisa" it says it
    /// and sends.
    #[test]
    fn beyond_a_blocking_cap_the_drawer_does_not_send() {
        let render_capped = |blocks: bool| {
            Owner::new().with(move || {
                let form = RequestForm::new();
                form.leave_type.set("estudio".into());
                form.start.set("2026-12-01".into());
                form.end.set("2026-12-05".into());
                let mut data = data();
                data.balances.push(LeaveBalance {
                    code: "estudio".into(),
                    name: "Días de estudio".into(),
                    deducts_balance: false,
                    cap: Some(9),
                    cap_blocks: blocks,
                    remaining_days: Some(4),
                    ..data.balances[1].clone()
                });
                let open = RwSignal::new(true);
                let refresh = RwSignal::new(0);
                view! { <RequestDrawer open data refresh form/> }
                    .into_view()
                    .to_html()
            })
        };
        let html = render_capped(true);
        let callout = open_tags(&html, r#"data-callout="resumen""#)[0];
        assert_eq!(attr(callout, "data-tone"), Some("danger"), "{callout}");
        assert!(
            html.contains("Supera el tope de Días de estudio: te quedan 4 días"),
            "{html}"
        );
        assert!(open_tags(&html, r#"type="submit""#)[0].contains(" disabled"));
        let html = render_capped(false);
        assert!(!open_tags(&html, r#"type="submit""#)[0].contains(" disabled"));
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
                unit: "days".to_owned(),
                used_minutes: 0,
                pending_minutes: 0,
                bank_minutes: None,
                cap: None,
                cap_blocks: false,
                policy_description: None,
                code: "vacaciones".into(),
                name: "Vacaciones".into(),
                icon: "tree-palm".into(),
                archived: false,
                deducts_balance: true,
                base_days: 15,
                carried_days: 0,
                total_days: 15,
                remaining_days: Some(available),
                carried_left_days: 0,
                carried_older: false,
                used_days: 15 - available,
                pending_days: 0,
            }],
        };
        TeamBalances {
            period: 2026,
            period_end: NaiveDate::from_ymd_opt(2027, 9, 30).unwrap(),
            members: vec![member("Rita Ríos", 4), member("Raúl Paz", 11)],
            warning_rules: crate::leaves::warnings::WarningRules {
                advice: crate::leaves::policy::LeavePolicy::default().advice,
                today: NaiveDate::from_ymd_opt(2026, 10, 1).unwrap(),
                blocked: Vec::new(),
            },
            may_except: false,
            viewer_legajo: None,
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
                hours_bank: None,
                period: 2026,
                period_end: NaiveDate::from_ymd_opt(2027, 9, 30).unwrap(),
                period_start: None,
                projected: None,
                balances: Vec::new(),
                warning_rules: crate::leaves::warnings::WarningRules {
                    advice: crate::leaves::policy::LeavePolicy::default().advice,
                    today: NaiveDate::from_ymd_opt(2026, 10, 1).unwrap(),
                    blocked: Vec::new(),
                },
                approver: None,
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
        assert!(html.contains(">Se descuentan días corridos de su saldo del período 2026.</p>"));
        assert!(
            html.contains(">El saldo restante será de 4 días · Vuelve el lunes 4 de enero.</p>")
        );
        assert!(!open_tags(&html, r#"type="submit""#)[0].contains(" disabled"));

        // Dates without a person: still disabled.
        let html = render_for(None, ["vacaciones", "2026-12-28", "2027-01-03"]);
        assert!(open_tags(&html, r#"type="submit""#)[0].contains(" disabled"));
    }

    #[test]
    fn archived_types_are_not_offered_for_oneself_or_someone_else() {
        // Own request: the archived card's type is not an option.
        let html = Owner::new().with(|| {
            let mut data = data();
            data.balances[1].archived = true;
            let (open, refresh) = (RwSignal::new(true), RwSignal::new(0));
            view! { <RequestDrawer open data refresh/> }
                .into_view()
                .to_html()
        });
        assert!(html.contains(r#"<option value="vacaciones">"#), "{html}");
        assert!(!html.contains(r#"value="enfermedad""#), "{html}");

        // On someone's behalf: their archived balances are not options.
        let html = Owner::new().with(|| {
            let mut team = team();
            team.members[0].balances[0].archived = true;
            let form = RequestForm::new();
            form.person.set(team.members[0].id.to_string());
            let (open, refresh) = (RwSignal::new(true), RwSignal::new(0));
            let data = MyBalances {
                hours_bank: None,
                period: 2026,
                period_end: NaiveDate::from_ymd_opt(2027, 9, 30).unwrap(),
                period_start: None,
                projected: None,
                balances: Vec::new(),
                warning_rules: crate::leaves::warnings::WarningRules {
                    advice: crate::leaves::policy::LeavePolicy::default().advice,
                    today: NaiveDate::from_ymd_opt(2026, 10, 1).unwrap(),
                    blocked: Vec::new(),
                },
                approver: None,
            };
            view! { <RequestDrawer open data refresh form team/> }
                .into_view()
                .to_html()
        });
        assert!(!html.contains(r#"value="vacaciones""#), "{html}");
    }
}
