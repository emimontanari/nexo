//! "Mis vacaciones" (`/panel/vacaciones`): the collaborator's time-off
//! page, laid out after the artboard
//! `design/vacaciones-humand/01-mis-vacaciones.html` (drawer:
//! `02-solicitud-drawer.html`) with the UI kit of [`crate::ui`] and the
//! tokens of `style/tailwind.css`.
//!
//! - [`page`]: the hidden title, the Solicitudes / Calendario tabs and the
//!   two sections of Solicitudes.
//! - [`balances`]: "Mis saldos", one card per leave type of the tenant in
//!   a carousel of four.
//! - [`request`]: the "Nueva solicitud" drawer.
//! - [`requests`]: the "Mis solicitudes" table.
//! - [`data`]: the read-only balances server fn, scoped to the session's
//!   tenant.
//! - [`format`]: Spanish dates and durations, and the drawer's validation.
//!
//! Creating a request keeps using [`crate::leaves::create_leave_request`].
//! Controls the artboard shows without a Nexo feature behind them ("Ver
//! políticas", the row menu, hour-based types) are not rendered (S4 of
//! `odd/tasks/vacaciones-humand.md`).

mod balances;
mod data;
mod format;
mod page;
mod request;
mod requests;

pub use data::*;
pub use page::VacacionesPage;

#[cfg(all(test, feature = "ssr"))]
mod tests;
