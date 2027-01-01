//! Execute a scoped LinqR question against the mapped table in one data read.

use crate::mapping::{Layout, REVISION, TENANT, quote};
use crate::transaction::Operation;
use crate::{Dialect, Error, Table, Value, read};
#[cfg(feature = "blob")]
use kor_data::provider::Partition;
use kor_data::provider::{Observation, Read, ReadScope, Selection};
use linqr::ir::{Scalar, ValueKind, ValueType};
use linqr::{BoxFuture, Fetch, HasKey};
use linqr_store::sql::{bind_relational_params, column_name, compile_relational};
use linqr_store::{PhysicalTemplate, TerminalDemand};
use std::collections::HashSet;

impl<T: HasKey> Read<T> for Table<T> {
    fn supports_transactions(&self) -> bool {
        self.can_enlist()
    }

    #[cfg(feature = "watch")]
    fn observe(
        &self,
        signal: kor::watch::Signal,
    ) -> Result<Box<dyn Send + Sync>, kor::watch::WatchError> {
        self.db.observe(signal)
    }

    #[cfg(feature = "blob")]
    fn bind(&self, partition: &Partition, record: &T) -> Result<(), kor_data::Error> {
        self.bind_content(partition.tenant.unwrap_or_default(), record)
    }

    fn read(
        &self,
        scope: &ReadScope<'_, T>,
        question: &dyn Selection<T>,
        fetch: Fetch,
        whole: bool,
    ) -> BoxFuture<'static, Result<Vec<Observation>, kor_data::Error>> {
        let partition = scope.partition;
        let retained = scope.rows.is_some();
        let db = self.db.clone();
        let dialect = db.dialect();
        let layout = match self.partition_layout(partition, retained) {
            Ok(layout) => layout,
            Err(error) => return Box::pin(async move { Err(error) }),
        };
        let keys = partition.keys.clone();
        let lowered = read::lower(
            layout
                .has_tenant()
                .then_some(partition.tenant.unwrap_or_default().0),
            scope.rows,
            scope.visible,
            question,
            fetch,
            whole,
        );
        Box::pin(async move {
            let (plan, params) = lowered?;
            let statement = compile::<T>(&layout, &plan, &params, dialect, whole, &keys)?;
            let rows = db
                .managed(Operation::Read, move |session, _| {
                    layout.verify(session)?;
                    session.query(&statement.sql, &statement.params)
                })
                .await?;
            rows.into_iter()
                .map(|row| observe(row, &statement.outputs, dialect))
                .collect()
        })
    }

    fn scan(
        &self,
        scope: &ReadScope<'_, T>,
        question: &dyn Selection<T>,
        whole: bool,
    ) -> Result<kor_data::provider::Cursor, kor_data::Error> {
        if kor_data::provider::in_transaction() {
            return Err(kor_data::Error::SplitTransaction);
        }
        let partition = scope.partition;
        let db = self.db.clone();
        let dialect = db.dialect();
        let layout = self.partition_layout(partition, scope.rows.is_some())?;
        let (plan, params) = read::lower(
            layout
                .has_tenant()
                .then_some(partition.tenant.unwrap_or_default().0),
            scope.rows,
            scope.visible,
            question,
            Fetch::All,
            whole,
        )?;
        let stmt = compile::<T>(&layout, &plan, &params, dialect, whole, &partition.keys)?;
        kor_data::provider::cursor(move |emit| {
            let mut session = (db.open)(db.owner.as_deref(), crate::Access::ReadOnly)?;
            layout.verify(session.as_mut())?;
            let mut failed = None;
            session.scan(&stmt.sql, &stmt.params, &mut |row| match observe(
                row,
                &stmt.outputs,
                dialect,
            ) {
                Ok(row) => emit(row),
                Err(error) => {
                    failed = Some(error);
                    false
                }
            })?;
            failed.map_or(Ok(()), Err)
        })
    }

    fn read_many(
        &self,
        scope: &ReadScope<'_, T>,
        combined: &dyn Selection<T>,
        keys: &[linqr::Rule<T>],
    ) -> BoxFuture<'static, Result<Vec<Observation>, kor_data::Error>> {
        let limit = self.db.keys_per_query.get();
        if keys.len() <= limit {
            return self.read(scope, combined, Fetch::All, true);
        }
        let partition = scope.partition;
        let retained = scope.rows.is_some();
        let db = self.db.clone();
        let dialect = db.dialect();
        let layout = match self.partition_layout(partition, retained) {
            Ok(layout) => layout,
            Err(error) => return Box::pin(async move { Err(error) }),
        };
        let statements = keys
            .chunks(limit)
            .map(|chunk| {
                let question = kor_data::provider::any_key(chunk)
                    .ok_or(Error::InvalidValue)?
                    .all();
                let (plan, params) = read::lower(
                    layout
                        .has_tenant()
                        .then_some(partition.tenant.unwrap_or_default().0),
                    scope.rows,
                    scope.visible,
                    &question,
                    Fetch::All,
                    true,
                )?;
                compile::<T>(&layout, &plan, &params, dialect, true, &partition.keys)
            })
            .collect::<Result<Vec<_>, Error>>();
        Box::pin(async move {
            let statements = statements?;
            let rows = db
                .managed(Operation::Snapshot, move |session, _| {
                    layout.verify(session)?;
                    let mut rows = Vec::new();
                    for statement in statements {
                        rows.push((
                            statement.outputs,
                            session.query(&statement.sql, &statement.params)?,
                        ));
                    }
                    Ok(rows)
                })
                .await?;
            let mut answer = Vec::new();
            for (outputs, part) in rows {
                for row in part {
                    answer.push(observe(row, &outputs, dialect)?);
                }
            }
            Ok(answer)
        })
    }
}

struct Statement {
    sql: String,
    params: Vec<Value>,
    outputs: Vec<ValueType>,
}

fn compile<T: HasKey>(
    layout: &Layout,
    plan: &PhysicalTemplate,
    params: &[Scalar],
    dialect: Dialect,
    whole: bool,
    keys: &[(&'static str, String)],
) -> Result<Statement, Error> {
    let compiled = compile_relational(plan, dialect, false).map_err(|_| Error::Unsupported)?;
    if compiled.outputs.iter().any(|ty| {
        !matches!(
            ty.kind,
            ValueKind::Bool
                | ValueKind::I64
                | ValueKind::U64
                | ValueKind::Uuid
                | ValueKind::Str
                | ValueKind::Enum(_)
                | ValueKind::Bytes
                | ValueKind::Null
        )
    }) {
        return Err(Error::Unsupported);
    }
    if whole && compiled.outputs.len() != T::LEAVES {
        return Err(Error::Schema);
    }
    let alias = if layout.name.eq_ignore_ascii_case("__kor_source") {
        "__kor_source_2"
    } else {
        "__kor_source"
    };
    let body = compiled
        .render_sql_with_tables(dialect.capabilities().placeholder_style, &[alias])
        .map_err(|_| Error::Unsupported)?;
    let fields = inputs::<T>(layout, plan, keys.len())?;
    let mut params = bind_relational_params(&compiled.binds, params, dialect)
        .map_err(|_| Error::InvalidValue)?;
    // The source relation is already partitioned when LinqR applies the
    // first user stage, even for a window, aggregate or narrow projection.
    let mut filter = String::new();
    for (column, (_, value)) in layout.columns[T::LEAVES + layout.offset()..]
        .iter()
        .zip(keys)
    {
        let slot = crate::mapping::slot(dialect, params.len());
        filter.push_str(if filter.is_empty() {
            " WHERE "
        } else {
            " AND "
        });
        filter.push_str(&format!("{} = {slot}", quote(&column.name)));
        params.push(Value::Bytes(value.as_bytes().to_vec()));
    }
    let sql = format!(
        "WITH {} AS NOT MATERIALIZED (SELECT {fields} FROM {}{filter}) {body}",
        quote(alias),
        quote(&layout.name)
    );
    Ok(Statement {
        sql,
        params,
        // LinqR lists row, group and aggregate outputs. Count and Exists
        // leave that list empty. The terminal determines the scalar shape.
        outputs: match plan.demand {
            TerminalDemand::Count => vec![ValueType::of(ValueKind::U64, false)],
            _ => compiled.outputs,
        },
    })
}

fn inputs<T: HasKey>(
    layout: &Layout,
    plan: &PhysicalTemplate,
    keys: usize,
) -> Result<String, Error> {
    let inputs = plan.map_inputs(|_, _, _| ());
    let [input] = inputs.as_slice() else {
        return Err(Error::Unsupported);
    };
    let needed: HashSet<_> = input
        .demanded_columns
        .iter()
        .map(|&i| column_name(&input.schema.columns[i]))
        .collect();
    let (meta, model) = read::fields::<T>()?;
    let [tenant, membership] = meta.as_slice() else {
        return Err(Error::Schema);
    };
    if !layout.has_tenant() && needed.contains(tenant) {
        return Err(Error::Schema);
    }
    let width = layout.offset() + model.len();
    if width + keys + usize::from(layout.retained()) != layout.columns.len() {
        return Err(Error::Schema);
    }
    // Intermediate SELECTs can repeat the entire schema. Supply a name
    // for an unused slot without fetching its contents from the table.
    let nested = plan.blocks.len() > 1
        || !plan.groups.is_empty()
        || plan.nodes.iter().any(|node| node.can_error());
    let mut fields = Vec::new();
    if nested && !layout.has_tenant() {
        fields.push(format!("NULL AS {}", quote(tenant)));
    }
    let aliases = layout
        .has_tenant()
        .then_some(tenant)
        .into_iter()
        .chain(&model);
    for (field, alias) in layout
        .columns
        .iter()
        .filter(|c| c.name != REVISION)
        .zip(aliases)
    {
        let source = if field.name == TENANT || needed.contains(alias) {
            quote(&field.name)
        } else if nested {
            "NULL".into()
        } else {
            continue;
        };
        fields.push(format!("{source} AS {}", quote(alias)));
    }
    if needed.contains(membership) {
        if !layout.retained() {
            return Err(Error::Schema);
        }
        fields.push(format!(
            "{} AS {}",
            quote(crate::mapping::ARCHIVED),
            quote(membership)
        ));
    } else if nested {
        fields.push(format!("NULL AS {}", quote(membership)));
    }
    // A count or a constant selection still needs one input row per match.
    if fields.is_empty() {
        fields.push("1".into());
    }
    Ok(fields.join(", "))
}

fn observe(
    row: Vec<Value>,
    outputs: &[ValueType],
    dialect: Dialect,
) -> Result<Observation, kor_data::Error> {
    use kor_data::Error::Decode;
    if row.len() != outputs.len() {
        return Err(Decode);
    }
    let values = row
        .into_iter()
        .zip(outputs)
        .map(|(value, ty)| scalar(value, *ty, dialect))
        .collect::<Result<_, _>>()?;
    Ok(Observation { values })
}

pub(crate) fn scalar(
    value: Value,
    ty: ValueType,
    dialect: Dialect,
) -> Result<Scalar, kor_data::Error> {
    use kor_data::Error::Decode;
    Ok(match (ty.kind, value) {
        (_, Value::Null) if ty.nullable => Scalar::Null,
        (ValueKind::I64, Value::I64(n)) => Scalar::I64(n),
        (ValueKind::U64, Value::I64(n)) => Scalar::U64(n.try_into().map_err(|_| Decode)?),
        // LinqR casts PostgreSQL unsigned projections to decimal text.
        (ValueKind::U64, Value::Text(s)) if dialect == Dialect::Postgres => {
            Scalar::U64(s.parse().map_err(|_| Decode)?)
        }
        (ValueKind::Str, Value::Text(s)) if !s.contains('\0') => Scalar::Str(s),
        (ValueKind::Enum(meta), Value::Text(s)) => {
            linqr_store::enum_value(meta, &s).ok_or(Decode)?
        }
        (ValueKind::Bytes, Value::Bytes(bytes)) => Scalar::Bytes(bytes),
        (ValueKind::Bool, Value::Bool(b)) if dialect == Dialect::Postgres => Scalar::Bool(b),
        (ValueKind::Uuid, Value::Uuid(id)) if dialect == Dialect::Postgres => Scalar::Uuid(id),
        (ValueKind::Bool, Value::I64(n @ (0 | 1))) if dialect == Dialect::SqliteHeadless => {
            Scalar::Bool(n != 0)
        }
        (ValueKind::Uuid, Value::Bytes(bytes)) if dialect == Dialect::SqliteHeadless => {
            Scalar::Uuid(u128::from_be_bytes(bytes.try_into().map_err(|_| Decode)?))
        }
        _ => return Err(Decode),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_count_without_a_tenant_needs_no_stored_values() {
        use linqr::Queryable;
        #[derive(Queryable)]
        struct Entry {
            #[linqr(key)]
            id: i64,
        }
        let (plan, params) =
            read::lower(None, None, None, &Entry::plan().count(), Fetch::All, false).unwrap();
        assert!(plan.mandatory_scope.is_empty());
        let mut layout = Layout {
            name: "entries".into(),
            columns: vec![],
            unique: vec![],
        };
        for (name, primary) in [(REVISION, 0), ("id", 1)] {
            layout.columns.push(crate::Column {
                name: name.into(),
                declared: "INTEGER".into(),
                nullable: false,
                primary,
            });
        }
        for dialect in [Dialect::Postgres, Dialect::SqliteHeadless] {
            let statement = compile::<Entry>(&layout, &plan, &params, dialect, false, &[]).unwrap();
            assert!(statement.sql.contains(r#"SELECT 1 FROM "entries""#));
            assert!(!statement.sql.contains("tenant"));
            assert!(statement.params.is_empty());
        }
    }

    #[test]
    fn unsigned_projection_text_is_specific_to_postgres() {
        let ty = ValueType::of(ValueKind::U64, false);
        let pg = |s: &str| scalar(Value::Text(s.into()), ty, Dialect::Postgres);
        assert_eq!(pg(&u64::MAX.to_string()).unwrap(), Scalar::U64(u64::MAX));
        for bad in ["", "-1", "1.5", "18446744073709551616"] {
            assert!(matches!(pg(bad), Err(kor_data::Error::Decode)));
        }
        assert!(scalar(Value::Text("1".into()), ty, Dialect::SqliteHeadless).is_err());
    }

    #[test]
    fn a_row_needs_only_the_requested_values() {
        let outputs = [ValueType::BOOL];
        let decode = |row| observe(row, &outputs, Dialect::SqliteHeadless);
        assert_eq!(
            decode(vec![Value::I64(0)]).unwrap().values,
            [Scalar::Bool(false)]
        );
        for row in [
            vec![],
            vec![Value::Null],
            vec![Value::I64(2)],
            vec![Value::I64(1), Value::I64(3)],
        ] {
            assert!(matches!(decode(row), Err(kor_data::Error::Decode)));
        }
    }

    #[test]
    fn a_nullable_uuid_projection_checks_its_native_representation() {
        let ty = ValueType::of(ValueKind::Uuid, true);
        let id = 42_u128;
        let bytes = Value::Bytes(id.to_be_bytes().to_vec());
        for (dialect, value) in [
            (Dialect::SqliteHeadless, bytes),
            (Dialect::Postgres, Value::Uuid(id)),
        ] {
            let data = observe(vec![value, Value::Null], &[ty, ty], dialect).unwrap();
            assert_eq!(data.values, [Scalar::Uuid(id), Scalar::Null]);
        }
        assert!(scalar(Value::Bytes(vec![0; 15]), ty, Dialect::SqliteHeadless).is_err());
        assert!(scalar(Value::Bytes(vec![0; 16]), ty, Dialect::Postgres).is_err());
    }
}
