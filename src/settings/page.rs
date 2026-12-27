//! The screen of `/admin/ajustes` (S4, S5, S6 and S11 of
//! `odd/tasks/usuarios-roles-ajustes.md`, T4, T5 and T6), after
//! `design/usuarios-roles-ajustes/05-ajustes-generales.html` and
//! `06-areas-y-puestos.html`, built with [`crate::ui`]: the title and the
//! tabs General, Áreas, Puestos and Sedes, each in the URL (`?tab=`). General has
//! "Información general", "Configuración predeterminada" and "Apariencia"
//! with the recommended colours, a custom one and the live preview, and the
//! save bar fixed at the bottom; Áreas, Puestos and Sedes are
//! [`super::catalog_page`], whose full-screen form replaces the whole page
//! while the URL opens it.
//!
//! The form owns its draft ([`Form`]); the server's answer seeds it once
//! (the page's resource is never read again) and a save replaces the
//! baseline with what the server stored. "Guardar cambios" is usable only
//! with changes that pass the same rules the server checks
//! ([`super::check_name`], [`super::check_email`], [`super::check_color`]).
//! Once saved, the shell on screen shows the new name and colour
//! ([`super::ShellBrand`]).

use leptos::ev::SubmitEvent;
use leptos::prelude::*;

use leptos_router::hooks::use_query_map;

use super::brand::{brand_style, swatch_of, DEFAULT_BRAND, SWATCHES};
use super::catalog::Kind;
use super::catalog_page::{form_in, CatalogForm, CatalogPanel};
use super::{
    check_color, check_email, check_name, is_rule, load_settings, save_settings, OrgSettings,
    SettingsInput, ShellBrand, LOCALE, LOCALE_LABEL, MAX_NAME_CHARS, SAVE_FAILED,
};
use crate::attendance::clock::refusal_text;
use crate::ui::{
    use_active_tab, Button, ButtonSize, ButtonType, ButtonVariant, Card, Icon, IconName, InputKind,
    PageHeader, SelectField, SelectOption, Skeleton, SkeletonKind, Tab, Tabs, TextField,
    ToastRegion, Toasts,
};

/// What the toast says after a save.
pub const SAVED: &str = "Guardamos los ajustes.";
/// Its second line when the colour changed.
pub const SAVED_COLOR: &str = "El color nuevo ya se ve en la consola y en la app.";
/// The save bar without changes.
pub const NO_CHANGES: &str = "No hay cambios sin guardar.";
/// The save bar with changes.
pub const UNSAVED: &str = "Tenés cambios sin guardar.";

/// The draft of the form and what it last saved.
#[derive(Clone, Copy)]
pub struct Form {
    /// What the server stored (the baseline of "changes").
    pub saved: RwSignal<OrgSettings>,
    pub name: RwSignal<String>,
    pub email: RwSignal<String>,
    pub zone: RwSignal<String>,
    /// The colour chosen or typed (a valid one is `#RRGGBB`).
    pub color: RwSignal<String>,
    /// "Personalizado" is chosen: the code is typed.
    pub custom: RwSignal<bool>,
    pub busy: RwSignal<bool>,
    /// Why the last save did not go through.
    pub failed: RwSignal<Option<String>>,
    pub toasts: Toasts,
    /// The brand of the shell on screen, which a save updates (taken when
    /// the form is built: the answer of a save arrives outside the
    /// reactive owner, where no context is found).
    pub shell: Option<ShellBrand>,
}

/// The colour a form shows for the stored `color`, and whether it is a
/// custom one (not among the recommended).
fn shown_color(color: &Option<String>) -> (String, bool) {
    let hex = color.clone().unwrap_or_else(|| DEFAULT_BRAND.to_owned());
    let custom = swatch_of(&hex).is_none();
    (hex, custom)
}

impl Form {
    /// A form with no changes over `saved`, in the shell `shell`.
    pub fn new(saved: OrgSettings, shell: Option<ShellBrand>) -> Self {
        let (color, custom) = shown_color(&saved.brand_color);
        Self {
            name: RwSignal::new(saved.name.clone()),
            email: RwSignal::new(saved.support_email.clone()),
            zone: RwSignal::new(saved.time_zone.clone()),
            color: RwSignal::new(color),
            custom: RwSignal::new(custom),
            saved: RwSignal::new(saved),
            busy: RwSignal::new(false),
            failed: RwSignal::new(None),
            toasts: Toasts::new(),
            shell,
        }
    }

    /// The colour the form would store, or its refusal.
    fn chosen(self) -> Result<Option<String>, String> {
        self.color.with(|color| check_color(Some(color)))
    }

    /// Whether anything differs from what is stored.
    pub fn dirty(self) -> bool {
        self.saved.with(|saved| {
            self.name.with(|name| name.trim() != saved.name)
                || self.email.with(|email| email.trim() != saved.support_email)
                || self.zone.with(|zone| *zone != saved.time_zone)
                || self
                    .chosen()
                    .map_or(true, |color| color != saved.brand_color)
        })
    }

    /// Whether every field passes the server's rules.
    pub fn valid(self) -> bool {
        self.name.with(|name| check_name(name).is_ok())
            && self.email.with(|email| check_email(email).is_ok())
            && self.zone.with(|zone| !zone.trim().is_empty())
            && self.chosen().is_ok()
    }

    /// What a save sends.
    fn input(self) -> SettingsInput {
        SettingsInput {
            name: self.name.get_untracked(),
            support_email: self.email.get_untracked(),
            time_zone: self.zone.get_untracked(),
            brand_color: Some(self.color.get_untracked()),
        }
    }

    /// Every field back to `saved`.
    fn reset(self, saved: &OrgSettings) {
        let (color, custom) = shown_color(&saved.brand_color);
        self.name.set(saved.name.clone());
        self.email.set(saved.support_email.clone());
        self.zone.set(saved.time_zone.clone());
        self.color.set(color);
        self.custom.set(custom);
    }

    /// "Descartar": back to what is stored.
    pub fn discard(self) {
        self.reset(&self.saved.get_untracked());
        self.failed.set(None);
    }

    /// The save went through: `saved` is the new baseline, and the shell
    /// shows its name and colour.
    pub fn stored(self, saved: OrgSettings) {
        let recolored = self
            .saved
            .with_untracked(|old| old.brand_color != saved.brand_color);
        self.reset(&saved);
        if let Some(shell) = self.shell {
            shell.show(saved.name.clone(), saved.brand_color.clone());
        }
        self.saved.set(saved);
        self.failed.set(None);
        self.toasts
            .push(SAVED, recolored.then(|| SAVED_COLOR.to_owned()));
    }

    /// The save was refused or failed: a rule says why; anything else is
    /// the design's message, and the draft stays.
    pub fn refused(self, err: &ServerFnError) {
        let message = refusal_text(err);
        let shown = if is_rule(&message) {
            message
        } else {
            SAVE_FAILED.to_owned()
        };
        self.failed.set(Some(shown));
    }

    /// The error of a field, shown while there are changes.
    fn error_of(
        self,
        check: impl Fn() -> Option<String> + Send + Sync + 'static,
    ) -> Signal<Option<String>> {
        Signal::derive(move || if self.dirty() { check() } else { None })
    }
}

/// Classes of a section title (`<h2>`, 18/600 as in the design).
const SECTION_TITLE: &str = "text-lg font-semibold text-ink";

/// The tabs of the page, in the design's order, then Sedes.
pub fn tabs() -> Vec<Tab> {
    vec![
        Tab::new("general", "General"),
        Tab::new(Kind::Area.tab(), "Áreas"),
        Tab::new(Kind::Position.tab(), "Puestos"),
        Tab::new(Kind::Location.tab(), "Sedes"),
    ]
}

/// `/admin/ajustes`: the title, the tabs and the panel of the tab in the
/// URL; or, while the URL opens one, the full-screen form of an área, a
/// position or a sede instead (it is the page's title then).
#[component]
pub fn SettingsPage() -> impl IntoView {
    let query = use_query_map();
    let active = use_active_tab("tab", &tabs());
    let form = Memo::new(move |_| active.with(|tab| query.with(|query| form_in(query, tab))));
    move || match form.get() {
        Some((kind, target)) => view! { <CatalogForm kind target/> }.into_any(),
        None => view! { <SettingsTabs active/> }.into_any(),
    }
}

/// The title, the tabs and the panel of the `active` one.
#[component]
fn SettingsTabs(active: Memo<String>) -> impl IntoView {
    let panel = move || match active.get().as_str() {
        "areas" => view! { <CatalogPanel kind=Kind::Area/> }.into_any(),
        "puestos" => view! { <CatalogPanel kind=Kind::Position/> }.into_any(),
        "sedes" => view! { <CatalogPanel kind=Kind::Location/> }.into_any(),
        _ => view! { <GeneralPanel/> }.into_any(),
    };
    view! {
        <div class="flex flex-col gap-6">
            <PageHeader title="Ajustes" class="mb-0"/>
            <Tabs tabs=tabs() label="Ajustes" panel_id="ajustes-panel"/>
            {panel}
        </div>
    }
}

/// The General tab: the form once the settings arrive.
#[component]
fn GeneralPanel() -> impl IntoView {
    let data = Resource::new(|| (), |_| load_settings());
    let shell = ShellBrand::current();
    view! {
            <Transition fallback=|| view! { <Skeleton kind=SkeletonKind::Card class="h-96"/> }>
                {move || Suspend::new(async move {
                    match data.await {
                        Ok(view) => {
                            let form = Form::new(view.settings, shell);
                            view! { <SettingsForm form zones=view.zones/> }.into_any()
                        }
                        Err(err) => view! {
                            <p role="alert" class="rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                                {refusal_text(&err)}
                            </p>
                        }
                        .into_any(),
                    }
                })}
            </Transition>
    }
}

/// The form of the General tab and its save bar.
#[component]
pub fn SettingsForm(form: Form, zones: Vec<String>) -> impl IntoView {
    let blocked = Signal::derive(move || !form.dirty() || !form.valid() || form.busy.get());
    let on_submit = move |ev: SubmitEvent| {
        ev.prevent_default();
        if blocked.get_untracked() {
            return;
        }
        let input = form.input();
        form.busy.set(true);
        form.failed.set(None);
        leptos::task::spawn_local(async move {
            let result = save_settings(input).await;
            // The page may be gone when the answer arrives.
            if form.busy.try_set(false).is_some() {
                return;
            }
            match result {
                Ok(saved) => form.stored(saved),
                Err(err) => form.refused(&err),
            }
        });
    };
    view! {
        <form
            id="ajustes-panel"
            role="tabpanel"
            aria-labelledby="tab-tab-general"
            data-ajustes="general"
            class="-mb-6 flex flex-col gap-6"
            on:submit=on_submit
        >
            {general(form)}
            {defaults(form, zones)}
            {appearance(form)}
            {save_bar(form, blocked)}
        </form>
        <ToastRegion toasts=form.toasts/>
    }
}

/// "Información general": name and support e-mail.
fn general(form: Form) -> AnyView {
    let name_error = form.error_of(move || {
        form.name
            .with(|name| check_name(name).err().map(str::to_owned))
    });
    let email_error = form.error_of(move || {
        form.email
            .with(|email| check_email(email).err().map(str::to_owned))
    });
    view! {
        <section aria-labelledby="ajustes-info" class="flex flex-col gap-3">
            <h2 id="ajustes-info" class=SECTION_TITLE>"Información general"</h2>
            <Card class="flex flex-col gap-4">
                <TextField
                    label="Nombre de la organización"
                    value=form.name
                    id="ajustes-nombre"
                    required=true
                    max_length=MAX_NAME_CHARS
                    autocomplete="organization"
                    help="Se ve en la barra superior de la app y de la consola."
                    error=name_error
                />
                <TextField
                    label="Email de soporte para las personas"
                    value=form.email
                    kind=InputKind::Email
                    id="ajustes-email"
                    required=true
                    autocomplete="email"
                    help="Aparece cuando alguien no puede entrar o su enlace para elegir la contraseña venció."
                    error=email_error
                />
            </Card>
        </section>
    }
    .into_any()
}

/// "Configuración predeterminada": the language (shown, not chosen) and
/// the time zone.
fn defaults(form: Form, zones: Vec<String>) -> AnyView {
    let options = zones
        .into_iter()
        .map(|zone| {
            let label = zone.replace('_', " ");
            SelectOption::new(zone, label)
        })
        .collect::<Vec<_>>();
    view! {
        <section aria-labelledby="ajustes-predeterminada" class="flex flex-col gap-3">
            <div class="flex flex-col gap-0.5">
                <h2 id="ajustes-predeterminada" class=SECTION_TITLE>"Configuración predeterminada"</h2>
                <p class="text-sm text-ink-muted">"Las personas de la organización usan esta configuración."</p>
            </div>
            <Card class="grid gap-4 md:grid-cols-2">
                <SelectField
                    label="Idioma"
                    value=RwSignal::new(LOCALE.to_owned())
                    options=vec![SelectOption::new(LOCALE, LOCALE_LABEL)]
                    id="ajustes-idioma"
                    required=true
                    disabled=true
                    help="Por ahora Nexo está solo en español."
                />
                <SelectField
                    label="Zona horaria"
                    value=form.zone
                    options
                    id="ajustes-zona"
                    required=true
                    help="Define el día y la hora del reloj de asistencia, los turnos y las vacaciones."
                />
            </Card>
        </section>
    }
    .into_any()
}

/// Classes of a colour's circle (44 px; the chosen one ringed in ink).
const DOT: &str = "flex size-11 items-center justify-center rounded-pill text-on-brand \
    inset-ring-1 inset-ring-line-strong peer-checked:ring-2 peer-checked:ring-ink \
    peer-checked:ring-offset-2 peer-checked:ring-offset-surface \
    peer-focus-visible:outline-2 peer-focus-visible:outline-offset-4 \
    peer-focus-visible:outline-brand-600";

/// One radio of the colour: a circle and its name.
fn swatch_radio(
    form: Form,
    key: &'static str,
    name: &'static str,
    hex: Option<&'static str>,
) -> AnyView {
    let checked = move || match hex {
        Some(hex) => !form.custom.get() && form.color.with(|color| color.eq_ignore_ascii_case(hex)),
        None => form.custom.get(),
    };
    let choose = move |_| match hex {
        Some(hex) => {
            form.custom.set(false);
            form.color.set(hex.to_owned());
        }
        None => form.custom.set(true),
    };
    let (style, icon, tone, mark) = match hex {
        Some(hex) => (
            Some(format!("background-color:{hex}")),
            IconName::Check,
            "",
            "opacity-0 group-has-[:checked]:opacity-100",
        ),
        None => (None, IconName::Palette, " bg-surface text-ink-muted", ""),
    };
    view! {
        <label data-color=key class="group flex w-18 cursor-pointer flex-col items-center gap-1.5 text-sm text-ink-muted has-[:checked]:font-semibold has-[:checked]:text-ink">
            <input
                type="radio"
                name="color"
                value=key
                class="peer sr-only"
                checked=checked
                prop:checked=checked
                on:change=choose
            />
            <span aria-hidden="true" class=format!("{DOT}{tone}") style=style>
                <Icon name=icon size=20 class=mark/>
            </span>
            <span>{name}</span>
        </label>
    }
    .into_any()
}

/// "Apariencia": the colour (recommended, custom, back to the default)
/// and its preview.
fn appearance(form: Form) -> AnyView {
    let swatches = SWATCHES
        .into_iter()
        .map(|swatch| swatch_radio(form, swatch.key, swatch.name, Some(swatch.hex)))
        .collect_view();
    let at_default = Signal::derive(move || {
        !form.custom.get()
            && form
                .color
                .with(|color| color.eq_ignore_ascii_case(DEFAULT_BRAND))
    });
    let reset = move |_| {
        form.custom.set(false);
        form.color.set(DEFAULT_BRAND.to_owned());
    };
    view! {
        <section id="ajustes-apariencia" aria-labelledby="ajustes-app" class="flex flex-col gap-3">
            <h2 id="ajustes-app" class=SECTION_TITLE>"Apariencia"</h2>
            <Card class="grid items-start gap-6 lg:grid-cols-[minmax(0,1fr)_26rem]">
                <fieldset class="flex min-w-0 flex-col gap-4">
                    <legend class="sr-only">"Color de la organización"</legend>
                    <div class="flex items-start justify-between gap-3">
                        <div class="flex flex-col gap-1">
                            <p aria-hidden="true" class="text-sm font-medium text-ink">"Color de la organización"</p>
                            <p class="text-sm text-ink-muted">
                                "Se aplica en la consola y en la app: botones, enlaces, pestañas y la marca de la barra superior."
                            </p>
                        </div>
                        <Button
                            variant=ButtonVariant::Text
                            size=ButtonSize::Sm
                            icon=IconName::RotateCcw
                            disabled=at_default
                            on:click=reset
                        >
                            "Restablecer"
                        </Button>
                    </div>
                    <div role="radiogroup" aria-label="Colores recomendados" class="flex flex-wrap gap-3">
                        {swatches}
                        {swatch_radio(form, "personalizado", "Personalizado", None)}
                    </div>
                    {custom_color(form)}
                </fieldset>
                {preview(form)}
            </Card>
        </section>
    }
    .into_any()
}

/// The code of a custom colour, its sample and its error.
fn custom_color(form: Form) -> impl IntoView {
    let error = Signal::derive(move || {
        if form.custom.get() {
            form.chosen().err()
        } else {
            None
        }
    });
    move || {
        form.custom.get().then(|| {
            let sample = move || {
                form.color
                    .with(|color| super::brand::parse_hex(color).map(|_| format!("background-color:{}", color.trim())))
            };
            view! {
                <div data-ajustes="personalizado" class="flex items-start gap-3">
                    <div class="w-56">
                        <TextField
                            label="Código del color"
                            value=form.color
                            id="ajustes-color"
                            max_length=7
                            autocomplete="off"
                            placeholder="#0F766E"
                            error=error
                        />
                    </div>
                    <span
                        aria-hidden="true"
                        class="mt-6.5 size-11.5 shrink-0 rounded-control bg-surface-muted ring-1 ring-line-strong ring-inset"
                        style=sample
                    ></span>
                </div>
            }
        })
    }
}

/// The preview: the chosen colour as the shell would show it (a bar, a
/// menu, a tab, a link and a button), with the name being typed.
fn preview(form: Form) -> AnyView {
    // A colour that is not `#RRGGBB` yet previews the stored one.
    let shown = move || match form.chosen() {
        Ok(color) => color,
        Err(_) => form.color.with(|color| {
            super::brand::parse_hex(color)
                .map(super::brand::to_hex)
                .or_else(|| form.saved.with(|saved| saved.brand_color.clone()))
        }),
    };
    let style = move || brand_style(shown().as_deref());
    let label = move || {
        let hex = shown().unwrap_or_else(|| DEFAULT_BRAND.to_owned());
        match swatch_of(&hex) {
            Some(swatch) if !form.custom.get() => swatch.name.to_owned(),
            _ => hex,
        }
    };
    let name = move || form.name.with(|name| name.trim().to_owned());
    let initial = move || {
        name()
            .chars()
            .next()
            .unwrap_or('N')
            .to_uppercase()
            .to_string()
    };
    view! {
        <figure data-ajustes="vista-previa" aria-label="Vista previa del color" class="overflow-hidden rounded-card border border-line bg-canvas" style=style>
            <figcaption class="flex items-center justify-between border-b border-line bg-surface px-3 py-2 text-xs font-semibold tracking-wide text-ink-muted uppercase">
                "Vista previa"
                <span data-ajustes="color-elegido">{label}</span>
            </figcaption>
            <div aria-hidden="true" class="flex h-12 items-center gap-2 border-b border-line bg-surface px-3">
                <span class="flex size-7 items-center justify-center rounded-control bg-brand-600 text-sm font-bold text-on-brand">{initial}</span>
                <span class="truncate text-sm font-semibold text-ink">{name}</span>
                <span class="ml-auto inline-flex h-7 items-center rounded-control border border-brand-600 px-2 text-xs font-semibold text-brand-600">"Iniciar jornada"</span>
            </div>
            <div aria-hidden="true" class="flex gap-3 p-3">
                <div class="flex w-32 flex-col gap-1 text-xs font-semibold text-ink-muted">
                    <span class="flex h-8 items-center gap-1.5 rounded-control bg-brand-50 px-2 text-ink">
                        <Icon name=IconName::House size=14 class="text-brand-600"/>
                        "Muro"
                    </span>
                    <span class="flex h-8 items-center gap-1.5 px-2"><Icon name=IconName::Calendar size=14/>"Vacaciones"</span>
                    <span class="flex h-8 items-center gap-1.5 px-2"><Icon name=IconName::Clock size=14/>"Asistencia"</span>
                </div>
                <div class="flex flex-1 flex-col gap-2 rounded-control border border-line bg-surface p-3">
                    <div class="flex gap-1 border-b border-line text-xs font-semibold text-ink-muted">
                        <span class="-mb-px border-b-2 border-brand-600 bg-brand-50 px-1.5 py-1 text-ink">"Pendientes"</span>
                        <span class="-mb-px border-b-2 border-transparent px-1.5 py-1">"Procesadas"</span>
                    </div>
                    <span class="text-sm font-semibold text-ink">"Solicitud de vacaciones"</span>
                    <span class="text-xs font-semibold text-brand-600 underline">"Ver el detalle"</span>
                    <span class="inline-flex h-8 items-center self-start rounded-control bg-brand-600 px-3 text-xs font-semibold text-on-brand">"Aprobar"</span>
                </div>
            </div>
        </figure>
    }
    .into_any()
}

/// The bar fixed at the bottom: what changed, "Descartar" and "Guardar
/// cambios".
fn save_bar(form: Form, blocked: Signal<bool>) -> AnyView {
    let message = move || {
        match form.failed.get() {
        Some(failed) => view! {
            <span role="alert" data-ajustes="estado" class="flex items-center gap-2 text-sm font-medium text-danger-fg">
                <Icon name=IconName::CircleAlert size=16 class="shrink-0"/>
                {failed}
            </span>
        }
        .into_any(),
        None if form.dirty() => view! {
            <span role="status" data-ajustes="estado" class="flex items-center gap-2 text-sm font-medium text-warning-fg">
                <Icon name=IconName::CircleAlert size=16 class="shrink-0"/>
                {UNSAVED}
            </span>
        }
        .into_any(),
        None => view! {
            <span data-ajustes="estado" class="text-sm text-ink-muted">{NO_CHANGES}</span>
        }
        .into_any(),
    }
    };
    let discard = move || {
        (form.dirty() || form.failed.with(Option::is_some)).then(|| {
            view! {
                <Button variant=ButtonVariant::Text on:click=move |_| form.discard()>
                    "Descartar"
                </Button>
            }
        })
    };
    view! {
        <div
            role="region"
            aria-label="Guardar ajustes"
            data-ajustes="barra"
            class="sticky bottom-0 z-20 -mx-4 flex items-center gap-4 border-t border-line bg-surface px-4 py-4 md:-mx-6 md:px-6"
        >
            {message}
            <span class="flex-1"></span>
            {discard}
            <Button kind=ButtonType::Submit disabled=blocked>
                {move || if form.busy.get() { "Guardando…" } else { "Guardar cambios" }}
            </Button>
        </div>
    }
    .into_any()
}
