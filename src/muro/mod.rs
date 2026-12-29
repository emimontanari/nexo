//! The Muro (`/panel`, `/panel/muro`): the collaborator home, laid out
//! after the artboard `design/muro-humand/01-muro-desktop.html` with the
//! UI kit of [`crate::ui`] and the tokens of `style/tailwind.css`.
//!
//! - [`page`]: the two columns (600 px + 24 px + 400 px from `xl`, one
//!   600 px column below it), the pinned-news banner and the title.
//! - [`composer`]: avatar, audience, reach, text, poll, date and Publicar.
//! - [`schedule_form`]: when a publication comes out, chosen in the composer
//!   («Programar» and its dialog) or in «Programadas».
//! - [`schedule`]: «Programadas» (`/panel/muro/programadas`): what the viewer
//!   scheduled and did not come out, to be edited or cancelled.
//! - [`poll_form`]: the poll being written in the composer, or edited.
//! - [`poll`]: that of a card, to vote and its results.
//! - [`feed`]: pinned posts and the wall posts, with reactions and
//!   comments; the card and the state of the page are those of Noticias too.
//! - [`reactions`]: the counters of a card and its picker, for Noticias too.
//! - [`pages`]: the feed in pages and «Cargar más», for Noticias too.
//! - [`comment`]: the comments of a card and their replies, for Noticias too.
//! - [`thread`]: which of them show, and «Mostrar N … más».
//! - [`delete`]: the menu of a card or of a comment, which pins the first,
//!   and the dialog that deletes either, for Noticias too.
//! - [`edit`]: the editor that takes the place of the text of either, for
//!   Noticias too.
//! - [`target`]: the publication or the comment those two act on.
//! - [`readers`]: «Visto por N» of a card and the dialog that says who, for
//!   its author and whoever moderates, for Noticias too.
//! - [`seen`]: what was on screen, which is said to the server, for Noticias
//!   too.
//! - [`focus`]: where the focus goes once what had it is gone.
//! - [`refusal`]: what is said when a server function fails.
//! - [`aside`]: Celebraciones and Accesos rápidos.
//! - [`data`]: the read-only server fn only the Muro uses (the viewer).
//!
//! Posting, scheduling, voting, reacting, commenting, editing, pinning,
//! deleting and viewing use the server fns of [`crate::comms`]. Controls the
//! artboard shows without a Nexo feature behind them (attachments, GIF, the
//! settings gear) are not rendered (S5 of `odd/tasks/muro-humand.md`).

mod aside;
pub(crate) mod comment;
mod composer;
mod data;
pub(crate) mod delete;
pub(crate) mod edit;
mod feed;
mod focus;
mod page;
pub(crate) mod pages;
mod poll;
mod poll_form;
mod reactions;
pub(crate) mod readers;
pub(crate) mod refusal;
mod schedule;
mod schedule_form;
mod seen;
pub(crate) mod target;
mod thread;

pub use data::*;
pub(crate) use feed::{FeedUi, PostCard};
pub use page::MuroPage;
pub use schedule::ScheduledPage;

#[cfg(all(test, feature = "ssr"))]
mod tests;
