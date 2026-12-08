//! "Vacaciones y permisos" → "Políticas" (`/admin/vacaciones?tab=politicas`,
//! S1–S5 of `odd/tasks/politicas-empresa.md`): the company's leave policy,
//! edited by admins only.
//!
//! - [`types`]: the exchanged data, the checks of the request rules and
//!   every message and label.
//! - [`server`]: the server fns (admin only, tenant-scoped); `db` reads
//!   the page, `save` writes each section under the tenant's policy lock,
//!   with its change-log rows in the same transaction.
//! - `page` and its section cards: "Saldo" (versioned by period),
//!   "Reglas al pedir", "Zona horaria" and "Historial de cambios".

mod balance_card;
#[cfg(feature = "ssr")]
pub mod db;
mod history_card;
pub mod page;
mod rules_card;
#[cfg(feature = "ssr")]
pub mod save;
pub mod server;
pub mod types;
mod zone_card;

pub use page::PoliciesPanel;

#[cfg(all(test, feature = "ssr"))]
mod checks_tests;
#[cfg(all(test, feature = "ssr"))]
mod http_tests;
#[cfg(all(test, feature = "ssr"))]
mod migration_tests;
#[cfg(all(test, feature = "ssr"))]
mod request_tests;
#[cfg(all(test, feature = "ssr"))]
mod store_tests;
#[cfg(all(test, feature = "ssr"))]
mod verifier_probes;
#[cfg(all(test, feature = "ssr"))]
mod view_tests;
