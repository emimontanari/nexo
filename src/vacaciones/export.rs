//! "Descargar CSV": asks the server for the CSV of the rows the table
//! shows ([`team_requests_csv`]: same scope, search, filter and order)
//! and saves it in the browser as `solicitudes-equipo.csv`.

use leptos::prelude::*;

use super::request::error_text;
use super::team::team_requests_csv;
use super::team_requests::{ListState, OutcomeLine, Tone};
use crate::ui::{Button, ButtonVariant, IconName};

/// Name of the downloaded file.
#[cfg(feature = "hydrate")]
const FILE_NAME: &str = "solicitudes-equipo.csv";

/// The export button of the toolbar.
#[component]
pub(super) fn DownloadCsv(state: ListState) -> impl IntoView {
    let busy = RwSignal::new(false);
    let export = move |_| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        let query = state.query();
        leptos::task::spawn_local(async move {
            match team_requests_csv(query).await {
                Ok(csv) => save(&csv),
                Err(err) => state.report(OutcomeLine::new(Tone::Failed, error_text(&err))),
            }
            busy.set(false);
        });
    };
    view! {
        <Button
            variant=ButtonVariant::Outline
            icon=IconName::Download
            disabled=busy
            on:click=export
        >
            "Descargar CSV"
        </Button>
    }
}

/// `text` as a `data:` URL, percent-encoded. The server's CSV already
/// starts with a UTF-8 BOM ([`super::team::csv`]), so spreadsheets read
/// the accents. Also the href of the sheet templates
/// ([`super::admin::sheets`]).
pub(super) fn data_url(text: &str) -> String {
    let mut url = String::from("data:text/csv;charset=utf-8,");
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                url.push(char::from(byte));
            }
            _ => url.push_str(&format!("%{byte:02X}")),
        }
    }
    url
}

/// Saves `csv` through a temporary download link.
#[cfg(feature = "hydrate")]
fn save(csv: &str) {
    use leptos::wasm_bindgen::JsCast;
    use leptos::web_sys;

    let document = document();
    let Ok(link) = document.create_element("a") else {
        return;
    };
    let _ = link.set_attribute("href", &data_url(csv));
    let _ = link.set_attribute("download", FILE_NAME);
    let _ = link.set_attribute("hidden", "");
    let Some(body) = document.body() else {
        return;
    };
    let _ = body.append_child(&link);
    if let Some(link) = link.dyn_ref::<web_sys::HtmlElement>() {
        link.click();
    }
    link.remove();
}

/// The server never downloads (clicks only happen in the browser).
#[cfg(not(feature = "hydrate"))]
fn save(_csv: &str) {}

#[cfg(test)]
mod tests {
    use super::data_url;

    #[test]
    fn data_url_keeps_the_csv_bom_once_and_encodes_every_reserved_byte() {
        assert_eq!(
            data_url("\u{FEFF}Nombre,Área\r\n\"Ana\""),
            "data:text/csv;charset=utf-8,%EF%BB%BFNombre%2C%C3%81rea%0D%0A%22Ana%22"
        );
    }
}
