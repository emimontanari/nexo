// Type-erasing a `DataTable` view (`into_any`, as every routed page does
// through its parent views) needs a query depth of ~130, over the default
// 128 (first hit by the component page, F0-18).
#![recursion_limit = "256"]

pub mod app;
pub mod attendance;
pub mod auth;
pub mod comms;
#[cfg(feature = "ssr")]
pub mod config;
pub mod control_horario;
pub mod culture;
pub mod employees;
#[cfg(feature = "ssr")]
pub mod health;
pub mod landing;
pub mod layout;
pub mod leaves;
pub mod muro;
pub mod notifications;
pub mod orgchart;
#[cfg(feature = "ssr")]
pub mod origin;
pub mod people;
pub mod permissions;
#[cfg(feature = "ssr")]
pub mod refusals;
pub mod segments;
pub mod settings;
pub mod shell;
pub mod showcase;
pub mod tenant;
#[cfg(test)]
pub(crate) mod test_support;
pub mod turnos;
pub mod ui;
pub mod vacaciones;

#[cfg(feature = "ssr")]
pub mod router;

#[cfg(feature = "ssr")]
pub mod security_headers;

#[cfg(feature = "ssr")]
pub mod seed;

#[cfg(feature = "ssr")]
pub mod setup;

#[cfg(feature = "hydrate")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    use crate::app::*;
    console_error_panic_hook::set_once();
    leptos::mount::hydrate_body(App);
}
