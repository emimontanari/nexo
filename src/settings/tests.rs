//! The general settings of the organization (S4, S6 and S11 of
//! `odd/tasks/usuarios-roles-ajustes.md`, T4 and T6): every rule and its
//! message, the colour and its shades, and on the database who reads and
//! saves them, that a refusal writes nothing, and that the zone saved here
//! is the one the rest of the app reads. The HTTP boundary and the shells
//! are proven in `crate::router` (`settings_http`).

use chrono::{DateTime, NaiveDate, Utc};
use uuid::Uuid;

use super::brand::{
    brand_style, contrast_with_white, parse_hex, shades, swatch_of, Shades, DEFAULT_BRAND,
    MIN_CONTRAST, SWATCHES,
};
use super::{
    check, check_color, check_email, check_name, is_rule, low_contrast, ssr, OrgBrand,
    SettingsInput, COLOR_INVALID, DENIED, EMAIL_INVALID, EMAIL_REQUIRED, EMAIL_TOO_LONG, LOCALE,
    NAME_REQUIRED, NAME_TOO_LONG, SAVE_FAILED, ZONE_INVALID,
};
use crate::auth::{AuthUser, Role};
use crate::tenant::DEMO_ORG_ID;

// ---------------------------------------------------------------------------
// The rules
// ---------------------------------------------------------------------------

#[test]
fn the_name_is_trimmed_and_holds_one_to_eighty_characters() {
    assert_eq!(check_name("  Nexo Demo  "), Ok("Nexo Demo".to_owned()));
    assert_eq!(check_name(""), Err(NAME_REQUIRED));
    assert_eq!(check_name(" \t "), Err(NAME_REQUIRED));
    let eighty = "ñ".repeat(80);
    assert_eq!(check_name(&format!(" {eighty} ")), Ok(eighty.clone()));
    assert_eq!(check_name(&format!("{eighty}a")), Err(NAME_TOO_LONG));
}

#[test]
fn the_support_email_must_be_an_address_of_up_to_254_characters() {
    assert_eq!(
        check_email(" rrhh@nexo.dev "),
        Ok("rrhh@nexo.dev".to_owned())
    );
    assert_eq!(
        check_email("soporte.rrhh+ajustes@mi-empresa.com.ar"),
        Ok("soporte.rrhh+ajustes@mi-empresa.com.ar".to_owned())
    );
    assert_eq!(check_email(""), Err(EMAIL_REQUIRED));
    assert_eq!(check_email("   "), Err(EMAIL_REQUIRED));
    for bad in [
        "rrhh",
        "rrhh@",
        "@nexo.dev",
        "rrhh@nexo",
        "rrhh@@nexo.dev",
        "rr hh@nexo.dev",
        "rrhh@nexo..dev",
        ".rrhh@nexo.dev",
        "rrhh.@nexo.dev",
        "rr..hh@nexo.dev",
        "rrhh@-nexo.dev",
        "rrhh@nexo-.dev",
        "rrhh@nexo.dev.",
        "<rrhh>@nexo.dev",
        "rrhh;x@nexo.dev",
    ] {
        assert_eq!(check_email(bad), Err(EMAIL_INVALID), "{bad}");
    }
    // 64 characters before the `@` at most.
    let local = "a".repeat(64);
    assert!(check_email(&format!("{local}@nexo.dev")).is_ok());
    assert_eq!(
        check_email(&format!("{local}a@nexo.dev")),
        Err(EMAIL_INVALID)
    );
    // 254 in all at most.
    let domain = format!("{}.dev", "b".repeat(63));
    let at_254 = format!(
        "{}@{}.{}.{}",
        "a".repeat(60),
        domain,
        domain,
        "c".repeat(57)
    );
    assert_eq!(at_254.chars().count(), 254);
    assert_eq!(check_email(&at_254), Ok(at_254.clone()));
    assert_eq!(check_email(&format!("a{at_254}")), Err(EMAIL_TOO_LONG));
}

#[test]
fn a_colour_is_hex_rrggbb_upper_cased_and_the_default_stores_nothing() {
    assert_eq!(check_color(None), Ok(None));
    assert_eq!(check_color(Some("  ")), Ok(None));
    assert_eq!(check_color(Some(DEFAULT_BRAND)), Ok(None));
    assert_eq!(check_color(Some("#155dfc")), Ok(None));
    assert_eq!(
        check_color(Some(" #0f766e ")),
        Ok(Some("#0F766E".to_owned()))
    );
    for bad in ["0F766E", "#0F766", "#0F766E0", "#0G766E", "teal", "#FFF"] {
        assert_eq!(
            check_color(Some(bad)),
            Err(COLOR_INVALID.to_owned()),
            "{bad}"
        );
    }
}

#[test]
fn a_colour_needs_four_and_a_half_to_one_with_white_text() {
    // The boundary: #767676 is 4.54:1, #777777 4.48:1.
    assert!(contrast_with_white(parse_hex("#767676").unwrap()) >= MIN_CONTRAST);
    assert_eq!(check_color(Some("#767676")), Ok(Some("#767676".to_owned())));
    assert!(contrast_with_white(parse_hex("#777777").unwrap()) < MIN_CONTRAST);
    assert_eq!(
        check_color(Some("#777777")),
        Err(
            "Con este color, el texto blanco de los botones no se lee (contraste 4,4:1; \
             hace falta 4,5:1). Elegí un tono más oscuro."
                .to_owned()
        )
    );
    // The design's example.
    assert_eq!(
        check_color(Some("#F5B700")),
        Err(
            "Con este color, el texto blanco de los botones no se lee (contraste 1,8:1; \
             hace falta 4,5:1). Elegí un tono más oscuro."
                .to_owned()
        )
    );
    // Shown truncated, so a ratio under the minimum never reads as 4,5.
    assert!(low_contrast(4.499).contains("(contraste 4,4:1;"));
    assert!((contrast_with_white([255, 255, 255]) - 1.0).abs() < 1e-9);
    assert!((contrast_with_white([0, 0, 0]) - 21.0).abs() < 1e-9);
}

#[test]
fn the_recommended_colours_follow_the_design_and_all_pass() {
    assert_eq!(
        SWATCHES.map(|swatch| (swatch.key, swatch.name, swatch.hex)),
        [
            ("azul", "Azul", "#155DFC"),
            ("celeste", "Celeste", "#0069A8"),
            ("turquesa", "Turquesa", "#00786F"),
            ("verde", "Verde", "#007A55"),
            ("ambar", "Ámbar", "#BB4D00"),
            ("pizarra", "Pizarra", "#0F172B"),
        ]
    );
    for swatch in SWATCHES {
        let ratio = contrast_with_white(parse_hex(swatch.hex).unwrap());
        assert!(ratio >= 5.0, "{}: {ratio}", swatch.name);
        assert_eq!(swatch_of(&swatch.hex.to_lowercase()), Some(swatch));
    }
    assert_eq!(swatch_of("#0F766E"), None);
}

#[test]
fn the_shades_mix_the_colour_in_oklab_like_the_default_scale() {
    // The default blue gives back, within a step of each channel, the
    // tokens it stands for: blue-50, blue-100 and its own 600; the 700
    // keeps the hue and the lightness of blue-700 (48.6 % against 48.8 %).
    let default = shades(DEFAULT_BRAND).unwrap();
    assert_eq!(default.c600, "#155DFC");
    let near = |hex: &str, tailwind: &str| {
        let (a, b) = (parse_hex(hex).unwrap(), parse_hex(tailwind).unwrap());
        a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 6)
    };
    assert!(near(&default.c50, "#EFF6FF"), "{default:?}");
    assert!(near(&default.c100, "#DBEAFE"), "{default:?}");
    // A chosen colour: pinned, so the markup is stable.
    assert_eq!(
        shades("#0F766E"),
        Some(Shades {
            c50: "#F2F6F6".to_owned(),
            c100: "#DEEAE8".to_owned(),
            c600: "#0F766E".to_owned(),
            c700: "#0B645D".to_owned(),
        })
    );
    // The darker shade only gains contrast with white.
    for swatch in SWATCHES {
        let shades = shades(swatch.hex).unwrap();
        assert!(
            contrast_with_white(parse_hex(&shades.c700).unwrap())
                > contrast_with_white(parse_hex(swatch.hex).unwrap())
        );
    }
    assert_eq!(shades("#12345"), None);
}

#[test]
fn the_style_redefines_the_brand_tokens_or_nothing() {
    assert_eq!(brand_style(None), None);
    assert_eq!(brand_style(Some("rojo")), None);
    assert_eq!(
        brand_style(Some("#0F766E")).as_deref(),
        Some(
            "--color-brand-50:#F2F6F6;--color-brand-100:#DEEAE8;--color-brand-600:#0F766E;\
             --color-brand-700:#0B645D;--color-sidebar-collab-active:#F2F6F6"
        )
    );
}

#[test]
fn the_form_checks_in_its_order_and_knows_its_refusals() {
    let input = SettingsInput {
        name: " ".into(),
        support_email: "x".into(),
        time_zone: "America/Santiago".into(),
        brand_color: Some("#FFFFFF".into()),
    };
    assert_eq!(check(&input), Err(NAME_REQUIRED.to_owned()));
    let input = SettingsInput {
        name: "Nexo".into(),
        ..input
    };
    assert_eq!(check(&input), Err(EMAIL_INVALID.to_owned()));
    for rule in [
        DENIED,
        NAME_REQUIRED,
        NAME_TOO_LONG,
        EMAIL_REQUIRED,
        EMAIL_TOO_LONG,
        EMAIL_INVALID,
        ZONE_INVALID,
        COLOR_INVALID,
        &low_contrast(1.8),
    ] {
        assert!(is_rule(rule), "{rule}");
    }
    for failure in [
        SAVE_FAILED,
        crate::leaves::failures::UNEXPECTED_FAILURE,
        "error",
    ] {
        assert!(!is_rule(failure), "{failure}");
    }
}

// ---------------------------------------------------------------------------
// The database
// ---------------------------------------------------------------------------

/// A signed-in account of `tenant` with `role` (a real row: the change log
/// of the zone points at it).
pub(super) async fn account(
    pool: &sqlx::PgPool,
    tenant: Uuid,
    email: &str,
    role: Role,
) -> AuthUser {
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO users (tenant_id, email, password_hash, role) \
         VALUES ($1, $2, 'x', $3) RETURNING id",
    )
    .bind(tenant)
    .bind(email)
    .bind(match role {
        Role::Admin => "admin",
        Role::Leader => "leader",
        Role::Employee => "employee",
    })
    .fetch_one(pool)
    .await
    .unwrap();
    AuthUser {
        id,
        tenant_id: tenant,
        email: email.into(),
        role,
        employee_id: None,
        employee_full_name: None,
    }
}

pub(super) async fn other_company(pool: &sqlx::PgPool) -> Uuid {
    sqlx::query_scalar(
        "INSERT INTO organizations (name, slug, time_zone) \
         VALUES ('Otra', 'otra', 'Europe/Madrid') RETURNING id",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

/// Everything stored of `tenant`'s settings, and its zone's change log.
async fn stored(pool: &sqlx::PgPool, tenant: Uuid) -> (Vec<String>, i64) {
    let row: (String, Option<String>, String, String, Option<String>) = sqlx::query_as(
        "SELECT name, support_email, locale, time_zone, brand_color \
         FROM organizations WHERE id = $1",
    )
    .bind(tenant)
    .fetch_one(pool)
    .await
    .unwrap();
    let logged: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM leave_policy_changes WHERE tenant_id = $1 AND field = 'time_zone'",
    )
    .bind(tenant)
    .fetch_one(pool)
    .await
    .unwrap();
    (
        vec![
            row.0,
            row.1.unwrap_or_default(),
            row.2,
            row.3,
            row.4.unwrap_or_default(),
        ],
        logged,
    )
}

fn valid() -> SettingsInput {
    SettingsInput {
        name: "Cooperativa Andina".into(),
        support_email: "rrhh@andina.test".into(),
        time_zone: "Asia/Tokyo".into(),
        brand_color: Some("#0F766E".into()),
    }
}

fn refusal<T: std::fmt::Debug>(result: Result<T, leptos::prelude::ServerFnError>) -> String {
    crate::attendance::clock::refusal_text(&result.expect_err("refused"))
}

#[sqlx::test(migrations = "./migrations")]
async fn rrhh_reads_the_settings_of_its_own_company_only(pool: sqlx::PgPool) {
    let admin = account(&pool, DEMO_ORG_ID, "rrhh@nexo.test", Role::Admin).await;
    let other = other_company(&pool).await;
    let other_admin = account(&pool, other, "rrhh@otra.test", Role::Admin).await;

    let view = ssr::load(&pool, &admin).await.unwrap();
    assert_eq!(view.settings.name, "Nexo Demo");
    assert_eq!(view.settings.support_email, "");
    assert_eq!(view.settings.locale, LOCALE);
    assert_eq!(view.settings.time_zone, "America/Argentina/Buenos_Aires");
    assert_eq!(view.settings.brand_color, None);
    // The zones of the vacation policies' list, the company's own first.
    assert_eq!(view.zones[0], "America/Argentina/Buenos_Aires");
    assert!(view.zones.iter().any(|zone| zone == "Asia/Tokyo"));
    assert!(!view
        .zones
        .iter()
        .any(|zone| zone == "UTC" || zone.starts_with("Etc/")));
    assert_eq!(
        view.zones
            .iter()
            .filter(|zone| *zone == "America/Argentina/Buenos_Aires")
            .count(),
        1
    );

    let view = ssr::load(&pool, &other_admin).await.unwrap();
    assert_eq!(
        (
            view.settings.name.as_str(),
            view.settings.time_zone.as_str()
        ),
        ("Otra", "Europe/Madrid")
    );

    for role in [Role::Leader, Role::Employee] {
        let reader = account(&pool, DEMO_ORG_ID, &format!("{role:?}@nexo.test"), role).await;
        assert_eq!(refusal(ssr::load(&pool, &reader).await), DENIED, "{role:?}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn each_refusal_leaves_the_settings_as_they_were(pool: sqlx::PgPool) {
    let admin = account(&pool, DEMO_ORG_ID, "rrhh@nexo.test", Role::Admin).await;
    let before = stored(&pool, DEMO_ORG_ID).await;
    let long_email = format!("{}@nexo.dev", "a".repeat(246));
    let cases: Vec<(SettingsInput, String)> = vec![
        (
            SettingsInput {
                name: "   ".into(),
                ..valid()
            },
            NAME_REQUIRED.into(),
        ),
        (
            SettingsInput {
                name: "a".repeat(81),
                ..valid()
            },
            NAME_TOO_LONG.into(),
        ),
        (
            SettingsInput {
                support_email: " ".into(),
                ..valid()
            },
            EMAIL_REQUIRED.into(),
        ),
        (
            SettingsInput {
                support_email: "rrhh.andina.test".into(),
                ..valid()
            },
            EMAIL_INVALID.into(),
        ),
        (
            SettingsInput {
                support_email: long_email,
                ..valid()
            },
            EMAIL_TOO_LONG.into(),
        ),
        (
            SettingsInput {
                time_zone: "Marte/Olimpo".into(),
                ..valid()
            },
            ZONE_INVALID.into(),
        ),
        (
            SettingsInput {
                time_zone: "UTC".into(),
                ..valid()
            },
            ZONE_INVALID.into(),
        ),
        (
            SettingsInput {
                time_zone: "".into(),
                ..valid()
            },
            ZONE_INVALID.into(),
        ),
        (
            SettingsInput {
                brand_color: Some("#0F766".into()),
                ..valid()
            },
            COLOR_INVALID.into(),
        ),
        (
            SettingsInput {
                brand_color: Some("#777777".into()),
                ..valid()
            },
            low_contrast(contrast_with_white([0x77; 3])),
        ),
    ];
    for (input, message) in cases {
        assert_eq!(
            refusal(ssr::save(&pool, &admin, &input).await),
            message,
            "{input:?}"
        );
        assert_eq!(stored(&pool, DEMO_ORG_ID).await, before, "{input:?}");
    }
    // Someone who is not RR.HH. cannot save, even a valid form.
    for role in [Role::Leader, Role::Employee] {
        let writer = account(&pool, DEMO_ORG_ID, &format!("{role:?}@nexo.test"), role).await;
        assert_eq!(
            refusal(ssr::save(&pool, &writer, &valid()).await),
            DENIED,
            "{role:?}"
        );
        assert_eq!(stored(&pool, DEMO_ORG_ID).await, before, "{role:?}");
    }
}

#[sqlx::test(migrations = "./migrations")]
async fn a_save_that_fails_halfway_writes_nothing_not_even_the_zone(pool: sqlx::PgPool) {
    let admin = account(&pool, DEMO_ORG_ID, "rrhh@nexo.test", Role::Admin).await;
    // The write of the rest fails after the zone's: a trigger refuses the
    // name, as a database failure would.
    sqlx::raw_sql(
        "CREATE FUNCTION nexo_test_refuse_name() RETURNS trigger AS $$ \
         BEGIN \
           IF NEW.name = 'Falla a mitad' THEN RAISE EXCEPTION 'falla de prueba'; END IF; \
           RETURN NEW; \
         END $$ LANGUAGE plpgsql; \
         CREATE TRIGGER nexo_test_refuse_name BEFORE UPDATE ON organizations \
         FOR EACH ROW EXECUTE FUNCTION nexo_test_refuse_name();",
    )
    .execute(&pool)
    .await
    .unwrap();
    let before = stored(&pool, DEMO_ORG_ID).await;
    let input = SettingsInput {
        name: "Falla a mitad".into(),
        ..valid()
    };
    assert_ne!(input.time_zone, before.0[3], "the zone changes too");
    let failed = ssr::save(&pool, &admin, &input).await;
    assert!(failed.is_err(), "{failed:?}");
    // Nothing at all: the zone, its change log and the rest as they were,
    // so the form's "No se guardaron los cambios" is true.
    assert_eq!(stored(&pool, DEMO_ORG_ID).await, before);
    assert_eq!(
        crate::leaves::clock::time_zone(&pool, DEMO_ORG_ID)
            .await
            .unwrap(),
        "America/Argentina/Buenos_Aires"
    );
}

/// The day it is at `at` for `tenant`, as every leave rule reads it.
async fn day_at(pool: &sqlx::PgPool, tenant: Uuid, at: &str) -> NaiveDate {
    let at: DateTime<Utc> = DateTime::parse_from_rfc3339(at).unwrap().into();
    crate::leaves::clock::today_at(pool, tenant, at)
        .await
        .unwrap()
}

#[sqlx::test(migrations = "./migrations")]
async fn a_save_writes_the_form_and_the_zone_the_app_reads(pool: sqlx::PgPool) {
    let admin = account(&pool, DEMO_ORG_ID, "rrhh@nexo.test", Role::Admin).await;
    let other = other_company(&pool).await;
    let other_before = stored(&pool, other).await;
    // 02:00 UTC on the 15th is still the 14th in Buenos Aires.
    let instant = "2026-12-15T02:00:00Z";
    assert_eq!(
        day_at(&pool, DEMO_ORG_ID, instant).await,
        NaiveDate::from_ymd_opt(2026, 12, 14).unwrap()
    );

    let input = SettingsInput {
        name: "  Cooperativa Andina ".into(),
        support_email: " rrhh@andina.test ".into(),
        time_zone: "Asia/Tokyo".into(),
        brand_color: Some("#0f766e".into()),
    };
    let saved = ssr::save(&pool, &admin, &input).await.unwrap();
    assert_eq!(saved.name, "Cooperativa Andina");
    assert_eq!(saved.support_email, "rrhh@andina.test");
    assert_eq!(saved.time_zone, "Asia/Tokyo");
    assert_eq!(saved.brand_color.as_deref(), Some("#0F766E"));
    assert_eq!(
        stored(&pool, DEMO_ORG_ID).await,
        (
            vec![
                "Cooperativa Andina".to_owned(),
                "rrhh@andina.test".to_owned(),
                "es-AR".to_owned(),
                "Asia/Tokyo".to_owned(),
                "#0F766E".to_owned(),
            ],
            1
        )
    );
    // The zone the rest of the app reads, with the policies' change log.
    assert_eq!(
        crate::leaves::clock::time_zone(&pool, DEMO_ORG_ID)
            .await
            .unwrap(),
        "Asia/Tokyo"
    );
    assert_eq!(
        day_at(&pool, DEMO_ORG_ID, instant).await,
        NaiveDate::from_ymd_opt(2026, 12, 15).unwrap()
    );
    let log: (Uuid, String, String) = sqlx::query_as(
        "SELECT changed_by, old_value, new_value FROM leave_policy_changes \
         WHERE tenant_id = $1 AND field = 'time_zone'",
    )
    .bind(DEMO_ORG_ID)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        log,
        (
            admin.id,
            "America/Argentina/Buenos_Aires".to_owned(),
            "Asia/Tokyo".to_owned()
        )
    );
    // The shells read the same name and colour.
    assert_eq!(
        ssr::brand(&pool, DEMO_ORG_ID).await.unwrap(),
        OrgBrand {
            name: "Cooperativa Andina".into(),
            brand_color: Some("#0F766E".into()),
        }
    );

    // Saving again the same zone logs nothing; the default colour is
    // stored as none (the shells render as before).
    let input = SettingsInput {
        brand_color: Some("#155DFC".into()),
        ..valid()
    };
    let saved = ssr::save(&pool, &admin, &input).await.unwrap();
    assert_eq!(saved.brand_color, None);
    let (values, logged) = stored(&pool, DEMO_ORG_ID).await;
    assert_eq!((values[4].as_str(), logged), ("", 1));

    // The policies screen writes the same zone the settings read.
    crate::vacaciones::admin::policies::save::save_zone(&pool, &admin, "America/Santiago")
        .await
        .unwrap();
    assert_eq!(
        ssr::load(&pool, &admin).await.unwrap().settings.time_zone,
        "America/Santiago"
    );

    // Another company is untouched.
    assert_eq!(stored(&pool, other).await, other_before);
}

#[sqlx::test(migrations = "./migrations")]
async fn a_failed_brand_read_shows_the_defaults(pool: sqlx::PgPool) {
    use leptos::prelude::*;
    // A company that cannot be read (here, one that does not exist).
    let missing = Uuid::new_v4();
    let read = ssr::brand(&pool, missing).await;
    assert!(read.is_err(), "{read:?}");
    let shown = ssr::shown_brand(missing, read);
    assert_eq!(shown, OrgBrand::default());
    // The shells render it with the default tokens: no style at all.
    Owner::new().with(|| {
        let shell = super::ShellBrand::provide(shown);
        assert_eq!(shell.style(), None);
        assert_eq!(shell.name().get_untracked(), "");
    });
    // A read that works shows what is stored.
    assert_eq!(
        ssr::shown_brand(DEMO_ORG_ID, ssr::brand(&pool, DEMO_ORG_ID).await),
        OrgBrand {
            name: "Nexo Demo".into(),
            brand_color: None,
        }
    );
}
