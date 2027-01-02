#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor::watch::Change::{Entered, Exited, Modified};
use kor::{Access, App, WatchError, prelude::*};
use kor_data::{Manage, QueryChoice, Record, WatchQuery};
use kor_data_relational::{Column, Database, Error, Session, Table, Value};
use kor_media::{Image, png};
use linqr::Under;
use linqr::entity::ColumnDef;
use linqr::guard::{AccessDecision, ColumnUsage, Guard, GuardContributor, Permit};
use p6_attachments::Attachment;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;
const WAIT: Duration = Duration::from_secs(20);
const INTERVAL: Duration = Duration::from_millis(30);

#[test]
fn sqlite() -> Test {
    let dir = p1_relational::scratch()?;
    block_on(queue(p1_relational::sqlite(dir.path())))?;
    dir.close()?;
    Ok(())
}

#[cfg(feature = "postgres")]
#[test]
fn postgres() -> Test {
    block_on(queue(p1_relational::postgres()))
}

fn table(db: &Database) -> Result<Table<Attachment>, Error> {
    db.named_table::<Attachment>("inbox")?
        .with(p6_previews::work())
}

fn screen(id: i64) -> Attachment {
    let png = png::encode(&Image::new_rgba8(20, 30)).unwrap();
    Attachment::new(id, format!("{id}.png"), png)
}

fn eventually(mut observed: impl FnMut() -> bool) {
    let limit = Instant::now() + WAIT;
    while !observed() {
        assert!(Instant::now() < limit, "observation did not converge");
        std::thread::sleep(Duration::from_millis(5));
    }
}

// Even a refresh already in flight belongs to the old queue. Switching to
// an empty queue must not turn every old member into a departure.
async fn change_store(db: &Database) -> Test {
    use kor_data::{DATABASE, Store, Stores};
    const INBOX: Store = Store::named("inbox");
    const EMPTY: Store = Store::named("empty");
    let before = Traffic::default();
    let after = Traffic::default();
    let a = Arc::new(
        before
            .wrap(db)
            .observe_every(INTERVAL)?
            .named_table::<Attachment>("first_queue")?,
    );
    let b = Arc::new(
        after
            .wrap(db)
            .observe_every(INTERVAL)?
            .named_table::<Attachment>("next_queue")?,
    );
    a.ensure().await?;
    b.ensure().await?;
    let changed = Arc::new(AtomicBool::new(false));
    let app = App::builder()
        .stores(Stores::new().at(INBOX, a).at(EMPTY, b))
        .context(changed.clone())
        .with(
            DATABASE
                .from(|switch: &Arc<AtomicBool>| {
                    Some(if switch.load(SeqCst) { EMPTY } else { INBOX })
                })
                .live(),
        )
        .build()?;
    app.scope(async {
        screen(88).save().await?;
        let (left,departures)=mpsc::channel();
        let names=Attachment::watch(|a| a.id == 88).select(|a| a.filename.clone());
        let watch=names.on(Exited,move |name| left.send(name.clone()).unwrap())?;
        assert_eq!(watch.initial()?, ["88.png"]);
        let untouched=after.reads();
        let (reading,release)=before.pause();
        reading.recv_timeout(WAIT)?;
        changed.store(true,SeqCst);
        release.send(())?;
        eventually(|| watch.current().is_err());
        assert!(matches!(watch.current(),Err(WatchError::Source(message)) if message.contains("store or partition changed")));
        assert!(departures.try_recv().is_err());
        assert_eq!(after.reads(),untouched,"refresh crossed stores");
        drop(watch);
        let fresh=Attachment::watch(|a| a.id == 88).select(|a| a.id).on(Entered, |_| {})?;
        assert!(fresh.initial()?.is_empty());
        assert!(after.reads() > untouched);
        let inbox=Attachment::all().with(INBOX).watch().select(|a| a.id).on(Entered, |_| {})?;
        assert_eq!(inbox.initial()?,[88]);
        Test::Ok(())
    }).await?
}

async fn queue(db: Database) -> Test {
    change_store(&db).await?;
    let records = table(&db)?;
    records.ensure().await?;
    let jobs = records.outbox()?;
    let writer = App::builder().store(records).build()?;
    writer.scope(screen(99).save()).await??;
    let separate = db.named_table::<Attachment>("other_inbox")?;
    separate.ensure().await?;
    let other = App::builder().store(separate).build()?;
    other.scope(screen(3).save()).await??;

    let counter = Traffic::default();
    let inspected = counter.wrap(&db).observe_every(INTERVAL)?;
    let desk = App::builder().read_from(table(&inspected)?).build()?;
    let (quiet, release) = desk
        .scope(async {
            let staff = Permit::from(Attachment::rule(|a| a.id < 20));
            let list = || {
                Attachment::records()
                    .under(&staff)
                    .query(Attachment::awaiting_preview().test())
            };
            let pending = list().watch();
            let names = pending.select(|a| a.filename.clone());
            let later = pending.watch(|a| a.id > 1).select(|a| a.id);
            let (changes, seen) = mpsc::channel();
            assert_eq!(counter.reads(), 0);
            // Pause after the SELECT but before the caller can see the empty
            // answer. Commit on another connection during that exact window.
            let (reached, release) = counter.pause();
            let second = db.clone();
            let race = std::thread::spawn(move || {
                reached.recv_timeout(WAIT).unwrap();
                let other = App::builder()
                    .store(table(&second).unwrap())
                    .build()
                    .unwrap();
                block_on(other.scope(screen(1).save())).unwrap().unwrap();
                release.send(()).unwrap();
            });
            let names_now = names.on(Entered, move |n| changes.send(n.clone()).unwrap())?;
            race.join().unwrap();
            assert!(names_now.initial()?.is_empty());
            assert_eq!(seen.recv_timeout(WAIT)?, "1.png");
            let (additional, additions) = mpsc::channel();
            let late = names.on(Entered, move |n| additional.send(n.clone()).unwrap())?;
            assert_eq!(late.initial()?, ["1.png"]);
            assert!(additions.try_recv().is_err());
            let (changed, edits) = mpsc::channel();
            let titles = names.on(Modified, move |n| changed.send(n.clone()).unwrap())?;
            let (private, notes) = mpsc::channel();
            let staff_only = pending
                .select(|a| a.note.clone())
                .on(Modified, move |text| private.send(text.clone()).unwrap())?;
            let entry = later.on(Entered, |_| {})?;
            assert!(entry.initial()?.is_empty());

            let mut first = writer.scope(Attachment::get(1).require()).await??;
            let before = titles.revision()?;
            first.note = "Internal".into();
            writer.scope(first.save()).await??;
            assert_eq!(notes.recv_timeout(WAIT)?, "Internal");
            eventually(|| titles.revision().unwrap() > before);
            assert!(edits.try_recv().is_err());
            assert!(seen.try_recv().is_err());
            first.filename = "corrected.png".into();
            writer.scope(first.save()).await??;
            assert_eq!(edits.recv_timeout(WAIT)?, "corrected.png");

            let deny = Permit::from_guard(Guard::new().with(LabelsOnly), ());
            let denied = Attachment::records()
                .under(deny)
                .query(|_| true)
                .watch()
                .select(|a| a.filename.clone())
                .on(Entered, |_| {});
            assert!(matches!(denied, Err(WatchError::Revoked)));

            let access = Access::new();
            let granted = names
                .allowed_by(&access)
                .on(Entered, |_| panic!("access revoked"))?;
            let (reading, resume) = counter.pause();
            reading.recv_timeout(WAIT)?;
            access.revoke();
            assert_eq!(granted.current(), Err(WatchError::Revoked));
            resume.send(())?;

            let interrupted = App::builder()
                .store(table(&db.clone().wrap_sessions(FailAfterRequest))?)
                .build()?;
            assert!(interrupted.scope(screen(2).save()).await?.is_err());
            assert!(!jobs.pending().await?.iter().any(|j| j.key == 2));
            assert!(writer.scope(Attachment::get(2)).await??.is_none());
            let revision = titles.revision()?;
            eventually(|| titles.revision().unwrap() > revision + 1);
            assert!(seen.try_recv().is_err());
            writer.scope(screen(2).save()).await??;
            assert_eq!(seen.recv_timeout(WAIT)?, "2.png");
            assert_eq!(additions.recv_timeout(WAIT)?, "2.png");
            eventually(|| entry.current().unwrap() == [2]);
            let small = names.limit(1).on(Entered, |_| {});
            assert!(matches!(small, Err(WatchError::Capacity { limit: 1 })));
            drop(entry);

            let (done, removed) = mpsc::channel();
            let departures = names.on(Exited, move |n| done.send(n.clone()).unwrap())?;
            writer
                .scope(async { p6_previews::prepare(2).await?.unwrap().publish().await })
                .await??;
            assert_eq!(removed.recv_timeout(WAIT)?, "2.png");
            let actual: Vec<_> = list()
                .all()
                .await?
                .iter()
                .map(|a| a.filename.clone())
                .collect();
            assert_eq!(actual, ["corrected.png"]);
            eventually(|| names_now.current().unwrap() == actual);

            // Detach with a read already admitted. Wait at the driver so a slow
            // connection cannot be mistaken for a newly admitted read later.
            let (reading, release) = counter.pause();
            reading.recv_timeout(WAIT)?;
            let quiet = counter.reads();
            drop((titles, staff_only, late, names_now, departures));
            release.send(())?;
            counter.idle();
            // With no remaining listener, required work still commits.
            writer.scope(screen(4).save()).await??;
            std::thread::sleep(INTERVAL * 3);
            assert_eq!(counter.reads(), quiet);
            assert!(jobs.pending().await?.iter().any(|j| j.key == 4));
            let again = names.on(Entered, |_| panic!("the new baseline is silent"))?;
            assert_eq!(again.current()?, ["corrected.png", "4.png"]);
            // A lost read stops the observation without manufacturing departures.
            let incomplete = names.on(Exited, |_| panic!("interruption is not departure"))?;
            counter.interrupt.store(true, SeqCst);
            eventually(|| !incomplete.is_active());
            assert!(matches!(incomplete.current(), Err(WatchError::Source(_))));
            assert!(matches!(again.current(), Err(WatchError::Source(_))));
            let fresh = names.on(Entered, |_| panic!("quiet restart"))?;
            let expected: Vec<_> = list()
                .order_by(|a| a.id)
                .select(|a| a.filename)
                .all()
                .await?;
            assert_eq!(fresh.current()?, expected);
            drop(fresh);
            let quick = Attachment::watch(|a| a.id == 4)
                .select(|a| a.id)
                .on(Exited, |_| {})?;
            assert_eq!(quick.initial()?, [4]);
            drop(quick);

            // One expression is enough. The surrounding operation owns both branches.
            let (enter, admitted) = mpsc::channel();
            let (exit, retired) = mpsc::channel();
            Attachment::watch(Attachment::awaiting_preview().test())
                .watch(|a| a.id == 5)
                .when(move |a| enter.send(a.filename.clone()).unwrap())
                .otherwise(move |a| exit.send(a.filename.clone()).unwrap());
            let mut fifth = writer.scope(screen(5).save()).await??;
            assert_eq!(admitted.recv_timeout(WAIT)?, "5.png");
            fifth.allowed = false;
            writer.scope(fifth.save()).await??;
            assert_eq!(retired.recv_timeout(WAIT)?, "5.png");
            let (reading, release) = counter.pause();
            reading.recv_timeout(WAIT)?;
            Test::Ok((counter.reads(), release))
        })
        .await??;
    release.send(())?;
    counter.idle();
    std::thread::sleep(INTERVAL * 3);
    assert_eq!(counter.reads(), quiet, "scope still reading");
    Ok(())
}

struct LabelsOnly;
impl GuardContributor<()> for LabelsOnly {
    fn check_column(&self, column: &ColumnDef, _: ColumnUsage, _: &()) -> AccessDecision {
        if column.path == ["content"] {
            AccessDecision::Deny("label access only".into())
        } else {
            AccessDecision::Permit
        }
    }
}

type Gate = (mpsc::Sender<()>, mpsc::Receiver<()>);

#[derive(Default, Clone)]
struct Traffic {
    count: Arc<AtomicUsize>,
    active: Arc<AtomicUsize>,
    interrupt: Arc<AtomicBool>,
    pause: Arc<Mutex<Option<Gate>>>,
}

impl Traffic {
    fn wrap(&self, db: &Database) -> Database {
        let inspect = self.clone();
        db.clone()
            .wrap_sessions(move |driver| Observed(driver, inspect.clone()))
    }

    fn reads(&self) -> usize {
        self.count.load(SeqCst)
    }

    fn pause(&self) -> (mpsc::Receiver<()>, mpsc::Sender<()>) {
        let (entered, reached) = mpsc::channel();
        let (release, resume) = mpsc::channel();
        *self.pause.lock().unwrap() = Some((entered, resume));
        (reached, release)
    }

    fn idle(&self) {
        eventually(|| self.active.load(SeqCst) == 0);
        std::thread::sleep(INTERVAL * 2);
        eventually(|| self.active.load(SeqCst) == 0);
    }
}

struct Observed(Box<dyn Session>, Traffic);
impl Session for Observed {
    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, Error> {
        self.1.active.fetch_add(1, SeqCst);
        let rows = self.0.query(sql, params)?;
        self.1.count.fetch_add(1, SeqCst);
        let pause = self.1.pause.lock().unwrap().take();
        if let Some((entered, resume)) = pause {
            entered.send(()).unwrap();
            resume.recv_timeout(WAIT).unwrap();
        }
        self.1.active.fetch_sub(1, SeqCst);
        if self.1.interrupt.swap(false, SeqCst) {
            return Err(Error::Driver("interrupted after reading rows"));
        }
        Ok(rows)
    }
    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, Error> {
        self.0.execute(sql, params)
    }
    fn columns(&mut self, table: &str) -> Result<Vec<Column>, Error> {
        self.0.columns(table)
    }
    fn unique_keys(&mut self, table: &str) -> Result<Vec<Vec<String>>, Error> {
        self.0.unique_keys(table)
    }
}

struct FailAfterRequest(Box<dyn Session>);
impl Session for FailAfterRequest {
    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, Error> {
        self.0.query(sql, params)
    }
    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, Error> {
        let count = self.0.execute(sql, params)?;
        if sql.starts_with(r#"INSERT INTO "__kor_work_inbox""#) {
            assert_eq!(count, 1);
            return Err(Error::Driver("rolled back after recording work"));
        }
        Ok(count)
    }
    fn columns(&mut self, table: &str) -> Result<Vec<Column>, Error> {
        self.0.columns(table)
    }
    fn unique_keys(&mut self, table: &str) -> Result<Vec<Vec<String>>, Error> {
        self.0.unique_keys(table)
    }
}
