//! The Muro (`/panel`, `/panel/muro`): the collaborator home, laid out
//! after the artboard `design/muro-humand/01-muro-desktop.html` with the
//! UI kit of [`crate::ui`] and the tokens of `style/tailwind.css`.
//!
//! - [`page`]: the two columns (600 px + 24 px + 400 px from `xl`, one
//!   600 px column below it), the pinned-news banner and the title.
//! - [`composer`]: avatar, audience, reach, text and Publicar.
//! - [`feed`]: pinned posts and the wall posts, with reactions and
//!   comments.
//! - [`aside`]: Celebraciones and Accesos rápidos.
//! - [`data`]: the read-only server fns only the Muro uses (viewer and
//!   audience reach), scoped to the session's tenant.
//!
//! Posting, reacting and commenting keep using the server fns of
//! [`crate::comms`]. Controls the artboard shows without a Nexo feature
//! behind them (attachments, GIF, poll, scheduling, post stats, the
//! settings gear, the post menu) are not rendered (S5 of
//! `odd/tasks/muro-humand.md`).

mod aside;
mod composer;
pub(crate) mod data;
mod feed;
mod page;

pub use data::*;
pub use page::MuroPage;

#[cfg(all(test, feature = "ssr"))]
mod tests;
