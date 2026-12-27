//! Audiences on the database (T5 of `odd/tasks/segmentacion.md`; S2, S5,
//! S8 and S9): what they mean, who may choose what and who reads the people
//! they reach, through the server functions as the signed-in account runs
//! them, in a world with two companies. Who reads a publication is proven in
//! `crate::comms`.

use leptos::prelude::ServerFnError;
use uuid::Uuid;

use super::audience::*;
use super::*;
use crate::permissions::roles::DENIED;
use crate::permissions::tests::{account, in_session, refusal, Situation, World};

/// Company A of [`World`] segmented (every person by the start of their
/// e-mail):
///
/// - Ventas: lucas, ana, sole and ines (deactivated); Tecnología: beto,
///   caro and the admin.
/// - Puesto Cajero: ana and beto. Sede Rosario: ana and lucas.
/// - Proyecto (everybody sees it): Norte is ana, beto and ines; Sur, lucas.
/// - Centro (only RR.HH. sees it): Uno is caro.
struct Fixture {
    pool: sqlx::PgPool,
    w: World,
    ventas: ValueKey,
    tecnologia: ValueKey,
    cajero: ValueKey,
    rosario: ValueKey,
    norte: ValueKey,
    sur: ValueKey,
    uno: ValueKey,
}

async fn one(pool: &sqlx::PgPool, sql: &str, tenant: Uuid) -> Uuid {
    sqlx::query_scalar(sql)
        .bind(tenant)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Runs a server function as `$who` (a [`Situation`]) of the fixture.
macro_rules! as_user {
    ($f:ident, $who:ident, $call:expr) => {
        in_session(&$f.pool, &$f.w.get(Situation::$who).token, || $call).await
    };
}

impl Fixture {
    async fn new(pool: &sqlx::PgPool) -> Self {
        let w = World::build(pool).await;
        let a = w.a;
        let system = |axis: AxisKey, id: Uuid| ValueKey { axis, id };
        let ventas = one(
            pool,
            "SELECT id FROM departments WHERE tenant_id = $1 AND name = 'Ventas'",
            a,
        )
        .await;
        let tecnologia = one(
            pool,
            "SELECT id FROM departments WHERE tenant_id = $1 AND name = 'Tecnología'",
            a,
        )
        .await;
        let cajero = one(
            pool,
            "INSERT INTO positions (tenant_id, name) VALUES ($1, 'Cajero') RETURNING id",
            a,
        )
        .await;
        let rosario = one(
            pool,
            "INSERT INTO locations (tenant_id, name) VALUES ($1, 'Rosario') RETURNING id",
            a,
        )
        .await;
        for (column, text, id, people) in [
            ("position_id", "position = 'Cajero'", cajero, [w.r1, w.boss]),
            (
                "location_id",
                "location = 'Rosario'",
                rosario,
                [w.r1, w.lead],
            ),
        ] {
            sqlx::query(&format!(
                "UPDATE employees SET {column} = $1, {text} WHERE id = ANY($2)"
            ))
            .bind(id)
            .bind(people.to_vec())
            .execute(pool)
            .await
            .unwrap();
        }
        let admin = w.get(Situation::Admin).token.clone();
        let own = |name: &'static str, visibility, values: &'static [&'static str]| {
            let (pool, admin) = (pool.clone(), admin.clone());
            async move {
                let axis = in_session(&pool, &admin, || create_axis(name.into(), visibility))
                    .await
                    .unwrap();
                let mut keys = Vec::new();
                for value in values {
                    let value =
                        in_session(&pool, &admin, || create_value(axis.key, (*value).into()))
                            .await
                            .unwrap();
                    keys.push(value.key);
                }
                keys
            }
        };
        let proyecto = own("Proyecto", Visibility::Everyone, &["Norte", "Sur"]).await;
        let centro = own("Centro", Visibility::AdminsOnly, &["Uno"]).await;
        let (norte, sur, uno) = (proyecto[0], proyecto[1], centro[0]);
        for (value, person) in [
            (norte, w.r1),
            (norte, w.boss),
            (norte, w.r1x),
            (sur, w.lead),
            (uno, w.r3),
        ] {
            in_session(pool, &admin, || assign_person(value, person, None))
                .await
                .unwrap();
        }
        Self {
            pool: pool.clone(),
            ventas: system(AxisKey::Area, ventas),
            tecnologia: system(AxisKey::Area, tecnologia),
            cajero: system(AxisKey::Position, cajero),
            rosario: system(AxisKey::Location, rosario),
            norte,
            sur,
            uno,
            w,
        }
    }

    /// Who `audience` reaches, by the start of their e-mail, for RR.HH.;
    /// the reach is their number.
    async fn reached(&self, audience: Audience) -> Vec<String> {
        let f = self;
        let page = as_user!(f, Admin, reached_people(audience.clone(), None)).unwrap();
        let reach = as_user!(f, Admin, audience_reach(audience)).unwrap();
        assert_eq!((page.total, page.next.is_none()), (reach, true));
        assert_eq!(page.rows.len() as u64, reach);
        let ids: Vec<Uuid> = page.rows.iter().map(|row| row.id).collect();
        sqlx::query_scalar(
            "SELECT split_part(email, '@', 1) FROM employees WHERE id = ANY($1) ORDER BY 1",
        )
        .bind(ids)
        .fetch_all(&self.pool)
        .await
        .unwrap()
    }
}

#[sqlx::test]
async fn an_audience_is_any_value_of_an_axis_and_every_axis(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let (norte, sur, uno) = (f.norte, f.sur, f.uno);
    let (ventas, tecnologia) = (f.ventas, f.tecnologia);
    let (cajero, rosario) = (f.cajero, f.rosario);
    for (chosen, reached) in [
        // One axis: one value, or any of two.
        (vec![ventas], vec!["ana", "lucas", "sole"]),
        (vec![norte], vec!["ana", "beto"]),
        (vec![norte, sur], vec!["ana", "beto", "lucas"]),
        (vec![cajero], vec!["ana", "beto"]),
        (vec![rosario], vec!["ana", "lucas"]),
        // Two axes: both at once; who has none in one of them is out.
        (vec![ventas, norte], vec!["ana"]),
        (vec![ventas, norte, sur], vec!["ana", "lucas"]),
        (vec![ventas, tecnologia, norte], vec!["ana", "beto"]),
        (vec![tecnologia, uno], vec!["caro"]),
        // The three of the system and one of the company's own.
        (vec![ventas, cajero, rosario, norte], vec!["ana"]),
        // Nobody meets both.
        (vec![tecnologia, sur], vec![]),
        (vec![rosario, uno], vec![]),
    ] {
        assert_eq!(
            f.reached(Audience::of(chosen.clone())).await,
            reached,
            "{chosen:?}"
        );
        // In whatever order, and once.
        let mut again = chosen.clone();
        again.reverse();
        again.push(chosen[0]);
        assert_eq!(Audience::of(again), Audience::of(chosen));
    }
    // The whole company: its active people, with or without a value.
    let active: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM employees WHERE tenant_id = $1 AND status = 'active'",
    )
    .bind(f.w.a)
    .fetch_one(&pool)
    .await
    .unwrap();
    let everyone = f.reached(Audience::Everyone).await;
    assert_eq!(everyone.len() as i64, active);
    assert!(!everyone.contains(&"ines".to_owned()), "{everyone:?}");
    // Nothing chosen is no audience.
    let nothing = Audience::Segments(Vec::new());
    for answer in [
        as_user!(f, Admin, audience_reach(nothing.clone())).map(|_| ()),
        as_user!(f, Admin, reached_people(nothing.clone(), None)).map(|_| ()),
    ] {
        assert_eq!(refusal(answer), NOTHING_CHOSEN);
    }
}

#[sqlx::test]
async fn each_one_is_offered_the_axes_they_may_address_to(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    // An archived value, and an axis left without any.
    as_user!(f, Admin, archive_value(f.sur, true)).unwrap();
    let empty = as_user!(f, Admin, create_axis("Turno".into(), Visibility::Everyone));
    let noche = as_user!(f, Admin, create_value(empty.unwrap().key, "Noche".into())).unwrap();
    as_user!(f, Admin, archive_value(noche.key, true)).unwrap();
    let private = as_user!(
        f,
        Admin,
        create_axis("Convenio".into(), Visibility::SelfAndAdmins)
    );
    as_user!(
        f,
        Admin,
        create_value(private.unwrap().key, "Comercio".into())
    )
    .unwrap();
    let read = |axes: Vec<AudienceAxis>| -> Vec<(String, Vec<String>)> {
        axes.into_iter()
            .map(|axis| {
                let values = axis.values.into_iter().map(|value| value.name).collect();
                (axis.name, values)
            })
            .collect()
    };
    let row = |name: &str, values: &[&str]| {
        let values = values.iter().map(|value| (*value).to_owned()).collect();
        (name.to_owned(), values)
    };
    let shared = vec![
        row("Área", &["Tecnología", "Ventas"]),
        row("Puesto", &["Cajero"]),
        row("Sede", &["Rosario"]),
        row("Proyecto", &["Norte"]),
    ];
    let mut every = shared.clone();
    every.push(row("Centro", &["Uno"]));
    every.push(row("Convenio", &["Comercio"]));
    let admin = as_user!(f, Admin, audience_options()).unwrap();
    assert_eq!(admin[0].key, AxisKey::Area);
    assert_eq!(admin[3].values[0].key, f.norte);
    assert_eq!(read(admin), every);
    assert_eq!(
        read(as_user!(f, Leader, audience_options()).unwrap()),
        shared
    );
    assert_eq!(
        read(as_user!(f, Plain, audience_options()).unwrap()),
        shared
    );
    // Another company: its own.
    let theirs = read(as_user!(f, OtherAdmin, audience_options()).unwrap());
    assert_eq!(theirs, [row("Área", &["Oficina", "Planta"])]);
}

#[sqlx::test]
async fn a_value_one_may_not_choose_is_refused(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let theirs = one(
        &pool,
        "SELECT id FROM departments WHERE tenant_id = $1 ORDER BY name LIMIT 1",
        f.w.b,
    )
    .await;
    let foreign = |axis| ValueKey { axis, id: theirs };
    let unknown = ValueKey {
        axis: f.norte.axis,
        id: Uuid::new_v4(),
    };
    let crossed = ValueKey {
        axis: f.uno.axis,
        id: f.norte.id,
    };
    // Alone, or among others that are fine.
    for bad in [
        foreign(AxisKey::Area),
        foreign(AxisKey::Position),
        foreign(AxisKey::Location),
        foreign(f.norte.axis),
        unknown,
        crossed,
    ] {
        for chosen in [vec![bad], vec![f.ventas, f.norte, bad]] {
            let audience = Audience::of(chosen);
            let answer = as_user!(f, Admin, audience_reach(audience.clone()));
            assert_eq!(refusal(answer), VALUE_NOT_FOUND, "{bad:?}");
            let answer = as_user!(f, Admin, reached_people(audience, None));
            assert_eq!(refusal(answer), VALUE_NOT_FOUND, "{bad:?}");
        }
    }
    // S9: an axis not everybody sees, like one that does not exist; RR.HH.
    // uses it.
    let private = Audience::of(vec![f.ventas, f.uno]);
    for answer in [
        as_user!(f, Plain, audience_reach(private.clone())),
        as_user!(f, Leader, audience_reach(private.clone())),
    ] {
        assert_eq!(refusal(answer), VALUE_NOT_FOUND);
    }
    assert_eq!(as_user!(f, Admin, audience_reach(private)).unwrap(), 0);
    let shared = Audience::of(vec![f.ventas, f.norte]);
    assert_eq!(as_user!(f, Plain, audience_reach(shared)).unwrap(), 1);
    // S8: archived.
    as_user!(f, Admin, archive_value(f.norte, true)).unwrap();
    let old = Audience::of(vec![f.norte]);
    let answer = as_user!(f, Admin, audience_reach(old));
    assert_eq!(refusal(answer), ARCHIVED_CHOSEN);
    // A private one, archived or not, says the same to who may not see it.
    as_user!(f, Admin, archive_value(f.uno, true)).unwrap();
    let answer = as_user!(f, Plain, audience_reach(Audience::of(vec![f.uno])));
    assert_eq!(refusal(answer), VALUE_NOT_FOUND);
}

/// Whatever a request repeats or piles up: each value counts once, and more
/// than [`MAX_VALUES`] different ones are refused before they are looked for.
#[sqlx::test]
async fn an_audience_has_each_value_once_and_not_too_many(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let once = Audience::of(vec![f.ventas]);
    let repeated = Audience::Segments(vec![f.ventas; MAX_VALUES + 1]);
    assert_eq!(
        as_user!(f, Admin, audience_reach(repeated.clone())).unwrap(),
        as_user!(f, Admin, audience_reach(once.clone())).unwrap()
    );
    assert_eq!(
        as_user!(f, Admin, reached_people(repeated, None)).unwrap(),
        as_user!(f, Admin, reached_people(once, None)).unwrap()
    );
    let unknown = |n: usize| {
        let values = (0..n as u128).map(|id| ValueKey {
            axis: AxisKey::Area,
            id: Uuid::from_u128(id),
        });
        Audience::Segments(values.collect())
    };
    for (n, why) in [
        (MAX_VALUES, VALUE_NOT_FOUND),
        (MAX_VALUES + 1, TOO_MANY_VALUES),
    ] {
        let answer = as_user!(f, Admin, audience_reach(unknown(n)));
        assert_eq!(refusal(answer), why, "{n}");
        let answer = as_user!(f, Admin, reached_people(unknown(n), None));
        assert_eq!(refusal(answer), why, "{n}");
    }
    assert!(TOO_MANY_VALUES.contains(&MAX_VALUES.to_string()));
}

#[sqlx::test]
async fn only_rrhh_reads_the_people_and_only_who_publishes_the_reach(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let ventas = Audience::of(vec![f.ventas]);
    for answer in [
        as_user!(f, Leader, reached_people(ventas.clone(), None)),
        as_user!(f, Plain, reached_people(ventas.clone(), None)),
        as_user!(f, Plain, reached_people(Audience::Everyone, None)),
    ] {
        assert_eq!(refusal(answer), DENIED);
    }
    let signed_out: Result<u64, ServerFnError> =
        in_session(&pool, "nadie", || audience_reach(ventas.clone())).await;
    assert_eq!(refusal(signed_out), "Necesitás iniciar sesión.");
    let signed_out = in_session(&pool, "nadie", audience_options).await;
    assert_eq!(refusal(signed_out), "Necesitás iniciar sesión.");
    // Whoever does not publish asks for no reach.
    sqlx::query("DELETE FROM role_permissions WHERE permission = 'comunicacion.publicar'")
        .execute(&pool)
        .await
        .unwrap();
    let answer = as_user!(f, Plain, audience_reach(ventas.clone()));
    assert_eq!(refusal(answer), DENIED);
    assert_eq!(
        refusal(as_user!(f, Plain, audience_options())),
        DENIED,
        "nor what there is to choose"
    );
    // Another company's RR.HH. reaches their own people only.
    let theirs = as_user!(f, OtherAdmin, reached_people(Audience::Everyone, None)).unwrap();
    let ours: Vec<Uuid> = sqlx::query_scalar("SELECT id FROM employees WHERE tenant_id = $1")
        .bind(f.w.a)
        .fetch_all(&pool)
        .await
        .unwrap();
    assert!(!theirs.rows.is_empty());
    assert!(theirs.rows.iter().all(|row| !ours.contains(&row.id)));
}

#[sqlx::test]
async fn the_people_reached_come_in_pages_by_name(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    for n in 0..60 {
        crate::permissions::tests::legajo(
            &pool,
            f.w.a,
            &format!("p{n:02}@muchos.dev"),
            Some(f.tecnologia.id),
            None,
            "active",
        )
        .await;
    }
    sqlx::query("UPDATE employees SET first_name = 'Bruno' WHERE email LIKE '%@muchos.dev'")
        .execute(&pool)
        .await
        .unwrap();
    let audience = Audience::of(vec![f.tecnologia]);
    // By name, and by id among those called the same.
    let sorted: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM employees WHERE department_id = $1 AND status = 'active' \
         ORDER BY first_name COLLATE \"und-x-icu\", last_name COLLATE \"und-x-icu\", id",
    )
    .bind(f.tecnologia.id)
    .fetch_all(&pool)
    .await
    .unwrap();
    let mut seen = Vec::new();
    let mut after = None;
    // One more than there should be: a cursor that does not move ends too.
    for pages in 1..=3 {
        let page = as_user!(f, Admin, reached_people(audience.clone(), after)).unwrap();
        assert_eq!(page.total, 63);
        seen.extend(page.rows.into_iter().map(|row| row.id));
        after = page.next;
        if after.is_none() {
            assert_eq!(pages, 2);
            break;
        }
    }
    assert_eq!(after, None, "it ends");
    assert_eq!(seen, sorted, "in order");
    assert_eq!(seen.len(), 63);
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), 63, "each once");
}

#[test]
fn what_an_audience_says() {
    let line = |axis: &str, values: &[&str]| AudienceLine {
        axis: axis.into(),
        values: values.iter().map(|value| (*value).to_owned()).collect(),
    };
    for (label, text) in [
        (AudienceLabel::Everyone, "Toda la empresa"),
        (AudienceLabel::Hidden, "Audiencia segmentada"),
        (
            AudienceLabel::Segments(vec![line("Área", &["Depósito"])]),
            "Área: Depósito",
        ),
        (
            AudienceLabel::Segments(vec![
                line("Área", &["Atención", "Depósito", "Reparto"]),
                line("Sede", &["Rosario", "Salta"]),
            ]),
            "Área: Atención, Depósito o Reparto · Sede: Rosario o Salta",
        ),
    ] {
        assert_eq!(label.text(), text);
    }
}

#[test]
fn an_audience_goes_in_a_form_field_and_comes_back() {
    let id = Uuid::from_u128(7);
    for audience in [
        Audience::Everyone,
        Audience::of(vec![
            ValueKey {
                axis: AxisKey::Area,
                id,
            },
            ValueKey {
                axis: AxisKey::Custom(id),
                id,
            },
        ]),
    ] {
        assert_eq!(
            Audience::from_field(Some(&audience.to_field())),
            Ok(audience)
        );
    }
    // No field is the whole company; anything unreadable never is.
    for blank in [None, Some(""), Some("  ")] {
        assert_eq!(Audience::from_field(blank), Ok(Audience::Everyone));
    }
    for bad in ["todos", "{}", "null", "[]", "{\"Segments\":[1]}"] {
        assert_eq!(
            Audience::from_field(Some(bad)),
            Err(AUDIENCE_INVALID),
            "{bad}"
        );
    }
}

/// An account without a legajo publishes nothing, but reads what there is
/// to choose, as before (S18).
#[sqlx::test]
async fn an_account_without_a_legajo_reads_the_options(pool: sqlx::PgPool) {
    let f = Fixture::new(&pool).await;
    let (_, token) = account(&pool, f.w.a, "sin@a.dev", "employee", None).await;
    let axes = in_session(&pool, &token, audience_options).await.unwrap();
    assert_eq!(axes.len(), 4);
}
