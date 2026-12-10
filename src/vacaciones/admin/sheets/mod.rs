//! "Vacaciones y permisos" → "Planillas" (`/admin/vacaciones?tab=planillas`,
//! S9 of `odd/tasks/vacaciones-cierre.md`, issues #52 and #53): RR.HH.
//! uploads a CSV to set the opening balances of people or to load
//! absences already granted, which stay approved.
//!
//! - [`types`]: the exchanged data, the limits and the file messages.
//! - `parse`: the CSV reader (server only).
//! - `db`: the check and the write of a sheet, in one transaction under
//!   the tenant's policy lock and each person's balance lock. The preview
//!   runs the very same code and rolls the transaction back, so it shows
//!   what the confirm would do and writes nothing.
//!   A confirm also writes the import's trail (who, when, and what each
//!   row changed), listed by `imports` under "Últimas importaciones".
//! - [`server`]: the server fns (admin only, tenant-scoped).
//! - [`panel`]: the tab, with a card per sheet; `state` holds a card's
//!   file, preview and confirm, `preview` draws the checked rows. The file
//!   is read in the browser as bytes when it is chosen and decoded by
//!   [`encoding`] (UTF-8, else Windows-1252).

#[cfg(feature = "ssr")]
mod absences_db;
#[cfg(feature = "ssr")]
mod balances_db;
#[cfg(feature = "ssr")]
pub mod db;
pub mod encoding;
mod imports;
pub mod panel;
#[cfg(feature = "ssr")]
pub mod parse;
mod preview;
pub mod server;
pub mod state;
pub mod types;

pub use panel::SheetsPanel;

#[cfg(all(test, feature = "ssr"))]
mod absences_tests;
#[cfg(all(test, feature = "ssr"))]
mod balances_tests;
#[cfg(all(test, feature = "ssr"))]
mod hours_tests;
#[cfg(all(test, feature = "ssr"))]
mod http_tests;
#[cfg(all(test, feature = "ssr"))]
mod imports_tests;
#[cfg(all(test, feature = "ssr"))]
mod parse_tests;
#[cfg(all(test, feature = "ssr"))]
mod view_tests;
