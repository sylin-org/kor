#![forbid(unsafe_code)]

use futures_executor::block_on;
use futures_lite::{future::poll_once, stream::iter};
use kor::{
    App, Module, Scope,
    linqr::{ScopeExt, policy::Policy},
    prelude::*,
};
use kor_data::{
    Database, Databases, Error, QueryChoice, Record, Store, WriteOutcome, WriteQuery, WriteStatus,
    WriteUnit, Writes, manage, provider::GroupLimit, records, stream, transaction,
};
use kor_data_relational::{Adapter, Column, Error as SqlError, Session, Value};
use kor_data_sqlite::sqlite;
use std::{
    num::NonZeroUsize,
    path::Path,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
    },
    time::{Duration, Instant},
};

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;
const HOME: Store = Store::named("home");
const COLD: Store = Store::named("cold");
const WIDTH: usize = 4096;
// Expected for this plain SQLite table. Other providers and models may differ.
const GROUP: usize = 32;

#[entity]
struct Packet {
    id: i64,
    body: String,
}

fn packet(id: i64) -> Packet {
    Packet {
        id,
        body: "x".repeat(WIDTH),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Request {
    Insert,
    AuditedInsert,
    Save,
    SingleInsert,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Stop {
    Slow,
    #[default]
    Compare,
    Prepare,
    Read(usize),
    Commit(usize),
    Rejected,
    LostProducer(usize),
    LostReply(usize),
    LostRollback,
}

// The gate controls the native worker. The caller can still cancel its future.
#[derive(Default)]
struct Probe {
    stop: Stop,
    first: OnceLock<(Instant, usize)>,
    paused: AtomicBool,
    resume: AtomicBool,
    sessions: AtomicUsize,
    opens: AtomicUsize,
    writers: AtomicUsize,
    inserts: AtomicUsize,
    commits: AtomicUsize,
    produced: AtomicUsize,
    committed: AtomicUsize,
    peak: AtomicUsize,
}

fn wait(mut ready: impl FnMut() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(start.elapsed() < Duration::from_secs(15), "stalled worker");
        std::thread::sleep(Duration::from_millis(1));
    }
}

impl Probe {
    fn pause(&self) {
        self.paused.store(true, SeqCst);
        wait(|| self.resume.load(SeqCst));
    }

    fn cancel_when_paused<F>(&self, mut job: F, expected: usize)
    where
        F: Future + Unpin,
        F::Output: std::fmt::Debug,
    {
        wait(|| {
            if let Some(done) = block_on(poll_once(&mut job)) {
                panic!("operation finished before pause: {done:?}");
            }
            self.paused.load(SeqCst)
                && (!matches!(self.stop, Stop::Read(_)) || self.committed.load(SeqCst) == expected)
        });
        drop(job);
    }
}

struct Measured {
    session: Box<dyn Session>,
    probe: Arc<Probe>,
    writer: bool,
    pending: usize,
}

impl Drop for Measured {
    fn drop(&mut self) {
        self.probe.sessions.fetch_sub(1, SeqCst);
    }
}

impl Session for Measured {
    fn scan(
        &mut self,
        sql: &str,
        params: &[Value],
        emit: &mut dyn FnMut(Vec<Value>) -> bool,
    ) -> Result<(), SqlError> {
        let p = &self.probe;
        self.session.scan(sql, params, &mut |row| {
            let [Value::I64(_), Value::Text(body)] = row.as_slice() else {
                panic!("unexpected row")
            };
            assert_eq!(body.len(), WIDTH);
            let n = p.produced.fetch_add(1, SeqCst) + 1;
            let pending = n - p.committed.load(SeqCst);
            p.peak.fetch_max(pending, SeqCst);
            if p.stop == Stop::Read(n) {
                p.pause();
            }
            if p.stop == Stop::LostProducer(n) {
                // Simulate losing the worker without a terminal message.
                std::panic::resume_unwind(Box::new("producer stopped"));
            }
            emit(row)
        })
    }

    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, SqlError> {
        let p = &self.probe;
        if sql.starts_with(r#"INSERT INTO "packets""#) {
            if !self.writer {
                p.writers.fetch_add(1, SeqCst);
                self.writer = true;
            }
            p.inserts.fetch_add(1, SeqCst);
            let count = self.session.execute(sql, params)?;
            self.pending += count as usize;
            if p.stop == Stop::LostRollback && p.commits.load(SeqCst) == 1 {
                return Err(SqlError::Conflict);
            }
            return Ok(count);
        }
        if sql != "COMMIT" || self.pending == 0 {
            return self.session.execute(sql, params);
        }
        let commit = p.commits.load(SeqCst) + 1;
        if p.stop == Stop::Slow && commit == 1 {
            // Stall the worker directly so caller polling cannot skew timings.
            let first = Instant::now();
            std::thread::sleep(Duration::from_millis(20));
            p.first.set((first, p.produced.load(SeqCst))).unwrap();
        }
        if p.stop == Stop::Commit(commit) {
            p.pause();
        }
        let result = self.session.execute(sql, params)?;
        p.committed
            .fetch_add(std::mem::take(&mut self.pending), SeqCst);
        p.commits.fetch_add(1, SeqCst);
        if p.stop == Stop::LostReply(commit) {
            return Err(SqlError::Unavailable);
        }
        Ok(result)
    }

    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, SqlError> {
        self.session.query(sql, params)
    }

    fn rollback(&mut self) -> Result<(), SqlError> {
        self.session.rollback()?;
        if std::mem::take(&mut self.pending) > 0 && self.probe.stop == Stop::LostRollback {
            return Err(SqlError::Unavailable);
        }
        Ok(())
    }

    fn columns(&mut self, table: &str) -> Result<Vec<Column>, SqlError> {
        if self.probe.stop == Stop::Prepare && table == "packets" {
            self.probe.pause();
        }
        self.session.columns(table)
    }

    fn unique_keys(&mut self, table: &str) -> Result<Vec<Vec<String>>, SqlError> {
        self.session.unique_keys(table)
    }
}

fn host(stop: Stop) -> Test<App> {
    let adapter = Adapter::new("measured", 1, |settings| {
        let probe = Scope::get::<Probe>().map_err(Error::Scope)?;
        Ok(sqlite(settings.address()).wrap_sessions(move |session| {
            probe.sessions.fetch_add(1, SeqCst);
            probe.opens.fetch_add(1, SeqCst);
            Measured {
                session,
                probe: probe.clone(),
                writer: false,
                pending: 0,
            }
        }))
    })
    // Each run owns two new files under a private directory.
    .read_ahead()
    .locations("sqlite", |s| Some(s.address().to_owned()), |a, b| a != b);
    let model = manage::<Packet>();
    let builder = App::builder()
        .with(Module::from(adapter))
        .with(kor_data::module());
    let builder = if stop == Stop::Rejected {
        builder
            .with(Policy::<Packet>::new().must("reserved", "Key 35 is reserved", |p| p.id != 35)?)
    } else {
        builder
    };
    Ok(model.install(builder).build()?)
}

fn exercise(request: Request, stop: Stop, count: usize, expected: usize) -> Test {
    copy(request, stop, count, expected, None)
}

fn copy(
    request: Request,
    stop: Stop,
    count: usize,
    expected: usize,
    writes: Option<Writes>,
) -> Test {
    let dir = p1_relational::scratch()?;
    let home = dir.path().join("source.sqlite");
    let cold = dir.path().join("target.sqlite");
    let app = host(stop)?;
    let db = app.run(|db: &Databases| db.clone())?;
    let p = block_on(
        app.scope(async {
            for (name, file) in [(HOME, &home), (COLD, &cold)] {
                db.add(
                    Database::new("measured", file.to_string_lossy())
                        .named(name.clone())
                        .create_if_missing(),
                )?;
                assert!(Packet::all().with(name).await?.is_empty());
            }
            Test::Ok(Scope::get::<Probe>()?)
        })
        .with(Probe {
            stop,
            ..Probe::default()
        }),
    )??;
    let version = block_on(sqlite(&home).run(move |s| {
        s.execute(
            "WITH RECURSIVE ids(i) AS (SELECT 0 UNION ALL SELECT i+1 FROM ids WHERE i < ?1)
            INSERT INTO packets (id, body) SELECT i, ?2 FROM ids",
            &[Value::I64(count as i64), Value::Text(packet(0).body)],
        )?;
        s.query("SELECT sqlite_version()", &[])
    }))?;
    if request == Request::AuditedInsert {
        // A real trigger makes the family keep statement boundaries.
        block_on(sqlite(&cold).run(|s| {
            s.execute("CREATE TABLE audit (id INTEGER PRIMARY KEY)", &[])?;
            s.execute(
                "CREATE TRIGGER audit_insert AFTER INSERT ON packets BEGIN
                INSERT INTO audit VALUES (NEW.id); END",
                &[],
            )?;
            Ok(())
        }))?;
    }
    let read = Packet::query(|p| p.id > 0).order_by(|p| p.id).with(HOME);
    let (job, group) = match request {
        Request::Insert | Request::AuditedInsert => (app.scope(read.insert().with(COLD)), GROUP),
        Request::Save => (app.scope(read.save().with(COLD)), GROUP),
        Request::SingleInsert => (
            app.scope(read.insert().with(COLD))
                .with(GroupLimit(NonZeroUsize::MIN)),
            1,
        ),
    };
    let job = Box::pin(match writes {
        Some(writes) => job.with(writes),
        None => job,
    });
    p.opens.store(0, SeqCst);
    let started = Instant::now();
    match stop {
        Stop::Compare => {
            assert_eq!(block_on(job)??, count);
            eprintln!(
                "{request:?} rows={count} managed={:?} sessions={} writers={} inserts={} commits={}",
                started.elapsed(),
                p.opens.load(SeqCst),
                p.writers.load(SeqCst),
                p.inserts.load(SeqCst),
                p.commits.load(SeqCst),
            );
            if request == Request::Insert {
                compare_native(&home, &dir.path().join("export.sqlite"), count)?;
            }
        }
        Stop::LostRollback => {
            let error = block_on(job)?.unwrap_err();
            let Error::RollbackFailed { cause, rollback } = error.reason else {
                panic!("missing rollback failure: {error:?}")
            };
            assert!(matches!(*cause, Error::Conflict));
            assert!(matches!(*rollback, Error::Unavailable));
            assert_eq!(error.confirmed, expected);
            assert_eq!(error.uncertain, count - expected);
        }
        Stop::LostReply(commit) => {
            let error = block_on(job)?.unwrap_err();
            assert!(matches!(error.reason, Error::UnknownCommit));
            assert_eq!(error.confirmed, (commit - 1) * group);
            assert_eq!(error.uncertain, expected - error.confirmed);
        }
        Stop::LostProducer(_) | Stop::Rejected => {
            let error = block_on(job)?.unwrap_err();
            if stop == Stop::Rejected {
                assert!(matches!(error.reason, Error::Rejected(codes) if codes == ["reserved"]));
            } else {
                assert!(matches!(error.reason, Error::Unavailable));
            }
            assert_eq!(error.confirmed, expected);
            assert_eq!(error.uncertain, 0);
        }
        Stop::Slow => {
            assert_eq!(block_on(job)??, count);
            let &(first, before) = p.first.get().expect("no managed commit");
            let peak = p.peak.load(SeqCst);
            eprintln!(
                "{version:?} rows={count} first={:?} elapsed={:?} before={before} peak={peak} bytes={}",
                first.duration_since(started),
                started.elapsed(),
                peak * (WIDTH + 8)
            );
            assert!(before < count, "collected before the first commit");
            assert_eq!(p.produced.load(SeqCst), count);
        }
        Stop::Prepare => unreachable!("both databases are already prepared"),
        Stop::Read(_) | Stop::Commit(_) => {
            p.cancel_when_paused(job, expected);
            p.resume.store(true, SeqCst);
        }
    }
    wait(|| p.sessions.load(SeqCst) == 0);
    // One group, one row in the channel and one at the scan callback.
    let peak = p.peak.load(SeqCst);
    assert!(peak <= group + 2, "producer ran {peak} rows ahead");
    let groups = expected.div_ceil(group);
    let submitted = groups + usize::from(stop == Stop::LostRollback);
    assert!(p.writers.load(SeqCst) <= submitted);
    if request == Request::AuditedInsert {
        assert_eq!(p.inserts.load(SeqCst), expected);
        let audit =
            block_on(sqlite(&cold).run(|s| s.query("SELECT id FROM audit ORDER BY id", &[])))?;
        assert!(
            audit
                .into_iter()
                .eq((1..=expected).map(|id| vec![Value::I64(id as i64)]))
        );
    } else {
        assert_eq!(p.inserts.load(SeqCst), submitted);
    }
    assert_eq!(p.commits.load(SeqCst), groups);
    assert_eq!(p.committed.load(SeqCst), expected);
    verify(&home, 0, count)?;
    verify(&cold, 1, expected)?;
    dir.close()?;
    Ok(())
}

fn verify(file: &Path, first: i64, last: usize) -> Test {
    let rows = block_on(sqlite(file).run(move |s| {
        s.execute("BEGIN EXCLUSIVE", &[])?;
        let result = s.query(
            "SELECT count(*), count(*) FILTER (WHERE id BETWEEN ?1 AND ?2 AND body = ?3) FROM packets",
            &[Value::I64(first), Value::I64(last as i64), Value::Text(packet(0).body)])?;
        s.rollback()?;
        Ok(result)
    }))?;
    assert_eq!(rows, [vec![Value::I64(last as i64 + 1 - first); 2]]);
    Ok(())
}

#[test]
fn a_slow_writer_bounds_native_production() -> Test {
    exercise(Request::Insert, Stop::Slow, 65, 65)
}

#[test]
fn a_trigger_keeps_individual_statements_inside_bounded_transactions() -> Test {
    exercise(Request::AuditedInsert, Stop::Slow, 65, 65)
}

#[test]
fn saving_many_records_also_bounds_native_production() -> Test {
    exercise(Request::Save, Stop::Slow, 512, 512)
}

#[test]
#[ignore = "larger local working set sample"]
fn a_slow_writer_bounds_native_production_with_16_mib_of_text() -> Test {
    exercise(Request::Insert, Stop::Slow, 4096, 4096)
}

// A solution can authorize this particular export into a plain, private
// table. A failed set insert makes a different promise from the managed copy.
fn compare_native(home: &Path, file: &Path, count: usize) -> Test {
    let export = sqlite(file);
    let source = Value::Text(home.to_string_lossy().into_owned());
    const INSERT: &str = "INSERT INTO main.packets (id, body)
        SELECT id, body FROM origin.packets WHERE id > 0 ORDER BY id";
    let attach = move |s: &mut dyn Session| {
        s.execute(
            "ATTACH DATABASE ?1 AS origin",
            std::slice::from_ref(&source),
        )
    };
    block_on(async {
        export
            .run(|s| {
                s.execute(
                    "CREATE TABLE packets(id INTEGER PRIMARY KEY, body TEXT NOT NULL) STRICT",
                    &[],
                )?;
                Ok(())
            })
            .await?;
        let timer = Instant::now();
        let first = attach.clone();
        let copied = export
            .run(move |s| {
                first(s)?;
                s.execute(INSERT, &[])
            })
            .await?;
        assert_eq!(copied, count as u64);
        eprintln!("native={:?}", timer.elapsed());
        let timer = Instant::now();
        for _ in 0..count {
            export.run(|_| Ok(())).await?;
        }
        eprintln!("empty sessions={count} elapsed={:?}", timer.elapsed());
        Test::Ok(())
    })?;
    verify(file, 1, count)?;
    // Occupying key 2 rolls back even the first insert in a single statement.
    block_on(export.run(move |s| {
        s.execute("DELETE FROM packets WHERE id != 2", &[])?;
        attach(s)?;
        assert_eq!(s.execute(INSERT, &[]), Err(SqlError::Unique));
        Ok(())
    }))?;
    verify(file, 2, 2)
}

#[test]
#[ignore = "local SQLite comparison without a slow writer"]
fn compare_plain_export_and_managed_copy() -> Test {
    for n in [16, 512] {
        exercise(Request::Insert, Stop::Compare, n, n)?;
        exercise(Request::AuditedInsert, Stop::Compare, n, n)?;
    }
    Ok(())
}

#[test]
fn cancelling_releases_both_files_and_cannot_recall_a_submitted_write() -> Test {
    exercise(Request::Insert, Stop::Read(1), 80, 0)?;
    exercise(Request::Insert, Stop::Read(36), 80, 32)?;
    exercise(Request::Insert, Stop::Commit(1), 80, 32)?;
    exercise(Request::Insert, Stop::Commit(2), 80, 64)
}

#[test]
fn losing_the_producer_discards_unsubmitted_records() -> Test {
    exercise(Request::Insert, Stop::LostProducer(3), 80, 0)?;
    exercise(Request::Insert, Stop::LostProducer(35), 80, 32)
}

#[test]
fn a_rejected_record_prevents_submission_of_its_group() -> Test {
    exercise(Request::Save, Stop::Rejected, 80, 32)
}

#[test]
fn losing_a_commit_reply_reports_only_the_submitted_group_as_uncertain() -> Test {
    exercise(Request::Insert, Stop::LostReply(1), 80, 32)?;
    exercise(Request::Insert, Stop::LostReply(2), 80, 64)?;
    exercise(Request::Save, Stop::LostReply(2), 35, 35)
}

#[test]
fn a_lost_rollback_reply_keeps_both_failures_and_does_not_retry() -> Test {
    exercise(Request::Insert, Stop::LostRollback, 35, 32)
}

#[test]
fn cancellation_during_schema_preparation_leaves_no_write_in_doubt() -> Test {
    for unit in [WriteUnit::Record, WriteUnit::Batch] {
        let dir = p1_relational::scratch()?;
        let path = dir.path().join("cold.sqlite");
        let app = host(Stop::Prepare)?;
        let db = app.run(|db: &Databases| db.clone())?;
        let probe = block_on(
            app.scope(async {
                db.add(Database::new("measured", path.to_string_lossy()).create_if_missing())?;
                Test::Ok(Scope::get::<Probe>()?)
            })
            .with(Probe {
                stop: Stop::Prepare,
                ..Probe::default()
            }),
        )??;
        let writes = Writes::default();
        let (send, received) = std::sync::mpsc::channel();
        let _listener = writes
            .watch(|_| true)
            .subscribe(move |e| send.send(*e).unwrap())?;
        let job = Box::pin(
            app.scope(async {
                if unit == WriteUnit::Record {
                    packet(1).insert().await?;
                } else {
                    records([packet(1)]).insert().await?;
                }
                Test::Ok(())
            })
            .with(writes),
        );
        probe.cancel_when_paused(job, 0);
        let cancelled = received.try_recv();
        probe.resume.store(true, SeqCst);
        wait(|| probe.sessions.load(SeqCst) == 0);
        assert_eq!(probe.inserts.load(SeqCst), 0);
        // The worker may finish preparation after the caller leaves.
        block_on(sqlite(&path).run(|s| {
            if !s.columns("packets")?.is_empty() {
                assert!(s.query("SELECT id FROM packets", &[])?.is_empty());
            }
            Ok(())
        }))?;
        assert_eq!(
            cancelled?,
            WriteOutcome {
                unit,
                status: WriteStatus::Cancelled,
                confirmed: 0,
                uncertain: 0
            }
        );
        assert!(received.try_recv().is_err());
    }
    Ok(())
}

#[test]
fn one_outcome_reports_only_the_acknowledged_prefix_and_the_group_in_doubt() -> Test {
    use Request::{AuditedInsert, Insert, Save, SingleInsert};
    use Stop::*;
    use WriteStatus::{Cancelled, Failed, Succeeded, Unknown};

    // Only the test can see the file after the worker finishes. The listener
    // must hear the caller's outcome, including when we drop the future.
    for (request, stop, rows, on_disk, (status, confirmed, uncertain)) in [
        (Insert, Slow, 65, 65, (Succeeded, 65, 0)),
        (AuditedInsert, Slow, 65, 65, (Succeeded, 65, 0)),
        (Save, Rejected, 80, 32, (Failed, 32, 0)),
        (Insert, LostProducer(35), 80, 32, (Failed, 32, 0)),
        (Insert, LostReply(2), 80, 64, (Unknown, 32, 32)),
        (Save, LostReply(2), 35, 35, (Unknown, 32, 3)),
        (SingleInsert, LostReply(2), 16, 2, (Unknown, 1, 1)),
        (Insert, LostRollback, 35, 32, (Unknown, 32, 3)),
        (Insert, Read(1), 80, 0, (Cancelled, 0, 0)),
        (Insert, Read(36), 80, 32, (Cancelled, 32, 0)),
        (Insert, Commit(2), 80, 64, (Cancelled, 32, 32)),
        (Insert, Commit(2), 35, 35, (Cancelled, 32, 3)),
        (SingleInsert, Commit(2), 16, 2, (Cancelled, 1, 1)),
    ] {
        let writes = Writes::default();
        let (send, received) = std::sync::mpsc::channel();
        let _listener = writes
            .watch(|_| true)
            .subscribe(move |e| send.send(*e).unwrap())?;
        copy(request, stop, rows, on_disk, Some(writes))?;
        assert_eq!(
            received.try_iter().collect::<Vec<_>>(),
            [WriteOutcome {
                unit: WriteUnit::Batch,
                status,
                confirmed,
                uncertain,
            }],
            "{request:?} {stop:?} rows={rows}"
        );
    }
    Ok(())
}

#[test]
fn limiting_writes_to_one_keeps_progress_and_uncertainty_per_record() -> Test {
    exercise(Request::SingleInsert, Stop::Slow, 16, 16)?;
    exercise(Request::SingleInsert, Stop::Read(2), 16, 1)?;
    exercise(Request::SingleInsert, Stop::Commit(2), 16, 2)?;
    exercise(Request::SingleInsert, Stop::LostProducer(3), 16, 2)?;
    exercise(Request::SingleInsert, Stop::LostReply(2), 16, 2)
}

fn ordinary(dir: &Path) -> Test<App> {
    let file = |name: Store| {
        Database::new("sqlite", dir.join(name.name()).to_string_lossy())
            .named(name)
            .create_if_missing()
    };
    let policy =
        Policy::<Packet>::new().must("positive", "Expected a positive key", |p| p.id > 0)?;
    Ok(kor::app!(using = [manage::<Packet>()])?
        .with(policy)
        .with(file(HOME))
        .with(file(COLD))
        .build()?)
}

#[test]
fn streams_honor_validation_and_stop_on_the_first_failed_item() -> Test {
    let dir = p1_relational::scratch()?;
    let app = ordinary(dir.path())?;
    block_on(app.scope(async {
        let error = records([packet(1), packet(-2), packet(3)])
            .save()
            .with(COLD)
            .await
            .unwrap_err();
        assert_eq!(error.confirmed, 1);
        assert_eq!(error.uncertain, 0);
        assert!(matches!(error.reason, Error::Rejected(codes) if codes == ["positive"]));
        let input = iter([Ok(packet(2)), Err(Error::Decode), Ok(packet(3))]);
        let error = stream(input).insert().with(COLD).await.unwrap_err();
        assert_eq!(error.confirmed, 1);
        assert_eq!(error.uncertain, 0);
        assert!(matches!(error.reason, Error::Decode));
        let rows: Vec<Packet> = Packet::all().with(COLD).await?;
        assert_eq!(rows.len(), 2);
        let result = transaction(async {
            Packet::all()
                .with(COLD)
                .save()
                .with(HOME)
                .await
                .map_err(|e| e.reason)
        })
        .await;
        assert!(matches!(result, Err(Error::SplitTransaction)));
        Test::Ok(())
    }))??;
    assert!(!dir.path().join(HOME.name()).exists());
    verify(&dir.path().join(COLD.name()), 1, 2)
}

#[test]
fn mandatory_visibility_applies_before_a_conflict_stops_the_copy() -> Test {
    let dir = p1_relational::scratch()?;
    let app = ordinary(dir.path())?;
    block_on(app.scope(async {
        records((1..=37).map(packet)).insert().with(HOME).await?;
        packet(35).insert().with(COLD).await?;
        let visible = || {
            Packet::records()
                .seal(&Packet::rule(|p| p.id > 1))
                .query(|p| p.id < 37)
                .order_by(|p| p.id)
                .with(HOME)
        };
        let stopped = visible().insert().with(COLD).await.unwrap_err();
        assert!(matches!(stopped.reason, Error::Conflict));
        assert_eq!(stopped.confirmed, 32);
        assert_eq!(stopped.uncertain, 0);
        // The first group copied 2..=33. The second group refused key 35,
        // leaving neither 34 nor 36. Key 1 was outside mandatory visibility.
        let rows = Packet::query(|p| p.id > 0)
            .order_by(|p| p.id)
            .with(COLD)
            .await?;
        assert!(rows.iter().map(|r| r.id).eq((2..=33).chain([35])));
        let saved = visible().save().with(COLD).await?;
        assert_eq!(saved, 35);
        Test::Ok(())
    }))??;
    verify(&dir.path().join(HOME.name()), 1, 37)?;
    verify(&dir.path().join(COLD.name()), 2, 36)
}

#[test]
fn a_changed_default_cannot_redirect_remaining_writes() -> Test {
    let dir = p1_relational::scratch()?;
    let app = ordinary(dir.path())?;
    let db = app.run(|db: &Databases| db.clone())?;
    db.set_default(HOME)?;
    let rows = iter((1..=3).map(move |id| {
        if id == 2 {
            db.set_default(COLD)?;
        }
        Ok(packet(id))
    }));
    let error = block_on(app.scope(stream(rows).save()))?.unwrap_err();
    assert!(matches!(error.reason, Error::RouteChanged));
    assert_eq!(error.confirmed, 1);
    assert_eq!(error.uncertain, 0);
    assert!(!dir.path().join(COLD.name()).exists());
    verify(&dir.path().join(HOME.name()), 1, 1)
}

#[test]
fn an_open_reader_cannot_deliver_buffered_records_to_another_host() -> Test {
    let dir = p1_relational::scratch()?;
    let app = ordinary(dir.path())?;
    let other = ordinary(dir.path())?;
    block_on(async {
        app.scope(records((1..=8).map(packet)).insert().with(HOME))
            .await??;
        let mut rows = Packet::query(|p| p.id > 0).order_by(|p| p.id).stream();
        assert_eq!(app.scope(rows.next()).with(HOME).await??.unwrap().id, 1);
        assert!(matches!(
            other.scope(rows.next()).with(HOME).await?,
            Err(kor::linqr::PageError::Source(Error::RouteChanged))
        ));
        Test::Ok(())
    })?;
    verify(&dir.path().join(HOME.name()), 1, 8)
}

#[test]
fn a_cancelled_pull_cannot_release_its_first_row_in_a_different_scope() -> Test {
    let dir = p1_relational::scratch()?;
    let app = host(Stop::Read(2))?;
    let db = app.run(|db: &Databases| db.clone())?;
    let probe = block_on(
        app.scope(async {
            db.add(
                Database::new(
                    "measured",
                    dir.path().join("cancel.sqlite").to_string_lossy(),
                )
                .named(HOME)
                .create_if_missing(),
            )?;
            records([packet(1), packet(2)]).save().with(HOME).await?;
            Test::Ok(Scope::get::<Probe>()?)
        })
        .with(Probe {
            stop: Stop::Read(2),
            ..Probe::default()
        }),
    )??;
    probe.committed.store(0, SeqCst);
    let mut rows = Packet::all().order_by(|p| p.id).stream();
    {
        let mut pending = Box::pin(app.scope(rows.pull(2)).with(HOME));
        wait(|| {
            assert!(block_on(poll_once(&mut pending)).is_none());
            probe.paused.load(SeqCst)
        });
        // The first row is ready, the worker cannot yet emit the second.
        assert!(block_on(poll_once(&mut pending)).is_none());
    }
    probe.resume.store(true, SeqCst);
    assert_eq!(rows.position(), 0);
    let other = ordinary(dir.path())?;
    assert!(matches!(
        block_on(other.scope(rows.next()).with(HOME))?,
        Err(kor::linqr::PageError::Source(Error::RouteChanged))
    ));
    assert_eq!(rows.position(), 0);
    assert!(rows.is_closed());
    Ok(())
}

#[test]
fn callers_choose_whether_absent_keys_matter() -> Test {
    let dir = p1_relational::scratch()?;
    let app = ordinary(dir.path())?;
    block_on(async {
        assert!(Packet::get(Vec::<i64>::new()).await?.is_empty());
        app.scope(async {
            records([packet(2), packet(7)]).save().await?;
            let ids = [7, 2, 7, 4];
            let present = Packet::get(ids).await?;
            assert!(present.iter().map(|p| p.id).eq([7, 2]));
            assert!(matches!(
                Packet::get(ids).require().await,
                Err(Error::NotFound)
            ));
            let answers = Packet::get(ids).mapped().await?;
            assert_eq!(answers.get(7).unwrap().id, 7);
            let absent = answers
                .query(|e| e.value.is_none())
                .select(|e| e.key)
                .all()?;
            assert_eq!(absent, [4]);
            Test::Ok(())
        })
        .with(HOME)
        .await?
    })
}
