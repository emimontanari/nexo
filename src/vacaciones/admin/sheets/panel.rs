//! The "Planillas" tab: a card per sheet with what its columns are, the
//! template to download (a plain link to a `data:` URL, so it works
//! before hydration too), the file picker (read in the browser, then
//! previewed by the server), the preview and the confirm; below them,
//! "Últimas importaciones", fetched again after every import.

use leptos::prelude::*;

use super::imports::RecentImports;
use super::preview::SheetPreview;
use super::state::SheetState;
use super::types::SheetKind;
use crate::ui::{Card, Icon, IconName};

#[component]
pub fn SheetsPanel() -> impl IntoView {
    let refresh = RwSignal::new(0u64);
    view! {
        <div class="mt-6">
            <h2 class="text-2xl font-semibold text-ink">"Planillas"</h2>
            <p class="mt-1 text-ink-muted">
                "Cargá saldos o vacaciones ya otorgadas desde un archivo CSV. Primero ves qué \
                 se va a aplicar en cada fila; no se guarda nada hasta que confirmás."
            </p>
        </div>
        <div class="mt-6 space-y-6">
            <SheetCard kind=SheetKind::Balances refresh/>
            <SheetCard kind=SheetKind::Absences refresh/>
            <RecentImports refresh/>
        </div>
    }
}

pub(super) fn title(kind: SheetKind) -> &'static str {
    match kind {
        SheetKind::Balances => "Saldos iniciales",
        SheetKind::Absences => "Vacaciones ya otorgadas",
    }
}

fn description(kind: SheetKind) -> &'static str {
    match kind {
        SheetKind::Balances => {
            "Una fila por persona: su correo y los días que tenía pendientes de períodos \
             anteriores, de 0 a 365. Reemplaza el saldo inicial que tenga cargado."
        }
        SheetKind::Absences => {
            "Una fila por ausencia: correo, tipo (nombre o código), desde, hasta, horas \
             (solo en los tipos por horas: un número entero de 1 a 999) y un comentario \
             opcional. Quedan aprobadas a tu nombre y no se avisa a nadie. La bolsa de horas \
             descuenta esas horas de la bolsa de la persona: tienen que alcanzarle."
        }
    }
}

/// The card of `kind`; `state` only for tests. A confirm that writes bumps
/// `refresh`.
#[component]
pub fn SheetCard(
    kind: SheetKind,
    #[prop(optional)] state: Option<SheetState>,
    #[prop(optional)] refresh: Option<RwSignal<u64>>,
) -> impl IntoView {
    let state = state.unwrap_or_default();
    let key = kind.key();
    let input_id = format!("planilla-{key}-archivo");
    let title_id = format!("planilla-{key}-titulo");
    let labelled_by = title_id.clone();
    let template = crate::vacaciones::export::data_url(&kind.template());
    let on_change = move |ev: leptos::ev::Event| {
        let generation = state.restart();
        read_chosen(ev, kind, state, generation);
    };
    view! {
        <section data-planilla=key aria-labelledby=labelled_by>
            <Card>
                <h3 id=title_id class="text-lg font-semibold text-ink">{title(kind)}</h3>
                <p class="mt-1 text-sm text-ink-muted">{description(kind)}</p>
                <p class="mt-2 text-sm text-ink-muted">
                    "Columnas: " <code class="text-ink">{kind.header()}</code>
                    ". Fechas en d/m/aaaa o aaaa-mm-dd; separador ; o ,. Hasta 2000 filas y 1 MB."
                </p>
                <div class="mt-4 flex flex-wrap items-center gap-4">
                    <a
                        data-planilla-plantilla=key
                        href=template
                        download=kind.file_name()
                        class="inline-flex items-center gap-2 text-sm font-medium text-brand-700 underline-offset-2 hover:underline"
                    >
                        <Icon name=IconName::Download size=16/>
                        "Descargar plantilla"
                    </a>
                    <label for=input_id.clone() class="text-sm font-medium text-ink">"Archivo CSV"</label>
                    <input
                        id=input_id
                        type="file"
                        accept=".csv,text/csv"
                        class="text-sm text-ink"
                        disabled=move || state.confirming.get()
                        on:change=on_change
                    />
                </div>
                <div aria-live="polite" class="mt-3 space-y-2 text-sm">
                    {move || state.busy.get().then(|| view! {
                        <p class="text-ink-muted">"Revisando la planilla…"</p>
                    })}
                    {move || state.error.get().map(|text| view! {
                        <p role="alert" class="rounded-card bg-danger-subtle px-4 py-3 text-danger-fg">{text}</p>
                    })}
                    {move || state.done.get().map(|text| view! {
                        <p role="status" data-planilla-listo="" class="rounded-card bg-success-subtle px-4 py-3 text-success-fg">{text}</p>
                    })}
                </div>
                <SheetPreview kind state refresh=refresh/>
            </Card>
        </section>
    }
}

/// Reads the file chosen in `ev`'s input and hands it to `state`.
#[cfg(feature = "hydrate")]
fn read_chosen(ev: leptos::ev::Event, kind: SheetKind, state: SheetState, generation: u64) {
    let input: leptos::web_sys::HtmlInputElement = event_target(&ev);
    leptos::task::spawn_local(async move {
        let read = read_file(&input).await;
        state.loaded(kind, generation, read);
    });
}

/// The server never reads files (changes only happen in the browser).
#[cfg(not(feature = "hydrate"))]
fn read_chosen(_ev: leptos::ev::Event, _kind: SheetKind, _state: SheetState, _generation: u64) {}

/// The name and text of the file chosen in `input`, `None` without one: its
/// bytes are decoded here ([`super::encoding::decode`]: UTF-8, else
/// Windows-1252); a file over 1 MB is refused before reading it.
#[cfg(feature = "hydrate")]
async fn read_file(
    input: &leptos::web_sys::HtmlInputElement,
) -> Result<Option<(String, String)>, String> {
    use super::types::{FILE_TOO_BIG, MAX_BYTES, READ_FAILED};
    use leptos::wasm_bindgen::{JsCast, JsValue};
    use leptos::web_sys::js_sys::{Function, Promise, Reflect, Uint8Array};

    let failed = |_: JsValue| READ_FAILED.to_owned();
    let get = |target: &JsValue, key: &str| Reflect::get(target, &JsValue::from_str(key));
    let files = get(input.as_ref(), "files").map_err(failed)?;
    let file = Reflect::get(&files, &JsValue::from_f64(0.0)).map_err(failed)?;
    if file.is_undefined() || file.is_null() {
        return Ok(None);
    }
    let size = get(&file, "size")
        .ok()
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    if size > MAX_BYTES as f64 {
        return Err(FILE_TOO_BIG.to_owned());
    }
    let name = get(&file, "name")
        .ok()
        .and_then(|v| v.as_string())
        .unwrap_or_default();
    let read: Function = get(&file, "arrayBuffer")
        .map_err(failed)?
        .dyn_into()
        .map_err(failed)?;
    let promise: Promise = read
        .call0(&file)
        .map_err(failed)?
        .dyn_into()
        .map_err(failed)?;
    let buffer = leptos::__reexports::wasm_bindgen_futures::JsFuture::from(promise)
        .await
        .map_err(failed)?;
    let bytes = Uint8Array::new(&buffer).to_vec();
    Ok(Some((name, super::encoding::decode(&bytes))))
}
