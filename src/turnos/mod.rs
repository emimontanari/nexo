//! Turnos (S10 of `odd/tasks/asistencia.md`, issue #65): the shift-template
//! catalog RR.HH. maintains from the admin console (`/admin/turnos`).
//!
//! - [`types`]: what the page and its server fns exchange, the six palette
//!   colours, the name and hour rules, and every message.
//! - [`server`]: the server fns (admin only, tenant-scoped) and their SQL.
//! - [`page`]: the catalog table with its archive confirmation.
//! - [`editor`]: the create/edit drawer with the colour picker and the two
//!   hour fields.
//!
//! A template is never deleted: archiving keeps it for the assignments that
//! already point at it, and the week roster of `/panel/turnos` keeps reading
//! the same table exactly as before.

pub mod editor;
pub mod page;
pub mod server;
pub mod types;

pub use page::ShiftTemplatesAdminPage;

#[cfg(all(test, feature = "ssr"))]
mod tests;
