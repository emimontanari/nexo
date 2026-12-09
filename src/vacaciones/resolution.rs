//! What the detail drawer shows of how a request ended (S4, S5 of
//! `odd/tasks/vacaciones-cierre.md`): the reason of a rejection, the
//! trail of an annulment (who, the day in the company's zone, why; stored
//! apart from who approved it) and whether the viewer may annul it now.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

/// The annulment of an annulled request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Annulment {
    /// The annuller's legajo name ([`super::detail::HR`] for an account
    /// without one).
    pub by: String,
    /// The day it was annulled, in the company's zone.
    pub on: NaiveDate,
    pub reason: String,
}

/// The rejection's reason, the annulment and the annul action of a
/// request's detail.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Resolution {
    /// A rejected request: why ("Motivo del rechazo"); `None` for one
    /// rejected before reasons were asked.
    pub rejection_reason: Option<String>,
    /// An annulled request: by whom, when and why ("Anulada por").
    pub annulment: Option<Annulment>,
    /// The viewer may annul it now (an approved request of someone they
    /// may decide for, [`crate::leaves::annul::ssr::can_annul`]).
    pub can_annul: bool,
}

#[cfg(feature = "ssr")]
pub mod ssr {
    use super::Annulment;
    use chrono::NaiveDate;
    use leptos::prelude::*;
    use sqlx::PgPool;
    use uuid::Uuid;

    /// The annulment by user `by` of `tenant` on `on`, named as the
    /// exception's author is ([`crate::vacaciones::exception::ssr::load`]:
    /// an account the company cannot name reads "Recursos Humanos").
    pub async fn annulment(
        pool: &PgPool,
        tenant: Uuid,
        by: Uuid,
        on: NaiveDate,
        reason: String,
    ) -> Result<Annulment, ServerFnError> {
        let named =
            crate::vacaciones::exception::ssr::load(pool, tenant, Some(by), on, reason).await?;
        Ok(Annulment {
            by: named.by,
            on: named.on,
            reason: named.reason,
        })
    }
}
