//! "Últimas importaciones": the latest confirmed sheets of the company
//! (date, author, sheet, rows), each one opening its rows in a
//! `<details>`, a native control that the keyboard opens and closes.

use leptos::prelude::*;

use super::panel::title;
use super::server::sheet_imports;
use super::types::{rows_text, SheetImport, IMPORTS_MAX};
use crate::ui::Card;
use crate::vacaciones::request::error_text;

const TITLE_ID: &str = "planillas-importaciones";

/// The card, fetched again whenever `refresh` changes (a confirm wrote).
#[component]
pub fn RecentImports(refresh: RwSignal<u64>) -> impl IntoView {
    let imports = Resource::new(move || refresh.get(), |_| sheet_imports());
    view! {
        <Transition fallback=|| view! { <ImportsList imports=Vec::new() loading=true/> }>
            {move || Suspend::new(async move {
                match imports.await {
                    Ok(imports) => view! { <ImportsList imports/> }.into_any(),
                    Err(err) => view! {
                        <p role="alert" class="rounded-card bg-danger-subtle px-4 py-3 text-sm text-danger-fg">
                            {error_text(&err)}
                        </p>
                    }
                    .into_any(),
                }
            })}
        </Transition>
    }
}

fn import_view(import: SheetImport) -> impl IntoView {
    let summary = format!(
        "{} · {} · {} · {}",
        import.when,
        import.who,
        title(import.kind),
        rows_text(import.count)
    );
    let rows = import
        .rows
        .into_iter()
        .map(|row| {
            view! {
                <tr class="border-t border-line align-top">
                    <td class="py-2 pr-4 text-ink-muted">{row.line}</td>
                    <td class="py-2 pr-4 text-ink">{row.person}</td>
                    <td class="py-2 text-ink break-all">{row.change}</td>
                </tr>
            }
        })
        .collect_view();
    view! {
        <li>
            <details data-importacion=import.kind.key() class="rounded-card border border-line px-4 py-2">
                <summary class="cursor-pointer text-sm font-medium text-ink">{summary}</summary>
                <div class="mt-2 max-h-96 overflow-auto">
                    <table class="w-full text-left text-sm">
                        <thead>
                            <tr class="text-ink-muted">
                                <th scope="col" class="pb-2 pr-4 font-medium">"Fila"</th>
                                <th scope="col" class="pb-2 pr-4 font-medium">"Persona"</th>
                                <th scope="col" class="pb-2 font-medium">"Cambio"</th>
                            </tr>
                        </thead>
                        <tbody>{rows}</tbody>
                    </table>
                </div>
            </details>
        </li>
    }
}

/// The list of `imports`, newest first (`loading`: while fetching).
#[component]
pub fn ImportsList(imports: Vec<SheetImport>, #[prop(optional)] loading: bool) -> impl IntoView {
    let body = if loading {
        view! { <p class="mt-4 text-sm text-ink-muted">"Cargando…"</p> }.into_any()
    } else if imports.is_empty() {
        view! {
            <p data-importaciones="vacio" class="mt-4 text-sm text-ink-muted">
                "Todavía no hay importaciones."
            </p>
        }
        .into_any()
    } else {
        let items = imports.into_iter().map(import_view).collect_view();
        view! { <ul class="mt-4 space-y-2">{items}</ul> }.into_any()
    };
    view! {
        <section data-planilla="importaciones" aria-labelledby=TITLE_ID>
            <Card>
                <h3 id=TITLE_ID class="text-lg font-semibold text-ink">"Últimas importaciones"</h3>
                <p class="mt-1 text-sm text-ink-muted">
                    {format!(
                        "Las últimas {IMPORTS_MAX} planillas confirmadas. Abrí una para ver qué \
                         cambió en cada fila."
                    )}
                </p>
                {body}
            </Card>
        </section>
    }
}
