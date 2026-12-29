//! The create-user wizard of `/admin/usuarios` (S3 of
//! `odd/tasks/usuarios-roles-ajustes.md`, T10c), after
//! `design/usuarios-roles-ajustes/02-crear-usuario.html` and built with
//! [`crate::ui`]: a full-screen view over the list with its four steps
//! ([`WizardStep`]: the required data with the e-mail as the user and the
//! password, with "Copiar para compartir"; general; work; review with
//! "Editar datos" per section). "Crear usuario" works from the first step
//! once the required data is there; it goes through
//! [`super::new_user::create_user`].
//!
//! The URL holds that the wizard is open and its step
//! (`?alta=usuario&paso=…`, beside the list's own filters), so Back and
//! Forward move between steps; nothing typed is ever in it. What is typed
//! lives in the wizard ([`Draft`]), created when it opens and dropped when
//! it closes: moving between steps keeps it. Closing with something
//! typed asks first ("¿Salir sin crear el usuario?"), like the roles
//! editor; leaving with the browser's Back drops it without asking (the
//! app does not intercept the browser's history, L26).

use chrono::NaiveDate;
use leptos::either::{Either, EitherOf3, EitherOf4};
use leptos::prelude::*;
use leptos_router::hooks::{use_navigate, use_query_map};
use leptos_router::params::ParamsMap;
use leptos_router::NavigateOptions;

use super::access_page::AccessUi;
use super::new_user::{create_user, is_already_registered, NewUser};
use super::users::UsersQuery;
use super::{
    employee_form, EmployeeFormData, AREA_NOT_CHOSEN, BIRTH_DATE_INVALID, DUPLICATE_EMAIL,
    EMAIL_INVALID, HIRE_DATE_INVALID, MANAGER_NOT_CHOSEN, NAMES_REQUIRED,
};
use crate::attendance::clock::refusal_text;
use crate::auth::access::{min_password_help, TOO_SHORT};
use crate::settings::catalog::POSITION_NOT_CHOSEN;
use crate::ui::drawer::{
    escape_closes, focus_heading, focus_step_heading, give_focus_back, EscapeLayer,
};
use crate::ui::{
    copy_text, Button, ButtonSize, ButtonVariant, DateField, Dialog, DialogFooter, FullScreenLayer,
    Icon, IconButton, IconName, InputKind, PasswordField, SelectField, SelectOption, Skeleton,
    SkeletonKind, Stepper, TextField,
};

/// The key of the URL that opens the wizard, and its value.
pub const WIZARD_KEY: &str = "alta";
pub const WIZARD_VALUE: &str = "usuario";
/// The key of the URL with the step.
pub const STEP_KEY: &str = "paso";

/// The four steps, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WizardStep {
    /// Información obligatoria.
    Required,
    /// Información general.
    General,
    /// Trabajo.
    Work,
    /// Revisión.
    Review,
}

impl WizardStep {
    pub const ALL: [WizardStep; 4] = [
        WizardStep::Required,
        WizardStep::General,
        WizardStep::Work,
        WizardStep::Review,
    ];

    /// Its name in the stepper.
    pub const fn title(self) -> &'static str {
        match self {
            WizardStep::Required => "Información obligatoria",
            WizardStep::General => "Información general",
            WizardStep::Work => "Trabajo",
            WizardStep::Review => "Revisión",
        }
    }

    /// Its value in the URL.
    pub const fn slug(self) -> &'static str {
        match self {
            WizardStep::Required => "obligatoria",
            WizardStep::General => "general",
            WizardStep::Work => "trabajo",
            WizardStep::Review => "revision",
        }
    }

    /// The step of the URL's value (the first one when absent or unknown).
    pub fn from_slug(slug: Option<&str>) -> Self {
        Self::ALL
            .into_iter()
            .find(|step| Some(step.slug()) == slug)
            .unwrap_or(WizardStep::Required)
    }

    fn index(self) -> usize {
        self as usize
    }

    fn next(self) -> Option<Self> {
        Self::ALL.get(self.index() + 1).copied()
    }

    fn back(self) -> Option<Self> {
        self.index().checked_sub(1).map(|at| Self::ALL[at])
    }
}

/// The wizard at `step`, over the list as the URL `params` has it.
pub fn wizard_href(params: &ParamsMap, step: WizardStep) -> String {
    let base = list_href(params);
    let sep = if base.contains('?') { '&' } else { '?' };
    format!(
        "{base}{sep}{WIZARD_KEY}={WIZARD_VALUE}&{STEP_KEY}={}",
        step.slug()
    )
}

/// The list as the URL `params` has it, without the wizard.
pub fn list_href(params: &ParamsMap) -> String {
    UsersQuery::from_params(params).href()
}

/// Which field a refusal is shown under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WizardField {
    /// Above the step.
    General,
    Email,
    Password,
    Birth,
    Hire,
    Position,
    Area,
    Manager,
}

/// The step and the field of a known refusal of the creation; `None` for
/// any other (shown above the step on screen).
pub fn refusal_place(text: &str) -> Option<(WizardStep, WizardField)> {
    use WizardField as F;
    use WizardStep as S;
    let place = match text {
        _ if text == NAMES_REQUIRED => (S::Required, F::General),
        _ if text == EMAIL_INVALID || text == DUPLICATE_EMAIL || is_already_registered(text) => {
            (S::Required, F::Email)
        }
        _ if text == TOO_SHORT => (S::Required, F::Password),
        _ if text == BIRTH_DATE_INVALID => (S::General, F::Birth),
        _ if text == HIRE_DATE_INVALID => (S::General, F::Hire),
        _ if text == POSITION_NOT_CHOSEN => (S::Work, F::Position),
        _ if text == AREA_NOT_CHOSEN => (S::Work, F::Area),
        _ if text == MANAGER_NOT_CHOSEN => (S::Work, F::Manager),
        _ => return None,
    };
    Some(place)
}

/// How complete the profile is: the share of its ten fields that are
/// loaded, and what the optional ones that are not say.
pub fn profile_status(user: &NewUser) -> (u8, String) {
    let loaded = |value: &str| !value.trim().is_empty();
    let fields = [
        &user.first_name,
        &user.last_name,
        &user.email,
        &user.password,
        &user.birth_date,
        &user.hire_date,
        &user.phone,
        &user.position_id,
        &user.department_id,
        &user.manager_id,
    ];
    let filled = fields.iter().filter(|value| loaded(value)).count();
    // (what is missing, whether it is feminine)
    let missing: Vec<(&str, bool)> = [
        (&user.birth_date, "la fecha de nacimiento", true),
        (&user.phone, "el celular", false),
        (&user.position_id, "el puesto", false),
        (&user.department_id, "el área", true),
        (&user.manager_id, "el jefe directo", false),
    ]
    .into_iter()
    .filter(|(value, ..)| !loaded(value))
    .map(|(_, name, feminine)| (name, feminine))
    .collect();
    let percent = (filled * 100 / fields.len()) as u8;
    let text = match missing.as_slice() {
        [] => "El perfil está completo.".to_owned(),
        [(name, feminine)] => format!(
            "Falta {name}. Podés completarl{} después desde su perfil.",
            if *feminine { "a" } else { "o" }
        ),
        [first @ .., (last, _)] => {
            let names: Vec<&str> = first.iter().map(|(name, _)| *name).collect();
            format!(
                "Faltan {} y {last}. Podés completarlos después desde su perfil.",
                names.join(", ")
            )
        }
    };
    (percent, text)
}

/// What "¿Salir sin crear el usuario?" says.
pub fn leave_text(first: &str, last: &str) -> String {
    let name = format!("{} {}", first.trim(), last.trim());
    let name = name.trim();
    if name.is_empty() {
        "Se pierden los datos que cargaste. El usuario no se crea.".to_owned()
    } else {
        format!("Se pierden los datos que cargaste de {name}. El usuario no se crea.")
    }
}

/// A person who may be the new user's direct manager.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manager {
    pub id: String,
    pub name: String,
    pub first_name: String,
}

/// The options of the work step: the company's positions, áreas and
/// active people.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkOptions {
    pub positions: Vec<SelectOption>,
    pub areas: Vec<SelectOption>,
    pub managers: Vec<Manager>,
}

impl WorkOptions {
    /// The options of the legajo form's data.
    pub fn of(data: &EmployeeFormData) -> Self {
        Self {
            positions: data
                .positions
                .iter()
                .map(|position| SelectOption::new(position.id.to_string(), position.name.clone()))
                .collect(),
            areas: data
                .departments
                .iter()
                .map(|area| SelectOption::new(area.id.to_string(), area.name.clone()))
                .collect(),
            managers: data
                .managers
                .iter()
                .filter(|person| person.status == "active")
                .map(|person| Manager {
                    id: person.id.to_string(),
                    name: format!("{} {}", person.first_name, person.last_name),
                    first_name: person.first_name.clone(),
                })
                .collect(),
        }
    }

    fn position(&self, id: &str) -> Option<String> {
        label_of(&self.positions, id)
    }

    fn area(&self, id: &str) -> Option<String> {
        label_of(&self.areas, id)
    }

    fn manager(&self, id: &str) -> Option<&Manager> {
        self.managers.iter().find(|manager| manager.id == id)
    }
}

fn label_of(options: &[SelectOption], id: &str) -> Option<String> {
    options
        .iter()
        .find(|option| option.value == id)
        .map(|option| option.label.clone())
}

/// What is typed in the wizard: created when it opens, dropped when it
/// closes. The password is here and nowhere else.
#[derive(Clone, Copy)]
pub struct Draft {
    today: NaiveDate,
    pub first: RwSignal<String>,
    pub last: RwSignal<String>,
    pub email: RwSignal<String>,
    pub password: RwSignal<String>,
    /// The password is shown as text.
    pub shown: RwSignal<bool>,
    /// The last copy of the password: whether it worked, and what it
    /// copied (a changed password is not "Copiada").
    pub copied: RwSignal<Option<(bool, String)>>,
    pub birth: RwSignal<String>,
    /// `AAAA-MM-DD`; today's until it is changed.
    pub hire: RwSignal<String>,
    pub phone: RwSignal<String>,
    pub position: RwSignal<String>,
    pub area: RwSignal<String>,
    pub manager: RwSignal<String>,
}

impl Draft {
    /// An empty one, hired `today` (the company's day).
    pub fn new(today: NaiveDate) -> Self {
        let empty = || RwSignal::new(String::new());
        Self {
            today,
            first: empty(),
            last: empty(),
            email: empty(),
            password: empty(),
            shown: RwSignal::new(false),
            copied: RwSignal::new(None),
            birth: empty(),
            hire: RwSignal::new(today.format("%Y-%m-%d").to_string()),
            phone: empty(),
            position: empty(),
            area: empty(),
            manager: empty(),
        }
    }

    /// What is sent.
    pub fn user(self) -> NewUser {
        self.read(|field| field.get_untracked())
    }

    /// The same, tracked: what follows the typing (the review).
    pub fn user_tracked(self) -> NewUser {
        self.read(|field| field.get())
    }

    /// The one mapping of the draft to what is sent, each field read with
    /// `get`.
    fn read(self, get: impl Fn(RwSignal<String>) -> String) -> NewUser {
        NewUser {
            first_name: get(self.first),
            last_name: get(self.last),
            email: get(self.email),
            password: get(self.password),
            birth_date: get(self.birth),
            hire_date: get(self.hire),
            phone: get(self.phone),
            position_id: get(self.position),
            department_id: get(self.area),
            manager_id: get(self.manager),
        }
    }

    /// Whether the fields with `*` are loaded (tracked: the footer follows
    /// it).
    pub fn required_ok(self) -> bool {
        [self.first, self.last, self.email, self.password]
            .iter()
            .all(|field| field.with(|value| !value.trim().is_empty()))
    }

    /// Whether something was typed: closing then asks first.
    pub fn dirty(self) -> bool {
        let typed = [
            self.first,
            self.last,
            self.email,
            self.password,
            self.birth,
            self.phone,
            self.position,
            self.area,
            self.manager,
        ]
        .iter()
        .any(|field| field.with_untracked(|value| !value.trim().is_empty()));
        typed || self.hire.get_untracked() != self.today.format("%Y-%m-%d").to_string()
    }
}

/// What the page of the users reads for the wizard: the legajo form's
/// options (`None` while it is closed). The page creates it before the users
/// list, as [`super::profile_page::ProfileData`] and for the same reason: a
/// resource created after the list's transition gets another id in the
/// browser than on the server, and a full load of the wizard does not
/// hydrate.
#[derive(Clone, Copy)]
pub struct WizardData(Resource<Option<Result<EmployeeFormData, ServerFnError>>>);

impl WizardData {
    /// The options, read each time the wizard opens.
    pub fn new(open: Memo<bool>) -> Self {
        Self(Resource::new(
            move || open.get(),
            |open| async move {
                if open {
                    Some(employee_form(None).await)
                } else {
                    None
                }
            },
        ))
    }
}

/// The wizard: the legajo form's options, then the view.
#[component]
pub fn NewUserWizard(access: AccessUi, data: WizardData) -> impl IntoView {
    // To "Nuevo usuario", which opened it.
    give_focus_back("#usuarios-nuevo-trigger".to_owned());
    let query = use_query_map();
    let navigate = use_navigate();
    let close = Callback::new(move |()| {
        navigate(&list_href(&query.get_untracked()), Default::default());
    });
    // Until the steps are there, nothing is typed: Escape just closes.
    let escape = escape_closes("[data-usuarios='alta']", close);
    let loading = move || {
        view! {
            <WizardHeader on_close=close/>
            <div class="px-6 py-8">
                <Skeleton kind=SkeletonKind::Card label="Cargando el alta de usuario…"/>
            </div>
        }
    };
    view! {
        <FullScreenLayer labelledby="alta-titulo" attr:data-usuarios="alta">
            <Suspense fallback=loading>
                {move || Suspend::new(async move {
                    match data.0.await {
                        Some(Ok(data)) => {
                            let draft = Draft::new(data.today);
                            EitherOf3::A(view! { <WizardView data draft access escape/> })
                        }
                        // Still the answer from before it opened.
                        None => EitherOf3::C(loading()),
                        Some(Err(err)) => EitherOf3::B(view! {
                            <WizardHeader on_close=close/>
                            <p role="alert" class="m-6 rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                                {refusal_text(&err)}
                            </p>
                        }),
                    }
                })}
            </Suspense>
        </FullScreenLayer>
    }
}

/// "Alta de usuario", which has the focus when the wizard arrives, and its
/// close button.
#[component]
fn WizardHeader(on_close: Callback<()>) -> impl IntoView {
    focus_heading("alta-titulo");
    view! {
        <header class="flex shrink-0 items-center justify-between gap-3 border-b border-line bg-surface px-6 py-4">
            <h1
                id="alta-titulo"
                tabindex="-1"
                class="text-xl font-semibold text-ink outline-none"
            >
                "Alta de usuario"
            </h1>
            <IconButton
                icon=IconName::X
                label="Cerrar el alta de usuario"
                variant=ButtonVariant::Text
                on:click=move |_| on_close.run(())
            />
        </header>
    }
}

/// The steps over what is typed.
#[component]
fn WizardView(
    data: EmployeeFormData,
    draft: Draft,
    access: AccessUi,
    /// Escape in the wizard, which asks first from here on.
    escape: EscapeLayer,
) -> impl IntoView {
    let query = use_query_map();
    let navigate = use_navigate();
    let step = Memo::new(move |_| query.with(|q| WizardStep::from_slug(q.get_str(STEP_KEY))));
    focus_step_heading(STEP_HEADING, step);
    let options = StoredValue::new(WorkOptions::of(&data));
    let flow = CreateFlow::new();
    let (refusal, busy) = (flow.refusal, flow.busy);
    let asking = RwSignal::new(false);
    let go = {
        let navigate = navigate.clone();
        Callback::new(move |to: WizardStep| {
            navigate(
                &wizard_href(&query.get_untracked(), to),
                NavigateOptions {
                    scroll: false,
                    ..Default::default()
                },
            );
        })
    };
    let close = Callback::new(move |()| {
        navigate(&list_href(&query.get_untracked()), Default::default());
    });
    let leave = Callback::new(move |()| {
        if draft.dirty() {
            asking.set(true);
        } else {
            close.run(());
        }
    });
    escape.answers(leave);
    let create = Callback::new(move |()| {
        let Some(user) = flow.begin(draft) else {
            return;
        };
        leptos::task::spawn_local(async move {
            match flow.answered(access, create_user(user).await) {
                CreateOutcome::Close => close.run(()),
                CreateOutcome::GoTo(to) => go.run(to),
                CreateOutcome::Stay | CreateOutcome::Gone => {}
            }
        });
    });
    let error = Signal::derive(move || refusal.get());
    let general = move || {
        refusal.with(|refusal| match refusal {
            Some((WizardField::General, text)) => Some(view! {
                <p role="alert" class="rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                    {text.clone()}
                </p>
            }),
            _ => None,
        })
    };
    let body = move || match step.get() {
        WizardStep::Required => EitherOf4::A(view! { <RequiredStep draft error/> }),
        WizardStep::General => EitherOf4::B(view! { <GeneralStep draft error/> }),
        WizardStep::Work => EitherOf4::C(view! {
            <WorkStep draft options=options.get_value() error/>
        }),
        WizardStep::Review => EitherOf4::D(view! {
            <ReviewStep draft options=options.get_value() on_edit=go/>
        }),
    };
    let titles: Vec<String> = WizardStep::ALL
        .iter()
        .map(|step| step.title().to_owned())
        .collect();
    view! {
        <div class="flex min-h-0 flex-1 flex-col">
            <WizardHeader on_close=leave/>
            <div class="shrink-0 border-b border-line bg-surface px-6 py-4">
                <div class="mx-auto max-w-content">
                    <Stepper
                        steps=titles
                        current=Signal::derive(move || step.get().index())
                        label="Pasos del alta"
                    />
                </div>
            </div>
            <div class="flex-1 overflow-y-auto px-6 py-8">
                <div class="mx-auto flex max-w-content flex-col gap-6">
                    {general}
                    {body}
                </div>
            </div>
            <footer class="shrink-0 border-t border-line bg-surface px-6 py-4">
                <div class="mx-auto max-w-content">
                    <WizardFooter
                        step=step.into()
                        ready=Signal::derive(move || draft.required_ok())
                        busy=busy.into()
                        on_cancel=leave
                        on_back=Callback::new(move |()| {
                            if let Some(to) = step.get_untracked().back() {
                                go.run(to);
                            }
                        })
                        on_next=Callback::new(move |()| {
                            if let Some(to) = step.get_untracked().next() {
                                go.run(to);
                            }
                        })
                        on_create=create
                    />
                </div>
            </footer>
        </div>
        <Dialog
            open=Signal::derive(move || asking.get())
            on_close=move |()| asking.set(false)
            title="¿Salir sin crear el usuario?"
            id="alta-salir"
        >
            <p>{move || leave_text(&draft.first.get(), &draft.last.get())}</p>
            <DialogFooter slot>
                <Button
                    variant=ButtonVariant::Text
                    attr:data-autofocus=""
                    on:click=move |_| asking.set(false)
                >
                    "Seguir cargando"
                </Button>
                <Button variant=ButtonVariant::Danger on:click=move |_| close.run(())>
                    "Salir sin crear"
                </Button>
            </DialogFooter>
        </Dialog>
    }
}

/// Where the wizard goes after the server's answer to "Crear usuario".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CreateOutcome {
    /// Created: back to the list.
    Close,
    /// Refused about a field of this step: shown there.
    GoTo(WizardStep),
    /// Refused about nothing of a step: shown above the step on screen.
    Stay,
    /// The wizard closed meanwhile: nothing to show.
    Gone,
}

/// "Crear usuario" in flight: one at a time, and where its answer lands.
#[derive(Clone, Copy)]
pub struct CreateFlow {
    /// The last refusal and the field it goes under.
    pub refusal: RwSignal<Option<(WizardField, String)>>,
    pub busy: RwSignal<bool>,
}

impl CreateFlow {
    pub fn new() -> Self {
        Self {
            refusal: RwSignal::new(None),
            busy: RwSignal::new(false),
        }
    }

    /// What to send, when the required data is there and nothing is in
    /// flight; the previous refusal goes.
    pub fn begin(self, draft: Draft) -> Option<NewUser> {
        if self.busy.get_untracked() || !untrack(|| draft.required_ok()) {
            return None;
        }
        self.busy.set(true);
        self.refusal.set(None);
        Some(draft.user())
    }

    /// The server's `answer`: created, the list is read again (whether or
    /// not the wizard is still open); refused, under its field
    /// ([`refusal_place`]) or above the step.
    pub fn answered(
        self,
        access: AccessUi,
        answer: Result<uuid::Uuid, ServerFnError>,
    ) -> CreateOutcome {
        let outcome = match answer {
            Ok(_) => {
                access.refresh.try_update(|n| *n += 1);
                CreateOutcome::Close
            }
            Err(err) => {
                let text = refusal_text(&err);
                let place = refusal_place(&text);
                let field = place.map_or(WizardField::General, |(_, field)| field);
                if self.refusal.try_set(Some((field, text))).is_some() {
                    return CreateOutcome::Gone;
                }
                place.map_or(CreateOutcome::Stay, |(to, _)| CreateOutcome::GoTo(to))
            }
        };
        if self.busy.try_set(false).is_some() {
            return CreateOutcome::Gone;
        }
        outcome
    }
}

impl Default for CreateFlow {
    fn default() -> Self {
        Self::new()
    }
}

/// "Cancelar", why it cannot go on yet, "Atrás", "Crear usuario" (from the
/// first step, once the required data is there) and "Continuar".
#[component]
pub fn WizardFooter(
    step: Signal<WizardStep>,
    /// The fields with `*` are loaded.
    ready: Signal<bool>,
    busy: Signal<bool>,
    on_cancel: Callback<()>,
    on_back: Callback<()>,
    on_next: Callback<()>,
    on_create: Callback<()>,
) -> impl IntoView {
    view! {
        <div class="flex flex-wrap items-center gap-3">
            <Button variant=ButtonVariant::Text on:click=move |_| on_cancel.run(())>
                "Cancelar"
            </Button>
            {move || (step.get() == WizardStep::Required && !ready.get()).then(|| view! {
                <span id="alta-por-que" class="text-sm text-ink-muted">
                    "Completá los campos con * para seguir."
                </span>
            })}
            <div class="ml-auto flex items-center gap-3">
                {move || (step.get() != WizardStep::Required).then(|| view! {
                    <Button variant=ButtonVariant::Outline on:click=move |_| on_back.run(())>
                        "Atrás"
                    </Button>
                })}
                <Button
                    icon=IconName::UserPlus
                    disabled=Signal::derive(move || !ready.get() || busy.get())
                    on:click=move |_| on_create.run(())
                >
                    "Crear usuario"
                </Button>
                {move || (step.get() != WizardStep::Review).then(|| view! {
                    <Button
                        variant=ButtonVariant::Outline
                        disabled=Signal::derive(move || !ready.get())
                        on:click=move |_| on_next.run(())
                    >
                        "Continuar"
                    </Button>
                })}
            </div>
        </div>
    }
}

/// The refusal of `field`, if that is where it goes.
fn field_error(
    error: Signal<Option<(WizardField, String)>>,
    field: WizardField,
) -> Signal<Option<String>> {
    Signal::derive(move || {
        error.with(|error| match error {
            Some((at, text)) if *at == field => Some(text.clone()),
            _ => None,
        })
    })
}

/// The id of the heading of the step on screen.
const STEP_HEADING: &str = "alta-paso";

/// The heading of a step, which has the focus when the step changes.
#[component]
fn StepHeading(text: &'static str) -> impl IntoView {
    view! {
        <h2 id=STEP_HEADING tabindex="-1" class="text-xl font-semibold text-ink outline-none">
            {text}
        </h2>
    }
}

/// The card of a step: its icon and title, then its fields.
#[component]
fn StepCard(icon: IconName, title: &'static str, children: Children) -> impl IntoView {
    view! {
        <section class="rounded-card border border-line bg-surface p-6 shadow-card">
            <div class="mb-5 flex items-center gap-3">
                <span class="inline-flex size-10 shrink-0 items-center justify-center rounded-pill bg-brand-50 text-brand-600">
                    <Icon name=icon/>
                </span>
                <h3 class="text-lg font-semibold text-ink">{title}</h3>
            </div>
            <div class="flex flex-col gap-5">{children()}</div>
        </section>
    }
}

/// `#paso-1`: name, last name, e-mail (the user) and the password.
#[component]
pub fn RequiredStep(draft: Draft, error: Signal<Option<(WizardField, String)>>) -> impl IntoView {
    let email_error = field_error(error, WizardField::Email);
    let failing = Memo::new(move |_| email_error.with(Option::is_some));
    view! {
        <StepHeading text="Completá la información obligatoria para continuar"/>
        <StepCard icon=IconName::User title="Datos del usuario">
            <TextField label="Nombre" value=draft.first required=true placeholder="Escribí el nombre"/>
            <TextField
                label="Apellido"
                value=draft.last
                required=true
                placeholder="Escribí el apellido"
            />
            <div class="grid gap-5 sm:grid-cols-2">
                {move || {
                    // A blank help is none: the error takes its place.
                    let help = if failing.get() { "" } else { "Es su usuario para ingresar a Nexo." };
                    view! {
                        <TextField
                            label="Email"
                            value=draft.email
                            kind=InputKind::Email
                            required=true
                            placeholder="nombre@empresa.com"
                            help=help
                            error=email_error
                        />
                    }
                }}
                <div class="flex flex-col gap-2">
                    <PasswordField
                        label="Contraseña"
                        value=draft.password
                        shown=draft.shown
                        required=true
                        placeholder="Escribí una contraseña"
                        help=format!(
                            "{} Nexo no la envía por correo: compartila vos por un canal privado.",
                            min_password_help()
                        )
                        error=field_error(error, WizardField::Password)
                    />
                    <CopyPassword draft/>
                </div>
            </div>
        </StepCard>
    }
}

/// "Copiar para compartir", then "Copiada" (until the password changes).
#[component]
fn CopyPassword(draft: Draft) -> impl IntoView {
    // Whether the password on screen is the one last copied, and if that
    // copy worked.
    let outcome = Memo::new(move |_| {
        draft.copied.with(|copied| {
            copied.as_ref().and_then(|(worked, text)| {
                draft
                    .password
                    .with(|password| (password == text).then_some(*worked))
            })
        })
    });
    let copy = move |_| {
        let text = draft.password.get_untracked();
        copy_text(text.clone(), move |worked| {
            draft.copied.try_set(Some((worked, text)));
        });
    };
    view! {
        <div class="flex min-h-8 items-center gap-3">
            {move || match outcome.get() {
                Some(true) => Either::Left(view! {
                    <span role="status" class="flex items-center gap-1 text-sm font-semibold text-success-fg">
                        <Icon name=IconName::Check size=16 class="shrink-0"/>
                        "Copiada"
                    </span>
                }),
                failed => Either::Right(view! {
                    <Button
                        variant=ButtonVariant::Text
                        size=ButtonSize::Sm
                        icon=IconName::Copy
                        disabled=Signal::derive(move || draft.password.with(String::is_empty))
                        on:click=copy
                    >
                        "Copiar para compartir"
                    </Button>
                    {(failed == Some(false)).then(|| view! {
                        <span class="text-sm text-ink-muted">
                            "No se pudo copiar: mostrá la contraseña y copiala."
                        </span>
                    })}
                }),
            }}
        </div>
    }
}

/// `#paso-2`: the dates and the phone.
#[component]
pub fn GeneralStep(draft: Draft, error: Signal<Option<(WizardField, String)>>) -> impl IntoView {
    view! {
        <StepHeading text="Información general"/>
        <StepCard icon=IconName::FileText title="Información general">
            <div class="flex flex-col gap-4">
                <h4 class="text-base font-semibold text-ink">"Datos personales"</h4>
                <div class="grid gap-5 sm:grid-cols-2">
                    <DateField
                        label="Fecha de nacimiento"
                        value=draft.birth
                        help="Se usa para el saludo de cumpleaños en Celebraciones."
                        error=field_error(error, WizardField::Birth)
                    />
                    <DateField
                        label="Fecha de ingreso"
                        value=draft.hire
                        help="Si no la cambiás, queda la fecha de hoy."
                        error=field_error(error, WizardField::Hire)
                    />
                </div>
            </div>
            <div class="flex flex-col gap-4">
                <h4 class="text-base font-semibold text-ink">"Contacto"</h4>
                <div class="grid gap-5 sm:grid-cols-2">
                    <TextField
                        label="Celular"
                        value=draft.phone
                        kind=InputKind::Tel
                        placeholder="+54 9 11 1234-5678"
                    />
                </div>
            </div>
        </StepCard>
    }
}

/// `#paso-3`: position, área and direct manager, of the company.
#[component]
pub fn WorkStep(
    draft: Draft,
    options: WorkOptions,
    error: Signal<Option<(WizardField, String)>>,
) -> impl IntoView {
    let managers: Vec<SelectOption> = options
        .managers
        .iter()
        .map(|manager| SelectOption::new(manager.id.clone(), manager.name.clone()))
        .collect();
    let leader = StoredValue::new(options.managers.clone());
    let becomes_leader = move || {
        let chosen = draft.manager.get();
        leader.with_value(|managers| {
            managers
                .iter()
                .find(|manager| manager.id == chosen)
                .map(|manager| {
                    format!(
                        "Con esto pasa a ser parte de su equipo y {} queda con el rol Líder.",
                        manager.first_name
                    )
                })
        })
    };
    view! {
        <StepHeading text="Trabajo"/>
        <StepCard icon=IconName::Briefcase title="Puesto y equipo">
            <div class="grid gap-5 sm:grid-cols-2">
                <SelectField
                    label="Puesto"
                    value=draft.position
                    options=options.positions
                    placeholder="Elegí un puesto"
                    help="Los puestos se cargan en Ajustes › Puestos."
                    error=field_error(error, WizardField::Position)
                />
                <SelectField
                    label="Área"
                    value=draft.area
                    options=options.areas
                    placeholder="Elegí un área"
                    error=field_error(error, WizardField::Area)
                />
                <div class="flex flex-col gap-1.5">
                    <SelectField
                        label="Jefe directo"
                        value=draft.manager
                        options=managers
                        placeholder="Elegí una persona"
                        error=field_error(error, WizardField::Manager)
                    />
                    {move || becomes_leader().map(|text| view! {
                        <p class="text-sm text-ink-muted">{text}</p>
                    })}
                </div>
            </div>
        </StepCard>
    }
}

/// A date as the review shows it.
fn shown_date(raw: &str) -> String {
    NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d")
        .map(|day| day.format("%d/%m/%Y").to_string())
        .unwrap_or_else(|_| raw.trim().to_owned())
}

/// A value of the review: "Sin cargar" when blank.
fn shown_value(value: Option<String>) -> AnyView {
    match value.filter(|value| !value.trim().is_empty()) {
        Some(value) => view! { <dd class="text-ink">{value}</dd> }.into_any(),
        None => view! { <dd class="text-ink-subtle">"Sin cargar"</dd> }.into_any(),
    }
}

/// `#revision`: how complete the profile is and each section with
/// "Editar datos"; the password, hidden.
#[component]
pub fn ReviewStep(
    draft: Draft,
    options: WorkOptions,
    on_edit: Callback<WizardStep>,
) -> impl IntoView {
    let options = StoredValue::new(options);
    let status = Memo::new(move |_| profile_status(&draft.user_tracked()));
    let required = move || {
        vec![
            ("Nombre *", shown_value(Some(draft.first.get()))),
            ("Apellido *", shown_value(Some(draft.last.get()))),
            ("Email *", shown_value(Some(draft.email.get()))),
            (
                "Contraseña *",
                if draft.password.with(String::is_empty) {
                    shown_value(None)
                } else {
                    view! {
                        <dd class="text-ink" aria-label="Contraseña cargada, oculta">"••••••••••••"</dd>
                    }
                    .into_any()
                },
            ),
        ]
    };
    let general = move || {
        vec![
            (
                "Fecha de nacimiento",
                shown_value(Some(shown_date(&draft.birth.get()))),
            ),
            (
                "Fecha de ingreso",
                shown_value(Some(shown_date(&draft.hire.get()))),
            ),
            ("Celular", shown_value(Some(draft.phone.get()))),
        ]
    };
    let work = move || {
        options.with_value(|options| {
            vec![
                (
                    "Puesto",
                    shown_value(options.position(&draft.position.get())),
                ),
                ("Área", shown_value(options.area(&draft.area.get()))),
                (
                    "Jefe directo",
                    shown_value(
                        options
                            .manager(&draft.manager.get())
                            .map(|m| m.name.clone()),
                    ),
                ),
            ]
        })
    };
    view! {
        <div class="flex flex-col gap-2">
            <StepHeading text="Revisión"/>
            <p class="text-ink-muted">
                "Revisá los datos antes de crear el usuario. Podés corregir cualquier sección."
            </p>
        </div>
        <section class="rounded-card border border-line bg-surface p-6 shadow-card">
            <h3 id="alta-perfil" class="mb-3 text-lg font-semibold text-ink">"Estado del perfil"</h3>
            {move || {
                let (percent, text) = status.get();
                view! {
                    <div class="flex items-center gap-3">
                        <div
                            role="progressbar"
                            aria-labelledby="alta-perfil"
                            aria-valuenow=percent.to_string()
                            aria-valuemin="0"
                            aria-valuemax="100"
                            class="h-2 flex-1 overflow-hidden rounded-pill bg-surface-muted"
                        >
                            <span class="block h-full rounded-pill bg-brand-600" style=format!("width:{percent}%")></span>
                        </div>
                        <span class="text-sm tabular-nums text-ink-muted">{format!("{percent} %")}</span>
                    </div>
                    <p class="mt-2 text-sm text-ink-muted">{text}</p>
                }
            }}
        </section>
        <ReviewSection id="alta-r1" title="Información obligatoria" open=true step=WizardStep::Required on_edit rows=required/>
        <ReviewSection id="alta-r2" title="Información general" open=true step=WizardStep::General on_edit rows=general/>
        <ReviewSection id="alta-r3" title="Trabajo" open=false step=WizardStep::Work on_edit rows=work/>
    }
}

/// One folding section of the review: its values and "Editar datos".
#[component]
fn ReviewSection<F>(
    id: &'static str,
    title: &'static str,
    open: bool,
    step: WizardStep,
    on_edit: Callback<WizardStep>,
    rows: F,
) -> impl IntoView
where
    F: Fn() -> Vec<(&'static str, AnyView)> + Clone + Send + Sync + 'static,
{
    let open = RwSignal::new(open);
    view! {
        <section class="rounded-card border border-line bg-surface shadow-card">
            <button
                type="button"
                aria-expanded=move || if open.get() { "true" } else { "false" }
                aria-controls=id
                class="flex w-full items-center justify-between gap-3 px-6 py-4 text-left text-base font-semibold text-ink"
                on:click=move |_| open.update(|open| *open = !*open)
            >
                {title}
                {move || {
                    let icon = if open.get() { IconName::ChevronUp } else { IconName::ChevronDown };
                    view! { <Icon name=icon/> }
                }}
            </button>
            {move || {
                let rows = rows.clone();
                open.get().then(move || view! {
                    <div id=id class="flex flex-col gap-4 border-t border-line px-6 py-4">
                        <dl class="grid gap-3 sm:grid-cols-2">
                            {rows()
                                .into_iter()
                                .map(|(label, value)| view! {
                                    <div class="flex flex-col gap-0.5">
                                        <dt class="text-sm text-ink-muted">{label}</dt>
                                        {value}
                                    </div>
                                })
                                .collect_view()}
                        </dl>
                        <Button
                            variant=ButtonVariant::Outline
                            class="w-full"
                            on:click=move |_| on_edit.run(step)
                        >
                            "Editar datos"
                            <Icon name=IconName::Pencil size=16 class="shrink-0"/>
                        </Button>
                    </div>
                })
            }}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use leptos_router::components::Router;
    use leptos_router::location::RequestUrl;

    /// The steps over the layer of [`NewUserWizard`], whose own answer to
    /// Escape (closing) is still registered: with something typed, Escape
    /// asks and drops nothing.
    #[test]
    fn escape_asks_before_losing_what_was_typed() {
        let root = Owner::new();
        root.set();
        provide_context(RequestUrl::new("/admin/usuarios?alta=usuario"));
        let closed = RwSignal::new(false);
        let escape = EscapeLayer::new(Callback::new(move |()| closed.set(true)));
        let today = NaiveDate::from_ymd_opt(2026, 12, 29).unwrap();
        let draft = Draft::new(today);
        let data = EmployeeFormData {
            departments: Vec::new(),
            managers: Vec::new(),
            positions: Vec::new(),
            locations: Vec::new(),
            employee: None,
            today,
            opening_leave_days: 0,
        };
        let steps = move || {
            let access = AccessUi::new();
            let steps = view! { <WizardView data draft access escape/> };
            draft.first.set("Rocío".to_owned());
            assert!(escape.press("Escape", false, true));
            steps
        };
        let html = view! { <Router>{steps()}</Router> }.to_html();
        assert!(!closed.get_untracked(), "closed without asking");
        assert!(html.contains("¿Salir sin crear el usuario?"), "{html}");
        assert!(html.contains(&leave_text("Rocío", "")), "{html}");
    }
}
