//! `/panel/personas/<id>`: the public profile (T3 of
//! `odd/tasks/personas.md`), after `design/personas/02-perfil-publico.html`
//! and built with [`crate::ui`]: the way back to the directory, the header
//! (the brand band, the avatar, the name, the position and área, the
//! seniority and the birthday, the organigrama and the e-mail), and the
//! cards "Trabajo", "Datos" and, when there is any, "Segmentación" with the
//! axes of the company's own the reader may see (T4 of
//! `odd/tasks/segmentacion.md`). One's own profile says that this is how
//! the colleagues see it (but for what a lock marks) and leads to "Mi
//! legajo" instead of an e-mail to oneself; nothing here edits anything.
//! Whoever the reader may not see gets "No encontramos a esta persona".

use leptos::prelude::*;
use leptos_router::hooks::use_params_map;

use super::profile::{person_profile, profile_href, PublicProfile};
use super::{NO_POSITION, PAGE_HREF};
use crate::attendance::clock::refusal_text;
use crate::permissions::roles::DENIED;
use crate::permissions::{held, Permission};
use crate::segments::profile_card::PublicSegments;
use crate::segments::{public_segments, PersonSegment, Visibility};
use crate::shell::nav::{ORG_CHART_ROUTE, OWN_LEGAJO_ROUTE};
use crate::ui::{
    Avatar, AvatarSize, Button, ButtonVariant, Icon, IconButton, IconName, PageHeader, Skeleton,
    SkeletonKind,
};

const NO_AREA: &str = "Sin área";

const ALERT: &str = "mt-4 rounded-control bg-danger-subtle px-4 py-3 text-sm text-danger-fg";
const CARD: &str = "rounded-card border border-line bg-surface shadow-card";
const KV: &str =
    "mt-4 grid grid-cols-1 gap-y-0.5 text-sm sm:grid-cols-[9rem_1fr] sm:gap-x-4 sm:gap-y-3.5";
const DT: &str = "text-ink-muted";
const DD: &str = "mb-2.5 min-w-0 font-medium text-ink [overflow-wrap:anywhere] sm:mb-0";
const LINK: &str = "font-semibold text-brand-700 hover:underline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600";

/// Muted text for what is missing.
fn missing(text: &'static str) -> AnyView {
    view! { <span class="font-normal text-ink-muted">{text}</span> }.into_any()
}

/// The position or the área, or what says it is missing ("Sin puesto",
/// "Sin área"): the one place the header and the "Trabajo" card take it
/// from.
fn job_part(value: Option<&str>, absent: &'static str) -> AnyView {
    match value {
        Some(value) => value.to_owned().into_any(),
        None => missing(absent),
    }
}

/// "dd/mm/aaaa".
fn date(day: chrono::NaiveDate) -> String {
    day.format("%d/%m/%Y").to_string()
}

/// The page: the profile of the id in the URL, for whoever holds the
/// directory.
#[component]
pub fn PersonProfilePage() -> impl IntoView {
    let allowed = held().has(Permission::Directory);
    let org_chart = held().has(Permission::OrgChart);
    let params = use_params_map();
    let id = Memo::new(move |_| params.with(|params| params.get("id").unwrap_or_default()));
    // Who does not hold the directory is not asked about anybody.
    let data = Resource::new(
        move || id.get(),
        move |id| async move {
            if allowed {
                person_profile(id).await
            } else {
                Err(ServerFnError::new(DENIED))
            }
        },
    );
    let segments = Resource::new(
        move || id.get(),
        move |id| async move {
            if allowed {
                public_segments(id).await
            } else {
                Err(ServerFnError::new(DENIED))
            }
        },
    );
    let body = move || {
        if !allowed {
            return view! {
                <PageHeader title="Personas"/>
                <p role="alert" class=ALERT>{DENIED}</p>
            }
            .into_any();
        }
        view! {
            <a
                href=PAGE_HREF
                class="-ml-2 inline-flex h-8 items-center gap-1.5 rounded-control px-2 text-sm font-semibold text-brand-600 hover:bg-brand-50 focus-visible:outline-2 focus-visible:outline-brand-600"
            >
                <Icon name=IconName::ArrowLeft size=16/>
                "Directorio"
            </a>
            <Transition fallback=|| view! {
                <Skeleton kind=SkeletonKind::Card class="mt-3"/>
            }>
                {move || Suspend::new(async move {
                    let segments = segments.await;
                    match data.await {
                        Ok(Some(profile)) => view! { <Profile profile segments org_chart/> }.into_any(),
                        Ok(None) => view! { <NotFound/> }.into_any(),
                        Err(err) => view! {
                            <p role="alert" class=ALERT>{refusal_text(&err)}</p>
                        }
                        .into_any(),
                    }
                })}
            </Transition>
        }
        .into_any()
    };
    view! { <div data-personas="perfil" class="pb-6">{body()}</div> }
}

/// Somebody the reader may not see, or nobody at all.
#[component]
fn NotFound() -> impl IntoView {
    view! {
        <section data-perfil="no-encontrado" class=format!("{CARD} mt-3")>
            <div class="flex flex-col items-center px-6 py-12 text-center">
                <span class="mb-4 inline-flex size-14 items-center justify-center rounded-pill bg-brand-50 text-brand-600">
                    <Icon name=IconName::UserX size=28/>
                </span>
                <h1 class="text-base font-semibold text-ink">"No encontramos a esta persona"</h1>
                <p class="mt-1 max-w-sm text-sm text-ink-muted">
                    "Puede que el enlace esté mal o que la persona ya no forme parte de la organización."
                </p>
                <div class="mt-5">
                    <Button variant=ButtonVariant::Outline href=PAGE_HREF>"Ir al directorio"</Button>
                </div>
            </div>
        </section>
    }
}

/// The profile of one person.
#[component]
fn Profile(
    profile: PublicProfile,
    segments: Result<Option<Vec<PersonSegment>>, ServerFnError>,
    org_chart: bool,
) -> impl IntoView {
    let name = profile.full_name();
    let first = profile.first_name.clone();
    let own = profile.own;
    let locked = matches!(&segments, Ok(Some(segments)) if segments
        .iter()
        .any(|segment| segment.visibility != Visibility::Everyone));
    let segments = match segments {
        Ok(segments) => view! {
            <PublicSegments segments=segments.unwrap_or_default() own first_name=first.clone()/>
        }
        .into_any(),
        Err(err) => view! { <p role="alert" class=ALERT>{refusal_text(&err)}</p> }.into_any(),
    };
    let position = Some(profile.position.trim().to_owned()).filter(|p| !p.is_empty());
    let area = profile.area.clone();
    let job = match (position.as_deref(), area.as_deref()) {
        // Both there: one text.
        (Some(position), Some(area)) => format!("{position} · {area}").into_any(),
        (position, area) => view! {
            {job_part(position, NO_POSITION)}
            " · "
            {job_part(area, NO_AREA)}
        }
        .into_any(),
    };
    let birthday = profile.birthday.map(|birthday| birthday.text());
    let note = own.then(|| {
        view! {
            <p class="mt-4 flex items-start gap-3 rounded-control bg-info-subtle px-4 py-3 text-sm text-info-fg">
                <Icon name=IconName::Info size=20 class="shrink-0"/>
                <span>
                    {if locked {
                        "Así te ven tus compañeros, salvo lo que tiene candado. Si algún dato no es correcto, pedile a RR.HH. que lo actualice desde tu legajo. "
                    } else {
                        "Así te ven tus compañeros. Si algún dato no es correcto, pedile a RR.HH. que lo actualice desde tu legajo. "
                    }}
                    <a href=OWN_LEGAJO_ROUTE class="font-semibold underline">"Ver mi legajo"</a>
                </span>
            </p>
        }
    });
    let to_chart = org_chart.then(|| {
        let label = if own {
            "Verme en el organigrama".to_owned()
        } else {
            format!("Ver a {first} en el organigrama")
        };
        view! {
            <IconButton
                icon=IconName::Network
                label=label
                href=format!("{ORG_CHART_ROUTE}?persona={}", profile.id)
            />
        }
    });
    let mailto = format!("mailto:{}", profile.email);
    let to_mail = (!own).then(|| {
        view! {
            <IconButton
                icon=IconName::Mail
                label=format!("Escribirle un email a {first}")
                href=mailto.clone()
            />
        }
    });
    let to_legajo = own.then(|| {
        view! {
            <Button variant=ButtonVariant::Outline href=OWN_LEGAJO_ROUTE class="flex-1 sm:flex-none">
                <Icon name=IconName::User size=16/>
                "Ver mi legajo"
            </Button>
        }
    });
    let manager = match profile.manager.clone() {
        Some(manager) => {
            let name = manager.full_name();
            view! {
                <span class="flex items-center gap-2.5">
                    <Avatar name=name.clone() size=AvatarSize::Sm decorative=true/>
                    <a href=profile_href(manager.id) class=LINK>{name}</a>
                </span>
            }
            .into_any()
        }
        None => missing("Sin jefe directo"),
    };
    view! {
        {note}
        <section class=format!("{CARD} mt-3 overflow-hidden") aria-labelledby="perfil-nombre">
            <div class="h-20 bg-brand-600 sm:h-28" aria-hidden="true"></div>
            <div class="flex flex-col gap-2 px-4 pb-4 sm:flex-row sm:items-start sm:gap-5 sm:px-6 sm:pb-6">
                <Avatar
                    name=name.clone()
                    size=AvatarSize::Xxl
                    decorative=true
                    class="-mt-12 self-start rounded-pill ring-4 ring-surface"
                />
                <div class="min-w-0 flex-1 sm:pt-3">
                    <h1 id="perfil-nombre" class="text-2xl font-bold text-ink">{name.clone()}</h1>
                    <p class="text-ink-muted">{job}</p>
                    <p class="mt-2 flex flex-wrap gap-x-5 gap-y-1 text-sm text-ink-muted">
                        <span class="inline-flex items-center gap-1.5">
                            <Icon name=IconName::Briefcase size=16 class="shrink-0"/>
                            {profile.seniority.clone()}
                        </span>
                        {birthday.clone().map(|birthday| view! {
                            <span class="inline-flex items-center gap-1.5">
                                <Icon name=IconName::Cake size=16 class="shrink-0"/>
                                {format!("Cumple el {birthday}")}
                            </span>
                        })}
                    </p>
                </div>
                <div data-perfil="acciones" class="flex gap-2 pt-2 sm:pt-4">
                    {to_legajo}
                    {to_chart}
                    {to_mail}
                </div>
            </div>
        </section>
        <div class="mt-4 grid items-start gap-4 sm:mt-6 sm:grid-cols-2 sm:gap-6">
            <section class=format!("{CARD} p-5") aria-labelledby="perfil-trabajo">
                <h2 id="perfil-trabajo" class="text-base font-semibold text-ink">"Trabajo"</h2>
                <dl class=KV>
                    <dt class=DT>"Puesto"</dt>
                    <dd class=DD>{job_part(position.as_deref(), NO_POSITION)}</dd>
                    <dt class=DT>"Área"</dt>
                    <dd class=DD>{job_part(area.as_deref(), NO_AREA)}</dd>
                    <dt class=DT>"Jefe directo"</dt>
                    <dd class=DD>{manager}</dd>
                    <dt class=DT>"Sede"</dt>
                    <dd class=DD>{match profile.site.clone() { Some(site) => site.into_any(), None => missing("Sin cargar") }}</dd>
                </dl>
            </section>
            <section class=format!("{CARD} p-5") aria-labelledby="perfil-datos">
                <h2 id="perfil-datos" class="text-base font-semibold text-ink">"Datos"</h2>
                <dl class=KV>
                    <dt class=DT>"Email"</dt>
                    <dd class=DD><a href=mailto class=LINK>{profile.email.clone()}</a></dd>
                    <dt class=DT>"Fecha de ingreso"</dt>
                    <dd class=format!("{DD} tabular-nums")>{date(profile.hire_date)}</dd>
                    <dt class=DT>"Cumpleaños"</dt>
                    <dd class=DD>{match birthday { Some(birthday) => birthday.into_any(), None => missing("Sin cargar") }}</dd>
                </dl>
            </section>
            {segments}
        </div>
    }
}
