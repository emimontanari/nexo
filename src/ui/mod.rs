//! Shared UI kit (design-system components) used by both consoles.

pub mod avatar;
pub mod button;
pub mod card;
pub mod icon;

pub use avatar::{Avatar, AvatarItem, AvatarSize, AvatarStack, Presence};
pub use button::{Button, ButtonSize, ButtonType, ButtonVariant, IconButton};
pub use card::{Card, CardActions, Chip, StatusPill, StatusTone};
pub use icon::{Icon, IconName};
