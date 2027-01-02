#![forbid(unsafe_code)]

use futures_executor::block_on;
use futures_lite::{StreamExt, stream};
use kor::{App, Module, Scope, linqr::BoxFuture, prelude::*};
use kor_data::{
    Database, Error, Outcome, QueryChoice, Record, Store, WriteOutcome, WriteQuery, WriteStatus,
    WriteUnit, Writes, atomic, manage, on_enter,
    provider::{
        Adapter, Cursor, Database as Provider, Descriptor, Group, Intent, Observation, Partition,
        Proposal, Read, Requirements, Selection, Write,
    },
    records,
};
use kor_data_relational::{Database as Sqlite, Table, Value};
use kor_data_sqlite::sqlite;
use std::{
    num::NonZeroUsize,
    sync::{Arc, mpsc},
};

const SOURCE: Store = Store::named("source");
const TARGET: Store = Store::named("target");

#[entity]
struct Parcel {
    id: i64,
}

struct Export(Sqlite);
struct Binding(Table<()>);

impl Provider for Export {
    type Binding = Binding;
    fn bind(&self, model: Descriptor, partition: &Partition) -> Result<Binding, Error> {
        self.0.bind(model, partition).map(Binding)
    }
    async fn provision(
        binding: &Binding,
        partition: &Partition,
        policy: &dyn Requirements,
    ) -> Result<(), Error> {
        Sqlite::provision(&binding.0, partition, policy).await
    }
}
impl Read for Binding {
    fn read(
        &self,
        selection: Selection<'_>,
    ) -> BoxFuture<'static, Result<Vec<Observation>, Error>> {
        self.0.read(selection)
    }
    fn scan(&self, selection: Selection<'_>) -> Result<Cursor, Error> {
        let rows = self.0.scan(selection)?;
        Ok(Box::pin(stream::try_unfold(rows, |mut rows| async move {
            if let Some(row) = rows.try_next().await? {
                return Ok(Some((row, rows)));
            }
            // The producer writes independently between the full group and the tail.
            drop(rows);
            Parcel { id: 4 }.insert().await?;
            Ok(None)
        })))
    }
}

impl Write for Binding {
    fn write(&self, proposal: Proposal<'_>) -> BoxFuture<'static, Result<(), Error>> {
        self.0.write(proposal)
    }

    fn group(self: Arc<Self>, _: &Partition, _: Intent, _: bool) -> Option<Group> {
        Some(Group::new(NonZeroUsize::new(2).unwrap(), move |items| {
            Scope::get::<mpsc::Sender<usize>>()
                .unwrap()
                .send(items.len())
                .unwrap();
            let writes: Vec<_> = items.into_iter().map(|item| self.write(item)).collect();
            Box::pin(async move {
                let outcome = atomic(async {
                    for write in writes {
                        write.await?;
                    }
                    Ok(())
                })
                .await?;
                match outcome {
                    Outcome::Committed(()) => Ok(()),
                    Outcome::RolledBack(reason) => Err(Error::RollbackRequested(reason)),
                }
            })
        }))
    }
}

#[test]
fn an_adapter_must_opt_in_to_durable_work_before_provisioning()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = p1_relational::scratch()?;
    let file = dir.path().join("unsupported.sqlite");
    let providers = kor_data::module()
        .with(Module::from(kor_data_sqlite::module()))
        .with(Module::from(Adapter::new("export", 1, |s| {
            Ok(Export(sqlite(s.address())))
        })));
    let parcels = manage::<Parcel>();
    let app = parcels
        .install(App::builder().with(providers))
        .with(on_enter("dispatch", Parcel::rule(|p| p.id > 0)))
        .with(Database::new("export", file.to_string_lossy()).create_if_missing())
        .build()?;
    let result = block_on(app.scope(Parcel { id: 1 }.save()))?;
    assert!(matches!(result, Err(e) if matches!(e.reason, Error::Incompatible)));
    assert!(!file.exists());
    Ok(())
}

#[test]
fn a_copy_reports_the_independent_source_write_and_one_destination_batch()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = p1_relational::scratch()?;
    let source = dir.path().join("source.sqlite");
    let target = dir.path().join("target.sqlite");
    let adapter = Adapter::new("export", 1, |s| Ok(Export(sqlite(s.address()))))
        .read_ahead()
        .locations("sqlite", |s| Some(s.address().to_owned()), |a, b| a != b);
    let model = manage::<Parcel>();
    let builder = App::builder()
        .with(Module::from(adapter))
        .with(kor_data::module())
        .with(
            Database::new("export", source.to_string_lossy())
                .named(SOURCE)
                .create_if_missing(),
        )
        .with(
            Database::new("export", target.to_string_lossy())
                .named(TARGET)
                .create_if_missing(),
        );
    let app = model.install(builder).build()?;
    let seed = records((1..=3).map(|id| Parcel { id }))
        .insert()
        .with(SOURCE);
    block_on(app.scope(seed))??;

    let writes = Writes::default();
    let (send, reports) = mpsc::channel();
    let _listener = writes
        .watch(|_| true)
        .subscribe(move |e| send.send(*e).unwrap())?;
    let (sizes, groups) = mpsc::channel::<usize>();
    let copy = Parcel::all().with(SOURCE).insert().with(TARGET);
    assert_eq!(block_on(app.scope(copy).with(writes).with(sizes))??, 3);
    assert_eq!(groups.try_iter().collect::<Vec<_>>(), [2, 1]);
    for (file, last) in [(&source, 4), (&target, 3)] {
        let rows =
            block_on(sqlite(file).run(|s| s.query("SELECT id FROM parcels ORDER BY id", &[])))?;
        assert_eq!(
            rows,
            (1..=last)
                .map(|id| vec![Value::I64(id)])
                .collect::<Vec<_>>()
        );
    }
    let success = |unit, confirmed| WriteOutcome {
        unit,
        status: WriteStatus::Succeeded,
        confirmed,
        uncertain: 0,
    };
    assert_eq!(
        reports.try_iter().collect::<Vec<_>>(),
        [success(WriteUnit::Record, 1), success(WriteUnit::Batch, 3)]
    );
    drop(app);
    dir.close()?;
    Ok(())
}
