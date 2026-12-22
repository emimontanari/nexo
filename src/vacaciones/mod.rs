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
//! - [`quota`]: the área quota of the drawer (S6 of
//!   `odd/tasks/politicas-empresa.md`), asked to the server and kept by
//!   the page.
//! - [`warnings_view`]: the warnings callout of a vacation request (S5 of
//!   `odd/tasks/vacaciones-periodo-lct.md`), in the drawer and the detail.
//!
//! "Gestión" (`/panel/aprobaciones`, artboard `03-gestion-lider.html`):
//! [`gestion`] (tabs and panels), [`team_requests`] (the team table with
//! bulk decisions), [`export`] (CSV download), [`team_balances`] and
//! [`team`] (its server fns, tenant- and role-scoped).
//!
//! Calendario of both pages (artboard
//! `design/calendario-ausencias/02-linea-de-tiempo.html`, S6 of
//! `odd/tasks/licencias-referencia.md`): [`calendar`] (toolbar, summary,
//! legend), [`timeline`] and [`timeline_view`] (the month timeline) over
//! [`absences`] (its server fns; the privacy rule of S6, leave types only
//! for the person, their leader and admins, is applied there, on the
//! server).
//!
//! "Detalle de la solicitud" (S8), from the row menu of both tables:
//! [`detail`] (its server fn; who may open a request and what each viewer
//! gets is decided there), [`detail_view`] (the drawer), [`period`] (the
//! dates of a request with an arrow), [`author`] ("Cargada por", S3 of
//! `odd/tasks/vacaciones-cierre.md`), [`resolution`] and [`resolution_view`]
//! (the rejection's reason and the annulment, S4 and S5) and
//! [`reason_form`] (the inline reason form of a rejection or annulment).
//!
//! Creating a request keeps using [`crate::leaves::create_leave_request`]
//! (its checks: [`crate::leaves::create`]);
//! its owner cancels a pending one with
//! [`crate::leaves::cancel_leave_request`] (row menu and detail drawer).
//! Controls the artboard shows without a Nexo feature behind them ("Ver
//! políticas", "Enviar recordatorio") are not rendered (S4 of
//! `odd/tasks/vacaciones-humand.md`). Types requested in hours ask their
//! hours in the drawer and show them on every table (S2 of
//! `odd/tasks/licencias-referencia.md`).

pub mod absences;
pub mod admin;
mod author;
mod balance_panel;
mod balances;
mod calendar;
mod calendar_blocked;
mod calendar_holidays;
pub mod cancellation;
pub mod data;
pub mod detail;
mod detail_view;
pub mod exception;
mod exception_view;
mod export;
pub mod format;
mod gestion;
pub mod notices;
mod page;
mod period;
mod period_estimate;
pub mod quota;
mod reason_form;
mod request;
mod requests;
pub mod resolution;
mod resolution_view;
pub mod team;
mod team_balances;
mod team_requests;
mod timeline;
mod timeline_view;
pub(crate) mod types_panel;
mod warnings_view;

pub use data::*;
pub use gestion::AprobacionesPage;
pub use page::VacacionesPage;

#[cfg(all(test, feature = "ssr"))]
mod annul_effects_tests;
#[cfg(all(test, feature = "ssr"))]
mod annul_tests;
#[cfg(all(test, feature = "ssr"))]
mod approver_substitute_tests;
#[cfg(all(test, feature = "ssr"))]
mod approver_tests;
#[cfg(all(test, feature = "ssr"))]
mod author_tests;
#[cfg(all(test, feature = "ssr"))]
mod balance_panel_tests;
#[cfg(all(test, feature = "ssr"))]
mod balance_view_tests;
#[cfg(all(test, feature = "ssr"))]
mod blocking_view_tests;
#[cfg(all(test, feature = "ssr"))]
mod calendar_tests;
#[cfg(all(test, feature = "ssr"))]
mod calendar_timeline_tests;
#[cfg(all(test, feature = "ssr"))]
mod cancel_tests;
#[cfg(all(test, feature = "ssr"))]
mod cancel_trail_tests;
#[cfg(all(test, feature = "ssr"))]
mod cap_view_tests;
#[cfg(all(test, feature = "ssr"))]
mod create_checks_tests;
#[cfg(all(test, feature = "ssr"))]
mod detail_tests;
#[cfg(all(test, feature = "ssr"))]
mod exception_tests;
#[cfg(all(test, feature = "ssr"))]
mod exception_view_tests;
#[cfg(all(test, feature = "ssr"))]
mod gestion_fix_probes;
#[cfg(all(test, feature = "ssr"))]
mod gestion_fix_tests;
#[cfg(all(test, feature = "ssr"))]
mod gestion_tests;
#[cfg(all(test, feature = "ssr"))]
mod holiday_calendar_tests;
#[cfg(all(test, feature = "ssr"))]
mod inactive_tests;
#[cfg(all(test, feature = "ssr"))]
mod lct_probes;
#[cfg(all(test, feature = "ssr"))]
mod m0024_tests;
#[cfg(all(test, feature = "ssr"))]
mod notice_api_tests;
#[cfg(all(test, feature = "ssr"))]
mod notice_decision_tests;
#[cfg(all(test, feature = "ssr"))]
mod notice_tests;
#[cfg(all(test, feature = "ssr"))]
mod overlap_tests;
#[cfg(all(test, feature = "ssr"))]
mod panel_data_tests;
#[cfg(all(test, feature = "ssr"))]
mod period_estimate_tests;
#[cfg(all(test, feature = "ssr"))]
mod policy_limits_tests;
#[cfg(all(test, feature = "ssr"))]
mod policy_limits_view_tests;
#[cfg(all(test, feature = "ssr"))]
mod rejection_tests;
#[cfg(all(test, feature = "ssr"))]
mod resolution_view_tests;
#[cfg(all(test, feature = "ssr"))]
mod t1_verifier_probes;
#[cfg(all(test, feature = "ssr"))]
mod t2_probes;
#[cfg(all(test, feature = "ssr"))]
mod t2v_probes;
#[cfg(all(test, feature = "ssr"))]
mod t34_probes;
#[cfg(all(test, feature = "ssr"))]
mod t4_probes;
#[cfg(all(test, feature = "ssr"))]
mod tests;
#[cfg(all(test, feature = "ssr"))]
mod types_panel_tests;
#[cfg(all(test, feature = "ssr"))]
mod verifier_probes;
#[cfg(all(test, feature = "ssr"))]
mod warnings_tests;
