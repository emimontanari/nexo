//! "Vacaciones y permisos" in the admin console (`/admin/vacaciones`,
//! issue #51, `odd/tasks/tipos-licencia.md`): the "Tipos de licencia" tab,
//! where an admin creates, edits, archives and deletes the leave types of
//! their organization.
//!
//! - [`icons`]: the fixed set of line icons a type can wear (also drawn on
//!   the balance cards of "Mis vacaciones", S4).
//! - [`types`]: the exchanged data, the name rules and every message.
//! - [`server`]: the server fns (admin only, tenant-scoped).
//! - [`page`]: the page and its shared state; `grid`: the cards with
//!   their menus and the inline delete confirmation (S1, S3).
//! - [`editor`]: the create/edit drawer with the icon picker and the S5
//!   warning (S2, S5).
//!
//! One vacation balance per person stays the rule: `deducts_balance` only
//! decides whether a type's approved days count against it
//! ([`crate::leaves::balance`]). A type with its own cap has its own
//! balance instead ([`crate::leaves::caps`]); each type can be hidden from
//! people and moved in the order of the cards (S4, S5 of
//! `odd/tasks/licencias-referencia.md`).

#[cfg(feature = "ssr")]
pub mod db;
pub mod editor;
mod errors;
mod grid;
pub mod icons;
pub mod page;
pub mod policies;
pub mod server;
pub mod sheets;
pub mod types;

pub use page::LeaveTypesAdminPage;

#[cfg(all(test, feature = "ssr"))]
mod action_tests;
#[cfg(all(test, feature = "ssr"))]
mod cards_tests;
#[cfg(all(test, feature = "ssr"))]
mod cards_view_tests;
#[cfg(all(test, feature = "ssr"))]
mod db_tests;
#[cfg(all(test, feature = "ssr"))]
mod description_tests;
#[cfg(all(test, feature = "ssr"))]
mod guard_tests;
#[cfg(all(test, feature = "ssr"))]
mod http_probes;
#[cfg(all(test, feature = "ssr"))]
mod http_tests;
#[cfg(all(test, feature = "ssr"))]
mod migration_tests;
#[cfg(all(test, feature = "ssr"))]
mod rules_tests;
#[cfg(all(test, feature = "ssr"))]
mod view_tests;
