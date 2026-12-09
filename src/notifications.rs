//! In-app notifications ("Avisos", S7 of `odd/tasks/vacaciones-cierre.md`):
//! the bell of the top bar ([`bell`]) and its storage ([`store`]).
//!
//! A module that wants to tell someone about an event calls
//! [`store::notify`] inside the transaction of that event, so a rolled-back
//! action leaves no notification. `kind` and `link` are data: the shell
//! knows nothing about the modules that write here.
//!
//! The server fns below are always scoped to the session's user and
//! company: nobody reads, counts or marks someone else's notification. An
//! unknown, malformed or foreign id is a silent no-op, so it reveals
//! nothing.

use chrono::{Datelike, NaiveDate, NaiveDateTime};
use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub mod bell;
#[cfg(all(test, feature = "ssr"))]
mod migration_tests;
#[cfg(feature = "ssr")]
pub mod store;

/// How many notifications the panel lists.
pub const LIST_MAX: i64 = 30;

/// One notification as the panel shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notification {
    pub id: Uuid,
    pub kind: String,
    pub title: String,
    pub body: String,
    /// A path inside the app.
    pub link: String,
    /// "hoy 14:30" or "8 dic", in the company's zone ([`when_label`]).
    pub when: String,
    pub unread: bool,
}

const MONTHS: [&str; 12] = [
    "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic",
];

/// When a notification arrived, `local` being its instant in the
/// company's zone and `today` the day it is there: "hoy 14:30" today, "8
/// dic" earlier this year, "8 dic 2025" in another year.
pub fn when_label(local: NaiveDateTime, today: NaiveDate) -> String {
    let date = local.date();
    if date == today {
        return format!("hoy {}", local.format("%H:%M"));
    }
    let month = MONTHS[date.month0() as usize];
    if date.year() == today.year() {
        format!("{} {month}", date.day())
    } else {
        format!("{} {month} {}", date.day(), date.year())
    }
}

/// Whether `link` is a path inside the app: it starts with one `/` (not
/// `//` nor `/\`, which a browser reads as another site).
pub fn is_local_link(link: &str) -> bool {
    link.starts_with('/') && !link.starts_with("//") && !link.starts_with("/\\")
}

/// The accessible name of the bell: "Avisos", or "Avisos, 3 sin leer".
pub fn bell_label(unread: i64) -> String {
    if unread > 0 {
        format!("Avisos, {unread} sin leer")
    } else {
        "Avisos".to_owned()
    }
}

/// `result`, after logging it when it is an unexpected failure (the
/// notifications' equivalent of [`crate::leaves::failures::logged`]).
#[cfg(feature = "ssr")]
fn logged<T>(
    operation: &str,
    tenant: Uuid,
    result: Result<T, ServerFnError>,
) -> Result<T, ServerFnError> {
    use crate::leaves::failures::{is_refusal, redact};
    if let Err(err) = &result {
        if !is_refusal(err) {
            let detail = match err {
                ServerFnError::ServerError(message) => message.clone(),
                other => other.to_string(),
            };
            leptos::logging::error!(
                "notification operation {operation} failed for organization {tenant}: {}",
                redact(&detail)
            );
        }
    }
    result
}

/// The signed-in user's latest notifications ([`LIST_MAX`]): unread
/// first, then newest.
#[server]
pub async fn my_notifications() -> Result<Vec<Notification>, ServerFnError> {
    use crate::auth::ssr::{pool, require_user};
    let user = require_user().await?;
    let result = async {
        let pool = pool().await?;
        store::list(&pool, user.tenant_id, user.id).await
    };
    logged("my_notifications", user.tenant_id, result.await)
}

/// How many of the signed-in user's notifications are unread.
#[server]
pub async fn unread_notification_count() -> Result<i64, ServerFnError> {
    use crate::auth::ssr::{pool, require_user};
    let user = require_user().await?;
    let result = async {
        let pool = pool().await?;
        store::unread_count(&pool, user.tenant_id, user.id).await
    };
    logged("unread_notification_count", user.tenant_id, result.await)
}

/// Marks one of the signed-in user's notifications as read. Anything else
/// (unknown, malformed, someone else's) does nothing, silently.
#[server]
pub async fn mark_notification_read(id: String) -> Result<(), ServerFnError> {
    use crate::auth::ssr::{pool, require_user};
    let user = require_user().await?;
    let result = async {
        let pool = pool().await?;
        let Ok(id) = Uuid::parse_str(id.trim()) else {
            return Ok(());
        };
        store::mark_read(&pool, user.tenant_id, user.id, id).await
    };
    logged("mark_notification_read", user.tenant_id, result.await)
}

/// Marks every notification of the signed-in user as read.
#[server]
pub async fn mark_all_notifications_read() -> Result<(), ServerFnError> {
    use crate::auth::ssr::{pool, require_user};
    let user = require_user().await?;
    let result = async {
        let pool = pool().await?;
        store::mark_all_read(&pool, user.tenant_id, user.id).await
    };
    logged("mark_all_notifications_read", user.tenant_id, result.await)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(y: i32, m: u32, d: u32, h: u32, min: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, m, d)
            .unwrap()
            .and_hms_opt(h, min, 0)
            .unwrap()
    }

    #[test]
    fn the_date_is_today_with_the_time_or_the_day_and_month() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 9).unwrap();
        assert_eq!(when_label(at(2026, 12, 9, 14, 30), today), "hoy 14:30");
        assert_eq!(when_label(at(2026, 12, 9, 0, 5), today), "hoy 00:05");
        assert_eq!(when_label(at(2026, 12, 8, 23, 59), today), "8 dic");
        assert_eq!(when_label(at(2026, 1, 2, 9, 0), today), "2 ene");
        assert_eq!(when_label(at(2025, 12, 31, 9, 0), today), "31 dic 2025");
    }

    #[test]
    fn only_paths_inside_the_app_are_links() {
        for link in ["/panel/vacaciones", "/", "/panel/aprobaciones?tab=saldos"] {
            assert!(is_local_link(link), "{link}");
        }
        for link in [
            "",
            "//evil.test",
            "/\\evil.test",
            "https://x.test",
            "javascript:x",
        ] {
            assert!(!is_local_link(link), "{link}");
        }
    }

    #[test]
    fn the_bell_names_its_unread_count() {
        assert_eq!(bell_label(0), "Avisos");
        assert_eq!(bell_label(3), "Avisos, 3 sin leer");
    }
}
