//! Audiences by segment (T5 of `odd/tasks/segmentacion.md`, issue #102; S2,
//! S5, S8, S9 and S10): whom something is addressed to. The Muro and
//! Noticias use it; it knows nothing of what is addressed.
//!
//! **Meaning** (L4). The whole company, or the people who have, in EVERY
//! axis with something chosen, ANY of the values chosen in it: "or" inside
//! an axis, "and" between axes. Whoever has no value in one of those axes is
//! not in it. Only active people count. One predicate decides it
//! ([`ssr::in_audience`]): the reach, the list of people and the feeds all
//! use it.
//!
//! **Who chooses what** (S9). RR.HH. any axis; anybody else who publishes
//! only the axes everybody sees ([`Visibility::Everyone`]), so nobody learns
//! from a reach who has a private value: such an axis answers like one that
//! does not exist. An archived value (S8) is not offered nor accepted for a
//! new audience; one that already uses it keeps working and shows it.
//!
//! **What it shows** ([`AudienceLabel`], L6). The values by axis, or only
//! "Audiencia segmentada" to whoever may not see one of its axes: decided on
//! the server, so the names are not in the answer.
//!
//! **Stored** (migration 0048): `audiences` and `audience_values`; the whole
//! company is no audience at all (NULL). One with no values reaches nobody.

use leptos::prelude::*;
use leptos::server_fn::codec::Json;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{AxisKey, HolderCursor, NamedValue, ValueKey};

#[cfg(feature = "ssr")]
pub mod ssr;

/// Segmenting without choosing anything.
pub const NOTHING_CHOSEN: &str = "Elegí al menos un valor para saber a quién le llega.";
/// A combination nobody meets.
pub const REACHES_NOBODY: &str = "Nadie cumple con todo lo que elegiste. Sacá un valor de alguna \
    segmentación para que le llegue a alguien.";
/// An archived value in a new audience (S8).
pub const ARCHIVED_CHOSEN: &str =
    "Elegiste un valor que se archivó: ya no se puede usar en una audiencia nueva.";
/// The most values an audience has: more is not something chosen by hand.
pub const MAX_VALUES: usize = 200;
/// An audience with more than [`MAX_VALUES`].
pub const TOO_MANY_VALUES: &str =
    "Elegiste demasiados valores: una audiencia puede tener hasta 200.";
/// An audience the server cannot read.
pub const AUDIENCE_INVALID: &str = "La audiencia no es válida.";

/// Whom something is addressed to, as it is chosen.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Audience {
    /// Toda la empresa.
    #[default]
    Everyone,
    /// The people who meet these values (see the module).
    Segments(Vec<ValueKey>),
}

impl Audience {
    /// The audience of the values `chosen`: the same ones are the same
    /// audience, in whatever order they were chosen.
    pub fn of(mut chosen: Vec<ValueKey>) -> Self {
        chosen.sort_unstable();
        chosen.dedup();
        Audience::Segments(chosen)
    }

    /// As a form's hidden field carries it.
    pub fn to_field(&self) -> String {
        leptos::serde_json::to_string(self).unwrap_or_default()
    }

    /// The audience of a form's field: the whole company without one (the
    /// forms that offer no audience), and a refusal for one that says
    /// something else than an audience, never the whole company instead.
    pub fn from_field(field: Option<&str>) -> Result<Self, &'static str> {
        match field.map(str::trim).filter(|field| !field.is_empty()) {
            None => Ok(Audience::Everyone),
            Some(field) => leptos::serde_json::from_str(field).map_err(|_| AUDIENCE_INVALID),
        }
    }
}

/// One axis as it is offered for an audience.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudienceAxis {
    pub key: AxisKey,
    pub name: String,
    /// The ones that are not archived; an axis without any is not offered.
    pub values: Vec<NamedValue>,
}

/// The values of one axis of an audience, by name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudienceLine {
    pub axis: String,
    pub values: Vec<String>,
}

/// An audience as its reader sees it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AudienceLabel {
    /// Toda la empresa.
    Everyone,
    /// The values, by axis.
    Segments(Vec<AudienceLine>),
    /// It uses an axis the reader may not see: nothing else is said.
    #[default]
    Hidden,
}

impl AudienceLabel {
    /// "Toda la empresa", "Área: Depósito o Reparto · Sede: Rosario" or
    /// "Audiencia segmentada".
    pub fn text(&self) -> String {
        match self {
            AudienceLabel::Everyone => "Toda la empresa".to_owned(),
            AudienceLabel::Hidden => "Audiencia segmentada".to_owned(),
            AudienceLabel::Segments(lines) => lines
                .iter()
                .map(|line| format!("{}: {}", line.axis, any_of(&line.values)))
                .collect::<Vec<_>>()
                .join(" · "),
        }
    }
}

/// "A", "A o B", "A, B o C".
fn any_of(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} o {last}", first.join(", ")),
    }
}

/// One person an audience reaches.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reached {
    pub id: Uuid,
    pub first_name: String,
    pub last_name: String,
    /// Empty when the legajo has none.
    pub position: String,
    pub area: Option<String>,
}

/// One page of the people an audience reaches, by name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReachedPage {
    pub rows: Vec<Reached>,
    /// Everybody it reaches.
    pub total: u64,
    /// Where the next page starts; `None` when this one is the last.
    pub next: Option<HolderCursor>,
}

impl crate::ui::Page for ReachedPage {
    type Row = Reached;
    type Cursor = HolderCursor;

    fn row_id(row: &Reached) -> Uuid {
        row.id
    }

    fn into_parts(self) -> (Vec<Reached>, u64, Option<HolderCursor>) {
        (self.rows, self.total, self.next)
    }
}

/// The axes the caller may address something to, with their values (S9).
#[server]
pub async fn audience_options() -> Result<Vec<AudienceAxis>, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check_own(Permission::WallPost)?;
    let pool = pool().await?;
    crate::leaves::failures::masked(
        "audience_options",
        user.tenant_id,
        ssr::options(&pool, &user).await,
    )
}

/// "Alcance": how many active people of the caller's company `audience`
/// reaches. Refused for a value the caller may not choose, exactly as
/// publishing to it is.
#[server(input = Json)]
pub async fn audience_reach(audience: Audience) -> Result<u64, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::signed_in, Permission};

    let (user, grants) = signed_in().await?;
    grants.check_own(Permission::WallPost)?;
    let pool = pool().await?;
    crate::leaves::failures::masked(
        "audience_reach",
        user.tenant_id,
        ssr::reach_for(&pool, &user, &audience).await,
    )
}

/// One page of the people `audience` reaches, from the first or right after
/// `after`: RR.HH. only (L6).
#[server(input = Json)]
pub async fn reached_people(
    audience: Audience,
    after: Option<HolderCursor>,
) -> Result<ReachedPage, ServerFnError> {
    use crate::auth::ssr::pool;
    use crate::permissions::{ssr::require, Permission};

    let (user, _) = require(Permission::Segmentation).await?;
    let pool = pool().await?;
    crate::leaves::failures::masked(
        "reached_people",
        user.tenant_id,
        ssr::reached_people(&pool, &user, &audience, after).await,
    )
}
