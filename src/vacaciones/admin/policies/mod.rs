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
//!   "Reglas al pedir", "Cupo por área" and "Fechas bloqueadas" (S6, S7;
//!   [`limits`], `limits_db`), "Feriados" (S8; [`holiday_types`],
//!   `holiday_db`), "Zona horaria" and "Historial de cambios".

mod approver_card;
#[cfg(feature = "ssr")]
pub mod approver_db;
pub mod approvers;
mod balance_card;
mod blocked_card;
mod blocked_form;
#[cfg(feature = "ssr")]
pub mod db;
mod history_card;
mod holiday_card;
#[cfg(feature = "ssr")]
pub mod holiday_db;
mod holiday_form;
pub mod holiday_types;
mod hours_card;
pub mod limits;
#[cfg(feature = "ssr")]
pub mod limits_db;
pub mod page;
mod quota_card;
mod rules_card;
#[cfg(feature = "ssr")]
pub mod save;
pub mod server;
pub mod types;
mod zone_card;

pub use page::PoliciesPanel;

#[cfg(all(test, feature = "ssr"))]
mod approver_store_tests;
#[cfg(all(test, feature = "ssr"))]
mod approver_view_tests;
#[cfg(all(test, feature = "ssr"))]
mod checks_tests;
#[cfg(all(test, feature = "ssr"))]
mod holiday_probes;
#[cfg(all(test, feature = "ssr"))]
mod holiday_tests;
#[cfg(all(test, feature = "ssr"))]
mod holiday_view_tests;
#[cfg(all(test, feature = "ssr"))]
mod http_tests;
#[cfg(all(test, feature = "ssr"))]
mod limits_tests;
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
