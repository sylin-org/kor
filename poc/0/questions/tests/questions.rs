#![forbid(unsafe_code)]

use linqr::ir::{Scalar, ValueKind};
use linqr::{Queryable, Uuid};
use linqr_store::sql::{
    RelationalDialect::{self, Postgres, SqliteHeadless},
    RelationalValue::{self, Bytes, I64, Text},
    bind_relational_params, compile_relational,
};
use linqr_store::{PhysicalTemplate, PhysicalWindow};
use p1_domain::{Todo, TodoId};
use p1_questions::{text, tracked};

const TENANT: i64 = 42;
const STAMPED: &[ValueKind] = &[
    ValueKind::Uuid,
    ValueKind::Str,
    ValueKind::Bool,
    ValueKind::I64,
];

fn both(
    (plan, params): (PhysicalTemplate, Vec<Scalar>),
    expected: &[ValueKind],
    check: impl Fn(RelationalDialect, &str, &[RelationalValue]),
) {
    assert_eq!(plan.mandatory_scope.len(), 1);
    assert!(matches!(plan.blocks.as_slice(), [block]
        if block.filter.is_some() && matches!(block.window, PhysicalWindow::Take(_))));

    for dialect in [SqliteHeadless, Postgres] {
        let compiled = compile_relational(&plan, dialect, false).unwrap();
        let sql = compiled
            .render_sql_with_tables(dialect.capabilities().placeholder_style, &["work_items"])
            .unwrap();
        let values = bind_relational_params(&compiled.binds, &params, dialect).unwrap();
        assert!(compiled.outputs.iter().map(|v| &v.kind).eq(expected));
        assert!(sql.contains(r#"FROM "work_items" AS _q0 WHERE "#));
        let marker = if dialect == Postgres { '$' } else { '?' };
        assert!(sql.contains(&format!(r#"_q0."tenant" = {marker}1"#)));
        assert!(sql.ends_with(&format!("LIMIT {marker}{}", values.len())));
        assert_eq!(values[0], I64(TENANT));
        check(dialect, &sql, &values);
    }
}

#[test]
fn pending_edits_and_titles_share_a_scoped_ordered_window() {
    let pending = Todo::pending()
        .query(|t| t.title != "hidden draft")
        .order_by(|t| (t.title, t.id))
        .take(3);
    let edits = tracked(TENANT, &pending.all()).unwrap();
    let titles = text(TENANT, &pending.select(|t| t.title).all()).unwrap();
    let expected = [I64(TENANT), Text("hidden draft".into()), I64(3)];
    both(edits, STAMPED, |_, sql, values| {
        assert!(
            sql.starts_with(r#"SELECT _q0."id", _q0."title", _q0."done", _q0."revision" FROM "#)
        );
        assert!(sql.contains(r#"NOT (_q0."done")"#));
        assert!(sql.contains("ORDER BY"));
        assert!(sql.contains(r#"_q0."id" ASC NULLS FIRST LIMIT"#));
        assert!(!sql.contains("hidden draft"));
        assert_eq!(values, expected);
    });
    both(titles, &[ValueKind::Str], |_, sql, values| {
        assert!(sql.starts_with(r#"SELECT _q0."title" FROM "#));
        assert!(!sql.contains("revision"));
        assert_eq!(values, expected);
    });
}

#[test]
fn find_binds_a_typed_id_and_reads_one_revision_with_the_value() {
    let id = TodoId(Uuid::from_u128(0x0196_b60e_519c_7010_9010_0000_0200_0061));
    let question = Todo::plan().find(id);
    both(
        tracked(TENANT, &question).unwrap(),
        STAMPED,
        |dialect, sql, values| {
            let key = if dialect == Postgres {
                RelationalValue::Uuid(id.0.as_u128())
            } else {
                Bytes(id.0.to_bytes().to_vec())
            };
            assert!(sql.contains(r#"_q0."id" = "#));
            assert_eq!(values, [I64(TENANT), key, I64(1)]);
        },
    );
}

#[test]
fn a_saved_predicate_can_request_its_first_complete_row() {
    both(
        tracked(TENANT, &Todo::pending().first()).unwrap(),
        STAMPED,
        |_, _, values| {
            assert_eq!(values, [I64(TENANT), I64(1)]);
        },
    );
}
