//! Top bar of both shells (F0-23, colaborador.md §0, admin.md §Shell,
//! README §2.1): 72 px (`h-topbar`), white with a thin bottom border, as
//! wide as the shell with the sidebar below it (muro-humand S3). On the
//! left the hamburger (drawer below `lg`, rail toggle from `lg`) and the
//! brand (the organization's mark and name, a link to the shell's home),
//! with an "Admin" badge in the admin console (F0-24); on the right the
//! actions that work today, as outline buttons ("Invitar personas" for
//! admins, the switcher to the other shell for admins), the quick punch of
//! the day in the app ([`ShiftPunch`], S4 of `odd/tasks/asistencia.md`),
//! the bell of the user's notifications ([`NotificationBell`], S7 of
//! `odd/tasks/vacaciones-cierre.md`) and the avatar menu ("Mi perfil",
//! "Salir"). Only working controls are rendered (muro-humand S5): no search
//! or help until they have a target.

use super::mobile_nav::MobileNav;
use super::nav::{ShellKind, ADMIN_HOME, ADMIN_USERS_ROUTE, PANEL_HOME};
use super::sidebar::RailToggle;
use crate::attendance::clock::{
    clock_state, iso_duration, live_secs, refusal_text, ClockAction, ClockRevision, TodayClock,
};
use crate::attendance::format;
use crate::attendance::marks::ClockPhase;
use crate::auth::{AuthUser, Logout};
use crate::notifications::bell::NotificationBell;
use crate::permissions::{Held, Permission};
use crate::settings::ShellBrand;
use crate::ui::{Avatar, AvatarSize, Icon, IconName, ToastRegion, Toasts};
use leptos::html;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos::wasm_bindgen::JsCast;
use leptos::web_sys;
use leptos_router::hooks::use_location;

/// Shown when the organization has no name to show.
pub const DEFAULT_ORG_NAME: &str = "Nexo";

/// Route of "Mi perfil" in the avatar menu.
pub const PROFILE_ROUTE: &str = "/panel/legajo";

/// Id of the avatar menu panel.
pub const USER_MENU_ID: &str = "menu-usuario";

/// Id of the avatar menu trigger (its `<summary>`).
pub const USER_MENU_TRIGGER_ID: &str = "menu-usuario-trigger";

/// Route of the fallback "Iniciar jornada": the attendance page, where the
/// day starts and the Reloj shows it.
pub const ATTENDANCE_ROUTE: &str = "/panel/asistencia";

/// Classes of a top bar action link (the artboard's outline button: 40 px,
/// 14/600, brand border and ink; at least 104 px wide when labelled). Below
/// `sm` every control of the bar is tighter, so that all of them fit a phone.
const ACTION: &str = "inline-flex h-10 shrink-0 items-center justify-center gap-1.5 \
    whitespace-nowrap rounded-control border border-brand-600 bg-surface px-2 text-sm sm:px-3 \
    font-semibold text-brand-600 transition-colors hover:bg-brand-50 lg:min-w-26 \
    focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600";

/// The path of the page on screen, for what the bar reads again on every
/// navigation (the clock, the unread count). It stays as it was once the
/// path is out of the shells: signing out ends the session and goes to
/// `/acceso` with the bar still on screen, and what it asked for then was
/// refused.
pub fn shell_route() -> Memo<String> {
    within_shell(use_location().pathname)
}

fn within_shell(path: Memo<String>) -> Memo<String> {
    Memo::new(move |last: Option<&String>| {
        let path = path.get();
        let inside = [PANEL_HOME, ADMIN_HOME].iter().any(|home| {
            let rest = path.strip_prefix(home);
            rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        });
        match last {
            Some(last) if !inside => last.clone(),
            _ => path,
        }
    })
}

/// One action of the top bar: an outline link with an icon; its label is
/// visible from `lg` (icon only, with the label as tooltip and accessible
/// name, below).
#[component]
fn TopBarAction(
    href: &'static str,
    label: &'static str,
    icon: IconName,
    /// Marks the shell switcher (`data-shell-switch`).
    #[prop(optional)]
    switcher: bool,
) -> impl IntoView {
    view! {
        <a
            href=href
            title=label
            data-shell-switch=switcher.then_some("")
            class=ACTION
        >
            <Icon name=icon size=16 class="shrink-0"/>
            <span class="sr-only lg:not-sr-only">{label}</span>
        </a>
    }
}

/// The top bar of the `kind` shell for `user`. `org_name` is the
/// organization shown on the left; when absent, the name of the shell's
/// brand ([`ShellBrand`], which follows a save of the settings), and
/// [`DEFAULT_ORG_NAME`] when that is absent or blank too.
#[component]
pub fn TopBar(
    /// The signed-in user (name, role, navigation).
    user: AuthUser,
    /// What the signed-in user holds (navigation, actions).
    held: Held,
    /// The shell (collaborator app by default).
    #[prop(optional)]
    kind: ShellKind,
    /// Name of the user's organization.
    #[prop(optional, into)]
    org_name: Option<String>,
) -> impl IntoView {
    let shell_name = ShellBrand::current().map(ShellBrand::name);
    let org_name = Signal::derive(move || {
        org_name
            .clone()
            .or_else(|| shell_name.map(|name| name.get()))
            .filter(|name| !name.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_ORG_NAME.to_string())
    });
    let org_initial = move || {
        org_name.with(|name| {
            name.trim()
                .chars()
                .next()
                .unwrap_or('N')
                .to_uppercase()
                .to_string()
        })
    };
    let display_name = user
        .employee_full_name
        .clone()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| user.email.clone());
    let badge = (kind == ShellKind::Admin).then(|| {
        view! {
            <span
                data-admin-badge=""
                class="shrink-0 rounded-pill bg-sidebar-admin px-2 py-0.5 text-xs font-semibold text-sidebar-admin-ink"
            >
                "Admin"
            </span>
        }
    });
    let console = held.has(Permission::Console);
    let home = match kind {
        ShellKind::Collab => PANEL_HOME,
        ShellKind::Admin => ADMIN_HOME,
    };
    // Who enters the console: Usuarios is where people are added.
    let invite = console.then(|| {
        view! {
            <TopBarAction
                href=ADMIN_USERS_ROUTE
                label="Invitar personas"
                icon=IconName::UserPlus
            />
        }
    });
    let switcher = kind.switcher(&held).map(|(href, label, icon)| {
        view! { <TopBarAction href label icon switcher=true/> }
    });
    // The app's bar carries the quick punch of the day: start or end the
    // shift from any screen (S4), with the counter ticking while it runs.
    // The console keeps its own actions and does not punch; nor does who
    // does not hold `reloj.fichar`.
    let jornada = (kind == ShellKind::Collab && held.has(Permission::Clock))
        .then(|| view! { <ShiftPunch route=shell_route()/> });

    view! {
        <header class="sticky top-0 z-30 flex h-topbar w-full shrink-0 items-center justify-between gap-2 border-b border-line bg-surface px-2 sm:gap-4 sm:px-4">
            <div class="flex min-w-0 items-center gap-1 sm:gap-2.5">
                <MobileNav items=kind.items_for(user.role, &held)/>
                <RailToggle/>
                <a
                    href=home
                    data-org-name=""
                    aria-label=move || format!("{}, ir al inicio", org_name.get())
                    class="flex min-w-0 items-center gap-3 rounded-control focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600"
                >
                    <span
                        aria-hidden="true"
                        class="flex size-9 shrink-0 items-center justify-center rounded-control bg-brand-600 text-lg font-bold text-on-brand"
                    >
                        {org_initial}
                    </span>
                    // Below `sm` only the mark shows (artboard 02); the
                    // link's label still names the organization.
                    <span aria-hidden="true" class="hidden truncate text-lg font-semibold text-ink sm:block">
                        {org_name}
                    </span>
                </a>
                {badge}
            </div>
            <div class="flex shrink-0 items-center gap-1 sm:gap-2">
                {invite}
                {switcher}
                {jornada}
                <NotificationBell/>
                <AvatarMenu name=display_name role_label=user.role.label()/>
            </div>
        </header>
    }
}

// ---------------------------------------------------------------------------
// Quick punch of the day (S4 of `odd/tasks/asistencia.md`)
// ---------------------------------------------------------------------------

/// Classes of the idle state: the compact brand button that starts the day,
/// the same colors as the kit's primary [`Button`](crate::ui::Button).
const START: &str = "inline-flex h-10 shrink-0 items-center justify-center gap-1.5 \
    whitespace-nowrap rounded-control border border-transparent bg-brand-600 px-2 text-sm sm:px-3 \
    font-semibold text-on-brand transition-colors hover:bg-brand-700 \
    disabled:cursor-not-allowed disabled:opacity-60 focus-visible:outline-2 \
    focus-visible:outline-offset-2 focus-visible:outline-brand-600";

/// Classes of the chip while the shift runs: the danger tone over the
/// surface, with tabular numerals so the ticking time never shifts the bar.
const CHIP_RUNNING: &str = "inline-flex h-10 shrink-0 items-center gap-1.5 whitespace-nowrap \
    rounded-control border border-danger bg-surface px-2 text-sm sm:px-3 font-semibold tabular-nums \
    text-danger-fg transition-colors hover:bg-danger-subtle disabled:cursor-not-allowed \
    disabled:opacity-60 focus-visible:outline-2 focus-visible:outline-offset-2 \
    focus-visible:outline-brand-600";

/// The same chip while the shift is paused: the warning tone, and the counter
/// holding still.
const CHIP_PAUSED: &str = "inline-flex h-10 shrink-0 items-center gap-1.5 whitespace-nowrap \
    rounded-control border border-warning bg-surface px-2 text-sm sm:px-3 font-semibold tabular-nums \
    text-warning-fg transition-colors hover:bg-warning-subtle disabled:cursor-not-allowed \
    disabled:opacity-60 focus-visible:outline-2 focus-visible:outline-offset-2 \
    focus-visible:outline-brand-600";

/// What the quick punch offers for a phase of the clock: the brand button
/// while the day is idle, and the chip that ends the shift while it is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PunchFace {
    /// Idle: "Arrancar jornada".
    Start,
    /// Counting: the live chip.
    Running,
    /// Paused: the same chip, holding still.
    Paused,
}

impl PunchFace {
    /// The face of a phase of the clock.
    const fn of(phase: ClockPhase) -> Self {
        match phase {
            ClockPhase::Idle => Self::Start,
            ClockPhase::Running => Self::Running,
            ClockPhase::Paused => Self::Paused,
        }
    }

    /// The action the control sends when it is pressed: the chip always ends
    /// the shift, in both of its states.
    const fn action(self) -> ClockAction {
        match self {
            Self::Start => ClockAction::Start,
            Self::Running | Self::Paused => ClockAction::Stop,
        }
    }
}

/// What the bar shows once the server answered: the Reloj's message when it
/// worked, and the refusal itself when it did not.
#[derive(Clone, Debug, PartialEq, Eq)]
enum PunchAnswer {
    /// It worked: the title and the help line of the message.
    Done(&'static str, &'static str),
    /// It was refused: the text the server sent, for the alert under the bar.
    Refused(String),
}

/// The answer of a clock action, in the bar's terms (same messages as the
/// Reloj: one table of copy for both, [`ClockAction::toast`]).
fn punch_answer(action: ClockAction, result: &Result<(), ServerFnError>) -> PunchAnswer {
    match result {
        Ok(()) => {
            let (title, help) = action.toast();
            PunchAnswer::Done(title, help)
        }
        Err(err) => PunchAnswer::Refused(refusal_text(err)),
    }
}

/// What the bar shows once the clock is read: the state the server sent, or
/// today's link when there is nothing to punch for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PunchState {
    /// No legajo, or the state could not be read: nothing is added to the bar.
    Unavailable,
    /// The clock the server sent: its phase and the counter's snapshot.
    Clock { phase: ClockPhase, worked_secs: i64 },
}

impl PunchState {
    /// The state of the clock the server sent.
    const fn from_clock(today: &TodayClock) -> Self {
        Self::Clock {
            phase: today.phase,
            worked_secs: today.worked_secs,
        }
    }
}

/// The state the bar shows for the server's answer: a person without a
/// legajo, or whose state cannot be read, has nothing to punch for.
fn punch_state(clock: Result<TodayClock, ServerFnError>) -> PunchState {
    match clock {
        Ok(today) => PunchState::from_clock(&today),
        Err(_) => PunchState::Unavailable,
    }
}

/// The punch area of the bar: the link to Asistencia for a person who cannot
/// punch, and the quick punch otherwise.
#[component]
fn PunchArea(
    state: PunchState,
    /// A request is on its way: the control waits for it.
    busy: RwSignal<bool>,
    /// What a press sends.
    on: Callback<ClockAction>,
) -> impl IntoView {
    match state {
        PunchState::Unavailable => view! {
            <TopBarAction href=ATTENDANCE_ROUTE label="Iniciar jornada" icon=IconName::Clock/>
        }
        .into_any(),
        PunchState::Clock { phase, worked_secs } => view! {
            <PunchControl phase worked_secs busy on/>
        }
        .into_any(),
    }
}

/// The control of the quick punch: the brand button while the day is idle and
/// the chip with the counter while the shift is open. The chip ticks on the
/// shared timer ([`live_secs`]) while it runs, and holds still while paused.
///
/// It is one real `<button>`, so it is reachable and operable by keyboard, and
/// its accessible name says what pressing it does ("Detener la jornada:
/// 05h 12m 47s"). The ticking value is `aria-live="off"`: a counter that
/// changes every second would otherwise chat at a screen reader.
#[component]
fn PunchControl(
    phase: ClockPhase,
    /// Worked seconds at the instant of the server snapshot.
    worked_secs: i64,
    busy: RwSignal<bool>,
    on: Callback<ClockAction>,
) -> impl IntoView {
    let face = PunchFace::of(phase);
    let total = live_secs(worked_secs, face == PunchFace::Running);
    // The seconds show from `sm`: a phone has no room for them.
    let text = move || {
        view! {
            {format::hm(total.get())}
            <span class="hidden sm:inline">{format!(" {}", format::secs(total.get()))}</span>
        }
    };
    let stamp = move || iso_duration(total.get());
    let press = move |_| on.run(face.action());
    let disabled = move || busy.get();

    match face {
        PunchFace::Start => view! {
            <button
                type="button"
                data-punch="start"
                title="Arrancar jornada"
                class=START
                disabled=disabled
                on:click=press
            >
                <Icon name=IconName::Play size=16 class="shrink-0"/>
                <span class="sr-only sm:not-sr-only">"Arrancar jornada"</span>
            </button>
        }
        .into_any(),
        PunchFace::Running => view! {
            <button
                type="button"
                data-punch="running"
                title="Detener la jornada desde acá"
                class=CHIP_RUNNING
                disabled=disabled
                on:click=press
            >
                <Icon name=IconName::Square size=14 class="shrink-0"/>
                <span class="sr-only">"Detener la jornada: "</span>
                <time data-punch-time="" aria-live="off" datetime=stamp>
                    {text}
                </time>
            </button>
        }
        .into_any(),
        PunchFace::Paused => view! {
            <button
                type="button"
                data-punch="paused"
                title="Detener la jornada desde acá"
                class=CHIP_PAUSED
                disabled=disabled
                on:click=press
            >
                <Icon name=IconName::Pause size=14 class="shrink-0"/>
                <span class="sr-only">"Detener la jornada en pausa: "</span>
                <time data-punch-time="" aria-live="off" datetime=stamp>
                    {text}
                </time>
            </button>
        }
        .into_any(),
    }
}

/// The quick punch of the app's top bar: the live counter while the shift
/// runs, and the one control that starts or ends it from any screen.
///
/// The clock is a `Resource` the server streams with the page (so every page
/// hydrates with it), read again on every navigation and after every action,
/// as the bell does with its count. Its data key carries the revision of the
/// shell ([`ClockRevision`]), which the Reloj page carries too: an action in
/// either place refreshes both. A `Transition` keeps the control on screen
/// while the clock is re-read; before the first answer — and for a person who
/// cannot punch — the area is today's link to Asistencia.
#[component]
fn ShiftPunch(
    /// The path of the page on screen: moving to another page re-reads the
    /// clock, so the chip never shows a state another page has already left.
    #[prop(into)]
    route: Signal<String>,
) -> impl IntoView {
    // The revision of the shell: bumped after every action, here or in the
    // Reloj page, so both read the clock again.
    let revision = ClockRevision::get();
    let busy = RwSignal::new(false);
    // The last refusal, shown under the bar.
    let error = RwSignal::new(None::<String>);
    // The messages of the bar's actions, mounted with the shell.
    let toasts = Toasts::new();
    let clock = Resource::new(
        move || (route.get(), revision.revision()),
        |_| clock_state(),
    );
    // A refusal belongs to the page where it was tried: moving on clears it
    // (the bell closes its panel the same way, and runs in the browser only).
    Effect::new(move |previous: Option<String>| {
        let path = route.get();
        if previous.is_some_and(|previous| previous != path) {
            let _ = error.try_set(None);
        }
        path
    });
    let on = Callback::new(move |action: ClockAction| {
        if busy.get_untracked() {
            return;
        }
        let _ = error.try_set(None);
        let _ = busy.try_set(true);
        spawn_local(async move {
            let result = action.send().await;
            // This area outlives the answers (the shell keeps it), but the
            // request may still be in flight when it goes away.
            let _ = busy.try_set(false);
            match punch_answer(action, &result) {
                PunchAnswer::Done(title, help) => toasts.push(title, Some(help.to_owned())),
                PunchAnswer::Refused(text) => {
                    let _ = error.try_set(Some(text));
                }
            }
            // Both answers send the bar back to the server: on success to
            // show the new state, on a refusal to show the one it has. The
            // revision is the shell's, so the Reloj page re-reads its clock
            // too.
            revision.bump();
        });
    });

    view! {
        <Transition fallback=move || {
            view! { <PunchArea state=PunchState::Unavailable busy on/> }
        }>
            {move || {
                Suspend::new(async move {
                    let state = punch_state(clock.await);
                    view! { <PunchArea state busy on/> }
                })
            }}
        </Transition>
        {move || {
            error
                .get()
                .map(|text| {
                    view! {
                        <p
                            role="alert"
                            data-punch-error=""
                            class="absolute top-full right-4 z-40 mt-2 max-w-80 rounded-card border border-line bg-danger-subtle px-4 py-3 text-sm text-danger-fg shadow-overlay"
                        >
                            {text}
                        </p>
                    }
                })
        }}
        <ToastRegion toasts/>
    }
}

/// Classes of the menu panel (below the trigger, right-aligned).
const MENU: &str = "absolute top-full right-0 z-40 mt-1 flex min-w-48 flex-col \
    rounded-control border border-line bg-surface py-1 shadow-overlay";

/// Classes of a menu item.
const ITEM: &str = "flex w-full items-center gap-2 px-3 py-2 text-left text-sm font-medium \
    whitespace-nowrap text-ink outline-none hover:bg-surface-muted focus-visible:bg-surface-muted";

/// Classes of the trigger (`<summary>`, without its default marker).
const TRIGGER: &str = "flex cursor-pointer list-none items-center gap-2 rounded-pill p-1 sm:pr-2 \
    text-ink hover:bg-surface-muted [&::-webkit-details-marker]:hidden \
    focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600";

/// The key a keyboard event reports (`"ArrowDown"`, `"Escape"`, …).
fn pressed(event: &leptos::ev::KeyboardEvent) -> String {
    web_sys::KeyboardEvent::key(event)
}

/// Avatar menu of the user: "Mi perfil" (link to the employee file) and
/// "Salir" (the same logout `ActionForm` as before).
///
/// It is a native disclosure (`<details>`/`<summary>`), so it opens, and
/// "Salir" submits its form, without JavaScript: before hydration or if the
/// WASM bundle fails, a plain `POST` signs the user out (L13 advisory). The
/// browser exposes the open state of the summary (`aria-expanded`) itself,
/// and the items stay in the tab order. Once hydrated it adds the keyboard
/// of the former menu button: ArrowDown/ArrowUp on the trigger open it on
/// the first/last item, the arrows and Home/End move between the items,
/// Escape closes it and returns the focus to the trigger, and moving the
/// focus or pressing the pointer outside closes it.
#[component]
fn AvatarMenu(name: String, role_label: &'static str) -> impl IntoView {
    let root = NodeRef::<html::Details>::new();
    let trigger = NodeRef::<html::Summary>::new();
    let profile = NodeRef::<html::A>::new();
    let logout = NodeRef::<html::Button>::new();
    let logout_action = ServerAction::<Logout>::new();

    let is_open = move || root.get_untracked().is_some_and(|menu| menu.open());
    let set_open = move |open: bool| {
        if let Some(menu) = root.get_untracked() {
            menu.set_open(open);
        }
    };
    // 0 = "Mi perfil", 1 = "Salir".
    let focus_item = move |index: usize| {
        let element: Option<web_sys::HtmlElement> = if index == 0 {
            profile.get_untracked().map(|a| a.unchecked_into())
        } else {
            logout.get_untracked().map(|b| b.unchecked_into())
        };
        if let Some(element) = element {
            let _ = element.focus();
        }
    };
    let open_at = move |index: usize| {
        set_open(true);
        request_animation_frame(move || focus_item(index));
    };
    let close = move |restore_focus: bool| {
        set_open(false);
        if restore_focus {
            if let Some(trigger) = trigger.get_untracked() {
                let _ = trigger.focus();
            }
        }
    };
    let focused_index = move || {
        let active = document().active_element();
        let on_logout = logout
            .get_untracked()
            .is_some_and(|b| active.as_ref() == Some(b.unchecked_ref::<web_sys::Element>()));
        usize::from(on_logout)
    };
    let contains = move |node: Option<web_sys::Node>| {
        root.get_untracked()
            .is_some_and(|menu| menu.contains(node.as_ref()))
    };

    // Close on a pointer press outside (browser only).
    Effect::new(move |_| {
        let handle = window_event_listener(leptos::ev::pointerdown, move |ev| {
            if is_open() && !contains(ev.target().and_then(|t| t.dyn_into().ok())) {
                set_open(false);
            }
        });
        on_cleanup(move || handle.remove());
    });

    let on_trigger_keydown = move |ev: leptos::ev::KeyboardEvent| match pressed(&ev).as_str() {
        "ArrowDown" => {
            ev.prevent_default();
            open_at(0);
        }
        "ArrowUp" => {
            ev.prevent_default();
            open_at(1);
        }
        "Escape" if is_open() => {
            ev.prevent_default();
            close(true);
        }
        _ => {}
    };
    let on_menu_keydown = move |ev: leptos::ev::KeyboardEvent| match pressed(&ev).as_str() {
        "Escape" => {
            ev.prevent_default();
            ev.stop_propagation();
            close(true);
        }
        // Two items: either arrow moves to the other one.
        "ArrowDown" | "ArrowUp" => {
            ev.prevent_default();
            focus_item(1 - focused_index());
        }
        "Home" | "PageUp" => {
            ev.prevent_default();
            focus_item(0);
        }
        "End" | "PageDown" => {
            ev.prevent_default();
            focus_item(1);
        }
        _ => {}
    };
    // Tab (or any focus move) out of the menu closes it.
    let on_focusout = move |ev: leptos::ev::FocusEvent| {
        let next = ev.related_target().and_then(|t| t.dyn_into().ok());
        if next.is_some() && !contains(next) {
            set_open(false);
        }
    };

    view! {
        <details node_ref=root class="relative" on:focusout=on_focusout>
            <summary
                node_ref=trigger
                id=USER_MENU_TRIGGER_ID
                aria-controls=USER_MENU_ID
                aria-label=format!("Menú de {name}")
                title=name.clone()
                class=TRIGGER
                on:keydown=on_trigger_keydown
            >
                <Avatar name=name.clone() size=AvatarSize::Sm decorative=true/>
                <span class="hidden text-left leading-tight md:block">
                    <span class="block max-w-48 truncate text-sm font-medium">{name.clone()}</span>
                    <span class="block text-xs text-ink-muted">{role_label}</span>
                </span>
                <Icon
                    name=IconName::ChevronDown
                    size=16
                    class="hidden shrink-0 text-ink-muted sm:block"
                />
            </summary>
            <div
                id=USER_MENU_ID
                aria-labelledby=USER_MENU_TRIGGER_ID
                class=MENU
                on:keydown=on_menu_keydown
            >
                <a href=PROFILE_ROUTE node_ref=profile class=ITEM on:click=move |_| set_open(false)>
                    <Icon name=IconName::User size=16 class="shrink-0"/>
                    "Mi perfil"
                </a>
                <ActionForm action=logout_action>
                    <button type="submit" node_ref=logout class=ITEM>
                        <Icon name=IconName::LogOut size=16 class="shrink-0"/>
                        "Salir"
                    </button>
                </ActionForm>
            </div>
        </details>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds and renders inside a reactive owner, as SSR does.
    fn render<V: IntoView>(view: impl FnOnce() -> V) -> String {
        Owner::new().with(|| view().into_view().to_html())
    }

    /// The clock of a fixed day: no test reads a clock.
    fn today(phase: ClockPhase, worked_secs: i64) -> TodayClock {
        TodayClock {
            today: chrono::NaiveDate::from_ymd_opt(2026, 3, 10).unwrap(),
            phase,
            worked_secs,
            paused_secs: 0,
            entry: None,
            exit: None,
            paused_since: None,
            shift: None,
            server_now: chrono::DateTime::from_timestamp(0, 0).unwrap(),
        }
    }

    /// The punch area in `state`, with an action that records nothing.
    fn punch(state: PunchState) -> String {
        render(|| {
            view! {
                <PunchArea state busy=RwSignal::new(false) on=Callback::new(|_| {})/>
            }
        })
    }

    #[test]
    fn the_bar_reads_again_on_every_navigation_of_its_shells_only() {
        Owner::new().with(|| {
            let path = RwSignal::new("/panel".to_owned());
            let route = within_shell(Memo::new(move |_| path.get()));
            for page in ["/panel", "/panel/legajo", "/admin", "/admin/usuarios"] {
                path.set(page.to_owned());
                assert_eq!(route.get_untracked(), page);
            }
            // Signed out: nothing changed for the bar.
            for page in ["/acceso", "/", "/paneles"] {
                path.set(page.to_owned());
                assert_eq!(route.get_untracked(), "/admin/usuarios", "{page}");
            }
        });
    }

    #[test]
    fn the_running_chip_shows_the_live_time_in_the_danger_tone() {
        // 5 h 12 min 47 s: the value the server's snapshot carries.
        let html = punch(PunchState::Clock {
            phase: ClockPhase::Running,
            worked_secs: 5 * 3600 + 12 * 60 + 47,
        });

        // One real button, so it is reachable and operable by keyboard.
        assert!(html.starts_with("<button"), "{html}");
        assert!(html.contains(r#"type="button""#), "{html}");
        assert!(html.contains(r#"data-punch="running""#), "{html}");
        // The counter of the server, in tabular numerals so the ticking
        // never shifts the layout of the bar.
        assert!(html.contains(">05h 12m<"), "{html}");
        assert!(html.contains("> 47s</span>"), "{html}");
        assert!(html.contains("tabular-nums"), "{html}");
        assert!(html.contains(r#"datetime="PT5H12M47S""#), "{html}");
        // A border and the danger tone, as in the reference.
        assert!(html.contains("border-danger"), "{html}");
        assert!(html.contains("text-danger-fg"), "{html}");
        // The stop affordance lives in the same control.
        assert!(html.contains(r#"data-icon="square""#), "{html}");
        assert!(
            html.contains(r#"title="Detener la jornada desde acá""#),
            "{html}"
        );
        assert!(html.contains(">Detener la jornada: <"), "{html}");
        // A timer that ticks every second never chats at a screen reader.
        assert!(html.contains(r#"aria-live="off""#), "{html}");
        // A visible focus ring.
        assert!(html.contains("focus-visible:outline-2"), "{html}");
        assert!(html.contains("focus-visible:outline-offset-2"), "{html}");
        // A press ends the shift.
        assert_eq!(
            PunchFace::of(ClockPhase::Running).action(),
            ClockAction::Stop
        );
    }

    #[test]
    fn the_paused_chip_holds_the_counter_in_the_warning_tone() {
        let html = punch(PunchState::Clock {
            phase: ClockPhase::Paused,
            worked_secs: 3 * 3600 + 20 * 60,
        });

        assert!(html.starts_with("<button"), "{html}");
        assert!(html.contains(r#"data-punch="paused""#), "{html}");
        assert!(html.contains("border-warning"), "{html}");
        assert!(html.contains("text-warning-fg"), "{html}");
        assert!(!html.contains("border-danger"), "{html}");
        // Holding still: the pause is already outside the worked time.
        assert!(html.contains(">03h 20m<"), "{html}");
        assert!(html.contains("> 00s</span>"), "{html}");
        assert!(html.contains(r#"data-icon="pause""#), "{html}");
        assert!(html.contains(">Detener la jornada en pausa: <"), "{html}");
        assert!(html.contains(r#"aria-live="off""#), "{html}");
        // The same control ends the shift while it is paused.
        assert_eq!(
            PunchFace::of(ClockPhase::Paused).action(),
            ClockAction::Stop
        );
    }

    #[test]
    fn the_idle_day_offers_the_compact_brand_button() {
        let html = punch(PunchState::Clock {
            phase: ClockPhase::Idle,
            worked_secs: 0,
        });

        assert!(html.starts_with("<button"), "{html}");
        assert!(html.contains(r#"data-punch="start""#), "{html}");
        assert!(html.contains(">Arrancar jornada<"), "{html}");
        // The brand's filled button, with the play icon.
        assert!(html.contains("bg-brand-600"), "{html}");
        assert!(html.contains(r#"data-icon="play""#), "{html}");
        assert!(html.contains("h-10"), "{html}");
        // Idle means no counter at all.
        assert!(!html.contains("data-punch-time"), "{html}");
        assert_eq!(PunchFace::of(ClockPhase::Idle).action(), ClockAction::Start);
    }

    #[test]
    fn a_person_without_a_legajo_sees_the_bar_as_it_was() {
        // The state the server answers with when there is no legajo to punch
        // for (or the state cannot be read).
        assert_eq!(
            punch_state(Err(ServerFnError::ServerError(
                "El legajo no existe.".to_owned()
            ))),
            PunchState::Unavailable
        );
        let html = punch(PunchState::Unavailable);

        // Exactly today's link to Asistencia, and nothing else.
        assert!(html.starts_with("<a "), "{html}");
        assert!(html.contains(r#"href="/panel/asistencia""#), "{html}");
        assert!(html.contains(">Iniciar jornada<"), "{html}");
        assert!(html.contains(r#"data-icon="clock""#), "{html}");
        assert!(!html.contains("data-punch"), "{html}");
        assert!(!html.contains("Arrancar jornada"), "{html}");
    }

    #[test]
    fn an_action_in_the_page_leaves_the_bar_of_a_person_without_a_legajo_identical() {
        let (before, after) = Owner::new().with(|| {
            // The revision of the shell: the clocks on screen read it.
            ClockRevision::provide();
            let bar = ClockRevision::get();
            let before = punch(PunchState::Unavailable);
            // Somebody acts in the Reloj page (or anywhere else in the bar).
            bar.bump();
            let after = punch(PunchState::Unavailable);
            (before, after)
        });

        // Without a legajo there is no clock to read, so the bar does not
        // change: today's link, exactly as before.
        assert_eq!(before, after);
        assert!(before.starts_with("<a "), "{before}");
        assert!(before.contains(">Iniciar jornada<"), "{before}");
    }

    #[test]
    fn the_bar_reads_the_phase_and_the_counter_of_the_server() {
        assert_eq!(
            punch_state(Ok(today(ClockPhase::Running, 4000))),
            PunchState::Clock {
                phase: ClockPhase::Running,
                worked_secs: 4000,
            }
        );
        assert_eq!(
            punch_state(Ok(today(ClockPhase::Idle, 0))),
            PunchState::Clock {
                phase: ClockPhase::Idle,
                worked_secs: 0,
            }
        );
    }

    #[test]
    fn a_working_action_leaves_the_message_of_the_reloj() {
        assert_eq!(
            punch_answer(ClockAction::Start, &Ok(())),
            PunchAnswer::Done("Arrancaste el reloj", "Tu marcaje se registró.")
        );
        assert_eq!(
            punch_answer(ClockAction::Stop, &Ok(())),
            PunchAnswer::Done("Detuviste el reloj", "El total del día quedó guardado.")
        );
    }

    #[test]
    fn a_refusal_shows_the_message_the_server_sent() {
        assert_eq!(
            punch_answer(
                ClockAction::Stop,
                &Err(ServerFnError::ServerError(
                    crate::attendance::clock::NO_OPEN_SHIFT.to_owned()
                ))
            ),
            PunchAnswer::Refused("No tenés una jornada abierta.".to_owned())
        );
    }
}
