//! The wall composer: viewer, audience, reach, text and Publicar.
//!
//! Only controls backed by Nexo today (S5): no attachments, GIF, poll or
//! scheduling, and the reach is a number, not a "who" list.

use leptos::prelude::*;

use crate::comms::CreatePost;
use crate::employees::Department;
use crate::ui::{Avatar, Button, ButtonType, Icon, IconName};

/// The composer card. Publishes `kind=post` through the existing
/// `create_post`, then clears the text and bumps `refresh`.
#[component]
pub(super) fn Composer(
    viewer: super::data::Viewer,
    departments: Vec<Department>,
    /// Selected department id ("" = toda la comunidad).
    audience: RwSignal<String>,
    reach: Resource<Result<i64, ServerFnError>>,
    refresh: RwSignal<i64>,
) -> impl IntoView {
    let create = ServerAction::<CreatePost>::new();
    let result = create.value();
    let pending = create.pending();
    let body = RwSignal::new(String::new());

    // On success: empty the field, re-fetch the feed, forget the result so
    // it does not fire again.
    Effect::new(move |_| {
        if let Some(Ok(_)) = result.get() {
            result.set(None);
            body.set(String::new());
            refresh.set(refresh.get_untracked() + 1);
        }
    });

    let first_name = viewer
        .name
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_string();
    let placeholder = if first_name.contains('@') || first_name.is_empty() {
        "¿Qué querés compartir?".to_string()
    } else {
        format!("¿Qué querés compartir, {first_name}?")
    };
    let blank = Signal::derive(move || body.with(|text| text.trim().is_empty()) || pending.get());

    view! {
        <section
            data-muro="composer"
            aria-label="Nueva publicación"
            class="mt-6 rounded-card border border-line bg-surface p-4"
        >
            <ActionForm action=create>
                // The wall always publishes kind='post'.
                <input type="hidden" name="kind" value="post"/>
                <div class="flex items-start gap-2">
                    <Avatar name=viewer.name.clone() decorative=true/>
                    <div class="min-w-0 flex-1">
                        <p class="text-base font-semibold text-ink">{viewer.name.clone()}</p>
                        <label for="muro-audiencia" class="sr-only">"Audiencia"</label>
                        <select
                            id="muro-audiencia"
                            name="department_id"
                            on:change=move |ev| audience.set(event_target_value(&ev))
                            prop:value=move || audience.get()
                            class="mt-0.5 h-6 max-w-full cursor-pointer rounded-pill border border-brand-100 bg-brand-50 px-2 text-xs font-semibold text-brand-700 transition-colors hover:bg-brand-100 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-brand-600"
                        >
                            <option value="">"Toda la comunidad"</option>
                            {departments
                                .into_iter()
                                .map(|department| view! {
                                    <option value=department.id.to_string()>{department.name}</option>
                                })
                                .collect_view()}
                        </select>
                    </div>
                    <Transition fallback=|| view! { <ReachLine reach=Reach::Loading/> }>
                        {move || Suspend::new(async move {
                            let reach = match reach.await {
                                Ok(count) => Reach::Count(count),
                                Err(_) => Reach::Unavailable,
                            };
                            view! { <ReachLine reach/> }
                        })}
                    </Transition>
                </div>
                <label for="muro-texto" class="sr-only">"Escribí tu publicación"</label>
                <textarea
                    id="muro-texto"
                    name="body"
                    rows="1"
                    maxlength="2000"
                    bind:value=body
                    placeholder=placeholder
                    class="mt-2 block min-h-11.5 max-h-60 w-full resize-none rounded-control border border-line-strong bg-surface px-3 py-2.5 text-base leading-6 text-ink field-sizing-content placeholder:text-ink-subtle focus-visible:border-brand-600 focus-visible:outline-2 focus-visible:outline-offset-0 focus-visible:outline-brand-600"
                >
                    {body.get_untracked()}
                </textarea>
                <div class="mt-3 flex items-center justify-end gap-3">
                    {move || match result.get() {
                        Some(Err(err)) => view! {
                            <p role="alert" class="mr-auto text-sm text-danger-fg">{err.to_string()}</p>
                        }
                        .into_any(),
                        _ => ().into_any(),
                    }}
                    <Button kind=ButtonType::Submit disabled=blank class="h-11.5! min-w-26">
                        "Publicar"
                    </Button>
                </div>
            </ActionForm>
        </section>
    }
}

/// State of the audience reach query.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reach {
    Loading,
    Count(i64),
    /// The query failed: say so instead of loading forever.
    Unavailable,
}

/// "Alcance: N" (people the audience reaches); "…" while loading;
/// "Alcance no disponible" when the query failed.
#[component]
fn ReachLine(reach: Reach) -> impl IntoView {
    let text = match reach {
        Reach::Count(count) => format!("Alcance: {count}"),
        Reach::Loading => "Alcance: …".to_string(),
        Reach::Unavailable => "Alcance no disponible".to_string(),
    };
    // Screen readers hear the unit the number stands for.
    let unit = match reach {
        Reach::Count(1) => Some(" persona"),
        Reach::Count(_) => Some(" personas"),
        _ => None,
    };
    let (icon, tone) = match reach {
        Reach::Unavailable => (IconName::TriangleAlert, "text-danger-fg"),
        _ => (IconName::Users, "text-brand-700"),
    };
    view! {
        <p
            data-muro="reach"
            class=format!(
                "inline-flex shrink-0 items-center gap-1.5 pt-1 text-sm font-semibold tabular-nums {tone}",
            )
        >
            <Icon name=icon size=16/>
            <span>{text}</span>
            {unit.map(|unit| view! { <span class="sr-only">{unit}</span> })}
        </p>
    }
}

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;

    fn render(reach: Reach) -> String {
        Owner::new().with(|| view! { <ReachLine reach/> }.into_view().to_html())
    }

    #[test]
    fn reach_line_tells_loading_count_and_failure_apart() {
        let loading = render(Reach::Loading);
        assert!(loading.contains(">Alcance: …<"), "{loading}");

        let count = render(Reach::Count(14));
        assert!(count.contains(">Alcance: 14<"), "{count}");
        assert!(count.contains(" personas<"), "{count}");

        // A failed query says so instead of loading forever.
        let failed = render(Reach::Unavailable);
        assert!(failed.contains(">Alcance no disponible<"), "{failed}");
        assert!(!failed.contains("…"), "{failed}");
        assert!(!failed.contains("personas"), "{failed}");
    }
}
