//! "Historial de cambios" (S5): who changed which value of the policy and
//! when, newest first, with the value before and after in words.

use leptos::prelude::*;

use super::types::{field_label, value_label, ChangeEntry, HISTORY_MAX};
use crate::ui::Card;

#[component]
pub fn HistoryCard(history: Vec<ChangeEntry>) -> impl IntoView {
    let body = if history.is_empty() {
        view! {
            <p data-politicas="sin-cambios" class="mt-4 text-sm text-ink-muted">
                "Todavía no hay cambios: rige lo que dice la ley."
            </p>
        }
        .into_any()
    } else {
        let rows = history
            .into_iter()
            .map(|entry| {
                let field = field_label(&entry.field, entry.from_period);
                let before = value_label(&entry.field, &entry.old_value);
                let after = value_label(&entry.field, &entry.new_value);
                view! {
                    <tr data-cambio=entry.field.clone() class="border-t border-line align-top">
                        <td class="py-2 pr-4 text-ink">{entry.who}</td>
                        <td class="py-2 pr-4 whitespace-nowrap text-ink-muted">{entry.when}</td>
                        <td class="py-2 pr-4 text-ink">{field}</td>
                        <td class="py-2 text-ink">{format!("{before} → {after}")}</td>
                    </tr>
                }
            })
            .collect_view();
        view! {
            <div class="mt-4 overflow-x-auto">
                <table data-politicas="historial" class="w-full text-left text-sm">
                    <thead>
                        <tr class="text-ink-muted">
                            <th scope="col" class="pb-2 pr-4 font-medium">"Quién"</th>
                            <th scope="col" class="pb-2 pr-4 font-medium">"Cuándo"</th>
                            <th scope="col" class="pb-2 pr-4 font-medium">"Qué cambió"</th>
                            <th scope="col" class="pb-2 font-medium">"Antes → después"</th>
                        </tr>
                    </thead>
                    <tbody>{rows}</tbody>
                </table>
            </div>
        }
        .into_any()
    };
    view! {
        <section data-politicas="historial-cambios" aria-labelledby="politicas-historial">
            <Card>
                <h3 id="politicas-historial" class="text-lg font-semibold text-ink">"Historial de cambios"</h3>
                <p class="mt-1 text-sm text-ink-muted">
                    {format!("Cada vez que alguien guarda un cambio queda acá. Se ven los últimos {HISTORY_MAX}.")}
                </p>
                {body}
            </Card>
        </section>
    }
}
