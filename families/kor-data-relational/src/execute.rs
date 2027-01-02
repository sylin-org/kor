//! Execute a scoped LinqR question against the mapped table in one data read.

use crate::mapping::{Layout, quote};
use crate::transaction::Operation;
use crate::{Dialect, Error, Table, Value};
#[cfg(feature = "blob")]
use kor_data::provider::Partition;
use kor_data::provider::{KeySelection, Observation, Read, ReadScope, Rows, managed};
use linqr::ir::{Scalar, ValueKind, ValueType};
use linqr::{BoxFuture, Fetch, HasKey};
use linqr_store::sql::{bind_relational_params, compile_relational};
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
    fn bind(&self, _partition: &Partition, record: &T) -> Result<(), kor_data::Error> {
        self.bind_content(record)
    }

    fn read(
        &self,
        scope: &ReadScope<'_, T>,
        question: &linqr::ir::LogicalPlan<T>,
        fetch: Fetch,
        whole: bool,
    ) -> BoxFuture<'static, Result<Vec<Observation>, kor_data::Error>> {
        let db = self.db.clone();
        let dialect = db.dialect();
        let prepared = self.statement(scope, question, fetch, whole);
        Box::pin(async move {
            let (layout, statement) = prepared?;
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
        question: &linqr::ir::LogicalPlan<T>,
        whole: bool,
    ) -> Result<kor_data::provider::Cursor, kor_data::Error> {
        if kor_data::provider::in_transaction() {
            return Err(kor_data::Error::SplitTransaction);
        }
        let db = self.db.clone();
        let dialect = db.dialect();
        let (layout, stmt) = self.statement(scope, question, Fetch::All, whole)?;
        kor_data::provider::cursor(move |emit| {
            let mut session = (db.open)(crate::Access::ReadOnly)?;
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
        selection: &KeySelection<T>,
    ) -> BoxFuture<'static, Result<Vec<Observation>, kor_data::Error>> {
        let chunks = selection.chunks(self.db.keys_per_query);
        if chunks.len() <= 1 {
            return self.read(scope, selection.combined().plan(), Fetch::All, true);
        }
        let db = self.db.clone();
        let dialect = db.dialect();
        let statements = chunks
            .map(|question| self.statement(scope, question.plan(), Fetch::All, true))
            .collect::<Result<Vec<_>, _>>();
        Box::pin(async move {
            let statements = statements?;
            let rows = db
                .managed(Operation::Snapshot, move |session, _| {
                    let (layout, _) = statements.first().ok_or(Error::InvalidValue)?;
                    layout.verify(session)?;
                    let mut rows = Vec::new();
                    for (_, statement) in statements {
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

impl<T: HasKey> Table<T> {
    fn statement(
        &self,
        scope: &ReadScope<'_, T>,
        question: &linqr::ir::LogicalPlan<T>,
        fetch: Fetch,
        whole: bool,
    ) -> Result<(std::sync::Arc<Layout>, Statement), kor_data::Error> {
        let managed::Lowered {
            plan,
            params,
            input,
        } = managed::lower(scope, scope.visible, question, fetch, whole).map_err(|e| match e {
            managed::Error::Schema => Error::Schema,
            managed::Error::Unsupported => Error::Unsupported,
        })?;
        let layout = self.partition_layout(input.partition, input.rows.is_some())?;
        let statement = compile::<T>(
            &layout,
            &plan,
            &params,
            self.db.dialect(),
            whole,
            &input.partition.keys,
            input.rows,
        )?;
        Ok((layout, statement))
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
    rows: Option<Rows>,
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
    if layout.retained() != rows.is_some() {
        return Err(Error::Schema);
    }
    let mut filter = match rows {
        Some(Rows::Live) => format!(" WHERE NOT {}", quote(crate::mapping::ARCHIVED)),
        Some(Rows::Archived) => format!(" WHERE {}", quote(crate::mapping::ARCHIVED)),
        _ => String::new(),
    };
    for (column, (_, value)) in layout.columns[T::LEAVES..].iter().zip(keys) {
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
    let needed: HashSet<_> = input.demanded_columns.iter().copied().collect();
    let width = T::LEAVES;
    if width + keys + usize::from(layout.retained()) + usize::from(layout.sequenced())
        != layout.columns.len()
    {
        return Err(Error::Schema);
    }
    // LinqR 0.4.2 names every column when carrying a row across a
    // window. Supply unused names without reading the stored values.
    let carries_row = plan.blocks.len() > 1 || plan.nodes.iter().any(|n| n.can_error());
    let mut fields = layout.columns[..width]
        .iter()
        .enumerate()
        .filter_map(|(i, column)| {
            if needed.contains(&i) {
                Some(quote(&column.name))
            } else {
                carries_row.then(|| format!("NULL AS {}", quote(&column.name)))
            }
        })
        .collect::<Vec<_>>();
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
    fn an_unrestricted_count_needs_no_stored_values() {
        use linqr::Queryable;
        #[derive(Queryable)]
        struct Entry {
            #[linqr(key)]
            id: i64,
        }
        let managed::Lowered { plan, params, .. } =
            managed::lower((), None, Entry::plan().count().plan(), Fetch::All, false).unwrap();
        assert!(plan.mandatory_scope.is_empty());
        let layout = Layout {
            name: "entries".into(),
            columns: vec![crate::Column {
                name: "id".into(),
                declared: "INTEGER".into(),
                nullable: false,
                primary: 1,
            }],
            unique: vec![],
        };
        for dialect in [Dialect::Postgres, Dialect::SqliteHeadless] {
            let statement =
                compile::<Entry>(&layout, &plan, &params, dialect, false, &[], None).unwrap();
            assert!(statement.sql.contains(r#"SELECT 1 FROM "entries""#));
            assert!(!statement.sql.contains(crate::mapping::ARCHIVED));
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
