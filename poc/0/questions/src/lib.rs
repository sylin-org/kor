#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

use linqr::join::{JoinBackend, JoinSource, JoinStart, JoinTree, JoinedSource};
use linqr::{Fetch, Join, LinqSource, On, Queryable, SyncAdapter, ir::LogicalPlan};
use linqr_store::sql::{
    RelationalDialect as Dialect, RelationalValue as Value, compile_relational,
};
use linqr_store::{StorageRelation, lower_join_to_physical};
use std::borrow::Borrow;

#[derive(Queryable)]
struct Item {
    id: i64,
}

/// A catalog number is global. A shelf contains at most one copy of each number.
#[derive(Clone, Copy)]
pub enum Stock {
    Catalog,
    Shelf(Option<i64>),
}

struct Inventory(StorageRelation<Stock>);

impl LinqSource for Inventory {
    type Entity = Item;
    type Family = SyncAdapter;
}

impl JoinSource for Inventory {
    type Backend = Self;
    fn join_leaf(self, plan: LogicalPlan<Item>) -> Self {
        Self(self.0.with_plan(&plan))
    }
}

impl JoinStart for Inventory {}

impl Borrow<StorageRelation<Stock>> for Inventory {
    fn borrow(&self) -> &StorageRelation<Stock> {
        &self.0
    }
}

impl JoinBackend for Inventory {
    type Family = SyncAdapter;
    type Source<T: Queryable> = JoinedSource<Self, T>;
    fn into_source<T: Queryable>(tree: JoinTree<Self>) -> Self::Source<T> {
        JoinedSource::new(tree)
    }
}

/// Compare membership by catalog number. Two shelves must refer to the same
/// inventory. A comparison of independent local copies would need another key.
pub fn matching(
    dialect: Dialect,
    left: Stock,
    right: Stock,
) -> Result<(String, Vec<Value>), &'static str> {
    let input = |binding| Inventory(StorageRelation::from_table::<Item>(binding, None));
    let (joined, post) = input(left)
        .join(input(right).on(|a, b| a.id == b.id))
        .select(|a, _| a.id)
        .into_parts();
    let (plan, params, slots) =
        lower_join_to_physical(joined.tree(), &post, Fetch::All).map_err(|_| "join")?;
    if !params.is_empty() || slots.len() != 2 {
        return Err("unexpected join shape");
    }
    let mut args = Vec::new();
    let mut shelf = None;
    let mut sources = Vec::new();
    for binding in slots {
        sources.push(match binding {
            Stock::Catalog => "SELECT id FROM catalog".to_owned(),
            Stock::Shelf(None) => return Err("missing shelf"),
            Stock::Shelf(Some(id)) => {
                if shelf.replace(id).is_some_and(|other| other != id) {
                    return Err("different local identities");
                }
                args.push(Value::I64(id));
                let symbol = if dialect == Dialect::Postgres {
                    "$"
                } else {
                    "?"
                };
                format!("SELECT id FROM stock WHERE shelf = {symbol}{}", args.len())
            }
        });
    }
    let compiled = compile_relational(&plan, dialect, false).map_err(|_| "compile")?;
    let aliases = ["first_input".to_owned(), "second_input".to_owned()];
    let body = compiled
        .render_sql_with_tables(dialect.placeholder_style(), &aliases)
        .map_err(|_| "render")?;
    let sql = format!(
        "WITH first_input AS ({}), second_input AS ({}) SELECT * FROM ({body}) AS hits ORDER BY 1",
        sources[0], sources[1]
    );
    Ok((sql, args))
}
