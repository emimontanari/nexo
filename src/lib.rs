pub mod app;
pub mod attendance;
pub mod auth;
pub mod comms;
#[cfg(feature = "ssr")]
pub mod config;
pub mod culture;
pub mod employees;
#[cfg(feature = "ssr")]
pub mod health;
pub mod landing;
pub mod layout;
pub mod leaves;
pub mod orgchart;
pub mod shell;
pub mod tenant;
pub mod ui;

#[cfg(feature = "ssr")]
pub mod router;

#[cfg(feature = "ssr")]
pub mod seed;

#[cfg(feature = "hydrate")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    use crate::app::*;
    console_error_panic_hook::set_once();
    leptos::mount::hydrate_body(App);
}
