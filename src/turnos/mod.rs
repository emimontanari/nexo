//! Turnos (S10 and S14 of `odd/tasks/asistencia.md`, issue #65): the
//! "Repositorio de turnos" RR.HH. maintains from the admin console
//! (`/admin/turnos`).
//!
//! - [`types`]: what the page and its server fns exchange, the six palette
//!   colours, the name, description and time-range rules, and every
//!   message.
//! - [`server`]: the server fns (admin only, tenant-scoped), their SQL and
//!   the one way every reader selects a shift's ranges
//!   ([`server::ssr::RANGES_OF_S`]).
//! - [`page`]: the repository's two tabs and the list of shifts with its
//!   search and removal confirmation.
//! - [`editor`]: the create/edit panel with the colour, the time ranges
//!   ("+" for a split shift) and the description.
//! - [`patterns`]: the "Plantillas de turnos" tab (S13 and S14): the named
//!   cycles of days the fixed schedule is written down with, and the switch
//!   to their editor.
//! - [`pattern_editor`]: the editor of one cycle: its name, description, the
//!   numbered days of shifts and rest days, and the summary card.
//!
//! A shift some assignment uses is never deleted: removing it archives it,
//! and the week roster of `/panel/turnos` and the Reloj keep showing it with
//! every range it has. The same holds for a shift a shift pattern uses.

pub mod editor;
pub mod page;
pub mod pattern_editor;
pub mod patterns;
pub mod server;
pub mod types;

pub use page::ShiftTemplatesAdminPage;

#[cfg(all(test, feature = "ssr"))]
mod tests;
