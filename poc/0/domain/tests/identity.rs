#![forbid(unsafe_code)]

use kor::prelude::*;
use p1_domain::{Country, Todo, TodoId};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[test]
fn a_fresh_identity_is_available_before_any_write() {
    let before = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let title = "Ship something useful".to_owned();
    let todo = new!(Todo { title, done: false });
    let id: Id<Todo> = todo.id;
    let reserved = TodoId::fresh();
    let after = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();

    assert_eq!(todo.key(), id);
    assert!(reserved > id);
    for TodoId(raw) in [id, reserved] {
        let value: linqr::Uuid = raw;
        let bytes = value.to_bytes();
        assert_eq!(bytes[6] >> 4, 7);
        assert_eq!(bytes[8] >> 6, 0b10);
        let millis = value.as_u128() >> 80;
        // The monotonic allocator retains its timestamp across small clock corrections.
        let skew = Duration::from_secs(1);
        let earliest = before.min(after).saturating_sub(skew);
        let latest = before.max(after) + skew;
        assert!((earliest.as_millis()..=latest.as_millis()).contains(&millis));
    }
}

#[test]
fn generated_keys_round_trip_fresh_and_supplied_ids() {
    let supplied = TodoId(linqr::Uuid::from_u128(
        0x550e_8400_e29b_41d4_a716_4466_5544_0000,
    ));
    assert_eq!(supplied.to_string(), "550e8400-e29b-41d4-a716-446655440000");
    for id in [TodoId::fresh(), supplied] {
        assert_eq!(id.to_string().parse::<TodoId>().unwrap(), id);
    }
    for invalid in ["", "not-an-id", "550e8400-e29b-41d4-a716-44665544000z"] {
        let error = invalid.parse::<TodoId>().unwrap_err();
        let diagnostic: &dyn std::error::Error = &error;
        assert!(diagnostic.to_string().contains("TodoId"));
    }
}

#[test]
fn one_rule_filters_rows_and_key_lookups() -> Result<(), linqr::EvalError> {
    let supplied = TodoId(linqr::Uuid::from_u128(42));
    let todos = vec![
        Todo {
            id: supplied,
            title: "Already shipped".into(),
            done: true,
        },
        new!(Todo {
            title: "Plan the next release".into(),
            done: false
        }),
    ];
    let pending = Todo::pending();
    assert!(pending.matches(&todos[1])?);
    assert_eq!(todos.query(pending.test()).count()?, 1);
    assert!(todos.query(pending.test()).find(supplied)?.is_none());
    assert_eq!(todos.find(supplied)?.unwrap().title, "Already shipped");
    let id = todos[1].id;
    assert_eq!(todos.query(pending.test()).find(id)?.unwrap().id, id);
    assert_eq!(todos.query(|t| t.id == id).count()?, 1);
    Ok(())
}

#[test]
fn the_country_code_is_the_whole_key() -> Result<(), linqr::EvalError> {
    let countries = vec![Country {
        code: "BR".into(),
        name: "Brazil".into(),
    }];
    let code: &Id<Country> = &countries[0].code;
    assert_eq!(countries.find(code)?.unwrap().name, "Brazil");
    assert_eq!(countries.find(code.as_str())?.unwrap().key(), "BR");
    assert!(countries.find("PT")?.is_none());
    Ok(())
}

#[entity]
pub struct Revision {
    pub id: i64,
}

#[entity]
pub struct Account {
    #[key]
    pub id: String,
}

impl Account {
    pub fn new_id() -> String {
        "member".into()
    }
}

#[test]
fn an_existing_id_field_keeps_its_declared_type() -> Result<(), linqr::EvalError> {
    let revisions = vec![Revision { id: 7 }];
    let number: Id<Revision> = 7_i64;
    assert_eq!(revisions.find(number)?.unwrap().id, number);
    let account: Id<Account> = Account::new_id();
    assert_eq!(Account { id: account }.key(), "member");
    Ok(())
}

#[entity]
pub struct Translation {
    #[key]
    pub todo: Id<Todo>,
    #[key]
    pub country: Id<Country>,
    pub title: String,
}

#[test]
fn a_composite_key_uses_each_part_in_declaration_order() -> Result<(), linqr::EvalError> {
    let todo = TodoId::fresh();
    let translations = vec![
        Translation {
            todo,
            country: "BR".into(),
            title: "Publicar".into(),
        },
        Translation {
            todo,
            country: "US".into(),
            title: "Publish".into(),
        },
    ];
    let key: Id<Translation> = (todo, "BR".to_owned());
    assert_eq!(translations[0].key(), key);
    assert_eq!(translations.find(key)?.unwrap().title, "Publicar");
    assert_eq!(translations.find((todo, "US"))?.unwrap().title, "Publish");
    assert!(translations.find((TodoId::fresh(), "US"))?.is_none());
    Ok(())
}
