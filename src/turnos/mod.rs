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
//! - [`schedule`]: a person's day resolved in one place (T5a): manual
//!   entries and pattern assignments, stored as rules, and the precedence,
//!   holiday skipping and conflicts every reader shares.
//! - [`assignment`]: the server fns that assign a shift, a rest day or a
//!   pattern, publish the pending changes and read the week and the month.
//! - [`grid`]: the week or month of shifts of `/panel/turnos` (T5a, T5b)
//!   for every profile, with the menus of its cells; [`grid_panels`] holds
//!   its side panels (assign a shift, a rest day or a pattern, detail, edit)
//!   and its confirmation, and [`grid_filters`] the period and the filters
//!   the URL carries, with "Filtrar por".
//!
//! A shift some assignment uses is never deleted: removing it archives it,
//! and the week roster of `/panel/turnos` and the Reloj keep showing it with
//! every range it has. The same holds for a shift a shift pattern uses.

pub mod assignment;
pub mod copy;
pub mod editor;
pub mod grid;
pub mod grid_filters;
pub mod grid_panels;
pub mod page;
pub mod pattern_editor;
pub mod patterns;
pub mod schedule;
pub mod server;
pub mod types;

pub use grid::TurnosPage;
pub use page::ShiftTemplatesAdminPage;

#[cfg(all(test, feature = "ssr"))]
mod assignment_tests;
#[cfg(all(test, feature = "ssr"))]
mod grid_tests;
#[cfg(all(test, feature = "ssr"))]
mod tests;
