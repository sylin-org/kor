#![forbid(unsafe_code)]

use futures_executor::block_on;
use futures_lite::future::{poll_once, yield_now};
use kor::{App, Scope, prelude::*};
use kor_ai::{Embed, Vector};
use kor_data::{Manage, Record, Retention, RetentionAction, Store, Stores, provider::Rows};
use linqr::{
    ScopeExt, Under,
    entity::ColumnDef,
    guard::{AccessDecision, ColumnUsage, Guard, GuardContributor, Permit},
};
use search::{Error, Similar};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
};

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;
const HERE: Store = Store::named("here");
const OTHER: Store = Store::named("other");

#[entity]
#[derive(Debug)]
struct Task {
    id: i64,
    visible: bool,
    branch: String,
    title: String,
    note: String,
}

fn original() -> Task {
    Task {
        id: 1,
        visible: true,
        branch: "Lisbon".into(),
        title: "flight".into(),
        note: "original".into(),
    }
}

async fn search() -> Result<Vec<Task>, Error> {
    let audience = Scope::get::<Audience>().map_err(|_| Error::Selection)?;
    let first = audience.0;
    let permit = Permit::new(
        Task::rule(|t| t.id >= first),
        Guard::new().with(Current),
        audience,
    );
    Task::records()
        .seal(&Task::rule(|t| t.visible))
        .under(&permit)
        .under(&Task::rule(|t| t.id < 3))
        .query(|t| t.branch == "Lisbon")
        .similar_to("trip")
        .take(1)
        .await
}

#[derive(Default, Clone)]
struct Slow(Arc<AtomicBool>, Arc<AtomicBool>);
struct Audience(i64);

// A permit can combine session identity with its row and column decisions.
struct Current;
impl GuardContributor<Arc<Audience>> for Current {
    fn check_column(
        &self,
        _: &ColumnDef,
        _: ColumnUsage,
        audience: &Arc<Audience>,
    ) -> AccessDecision {
        if Scope::get::<Audience>().is_ok_and(|now| Arc::ptr_eq(&now, audience)) {
            AccessDecision::Permit
        } else {
            AccessDecision::Deny("audience changed".into())
        }
    }
}

impl Embed for Slow {
    async fn embed<const N: usize>(&self, s: &str) -> Result<Vector<N>, kor_ai::Error> {
        if s == "flight" {
            self.0.store(true, Relaxed);
            yield_now().await;
            if self.1.load(Relaxed) {
                return Err(kor_ai::Error::Refused);
            }
        }
        Ok(Vector::new([if s == "trip" { 0.0 } else { 1.0 }; N]))
    }
}

async fn pause(model: &Slow) -> std::pin::Pin<Box<impl Future<Output = Result<Vec<Task>, Error>>>> {
    model.0.store(false, Relaxed);
    let mut pending = Box::pin(search());
    while !model.0.load(Relaxed) {
        assert!(poll_once(&mut pending).await.is_none());
    }
    pending
}

#[test]
fn a_guarded_archive_search_rechecks_inspection_before_submitting_text() -> Test {
    struct Inspect;
    struct Audit;
    impl GuardContributor<AtomicUsize> for Audit {
        fn on_access(&self, column: &ColumnDef, usage: ColumnUsage, reads: &AtomicUsize) {
            if column.path == ["title"] && usage == ColumnUsage::Project {
                reads.fetch_add(1, Relaxed);
            }
        }
    }
    #[derive(Clone, Default)]
    struct PausePrompt {
        paused: Arc<AtomicBool>,
        submitted: Arc<AtomicBool>,
    }
    impl Embed for PausePrompt {
        async fn embed<const N: usize>(&self, text: &str) -> Result<Vector<N>, kor_ai::Error> {
            if text == "trip" {
                self.paused.store(true, Relaxed);
                yield_now().await;
            } else {
                self.submitted.store(true, Relaxed);
            }
            Ok(Vector::new([1.; N]))
        }
    }

    let dir = p1_relational::scratch()?;
    let table = Arc::new(p1_relational::sqlite(dir.path()).table::<Task>()?);
    let model = PausePrompt::default();
    let app = search::install::<Task>(App::builder())
        .store_shared(table.clone())
        .with(Retention::<Task>::new(|action| match action {
            RetentionAction::Inspect => Scope::get::<Inspect>().map(drop),
            _ => Ok(()),
        }))
        .with(search::text::<Task>(|t| t.title))
        .with(search::using::<2>(model.clone()))
        .build()?;
    block_on(async {
        app.scope(table.ensure_managed()).await??;
        let task = app.scope(original().save()).await??;
        app.scope(task.delete()).await??;
        let reads = AtomicUsize::new(0);
        let permit = Guard::allow_unclassified().with(Audit).on::<Task>(&reads);
        let run = |rows| {
            Retention::select(Task::records(), rows)
                .under(&permit)
                .query(|t| t.branch == "Lisbon")
                .similar_to("trip")
                .take(1)
        };
        assert!(app.scope(run(Rows::Live)).await??.is_empty());
        for rows in [Rows::Archived, Rows::All] {
            assert!(matches!(app.scope(run(rows)).await?, Err(Error::Selection)));
            model.paused.store(false, Relaxed);
            model.submitted.store(false, Relaxed);
            reads.store(0, Relaxed);
            let mut pending = Box::pin(run(rows));
            while !model.paused.load(Relaxed) {
                assert!(
                    app.scope(poll_once(&mut pending))
                        .with(Inspect)
                        .await?
                        .is_none()
                );
            }
            // The row has already been read. Only the prompt has reached the model.
            let result = app.scope(pending).await?;
            assert!(!model.submitted.load(Relaxed));
            assert!(matches!(result, Err(Error::Changed)));
            assert_eq!(reads.swap(0, Relaxed), 1);
            assert_eq!(app.scope(run(rows)).with(Inspect).await??[0].id, 1);
            assert_eq!(reads.load(Relaxed), 2, "one ranking read and one delivery");
            assert!(model.submitted.load(Relaxed));
        }
        Test::Ok(())
    })?;
    dir.close()?;
    Ok(())
}

#[test]
fn only_the_winners_still_eligible_may_be_delivered() -> Test {
    let dir = p1_relational::scratch()?;
    let model = Slow::default();
    block_on(async {
        let db = kor_data_sqlite::sqlite(dir.path().join("tasks.sqlite"));
        let first = db.table::<Task>()?;
        first.ensure().await?;
        let second = p1_relational::sqlite(dir.path()).table::<Task>()?;
        second.ensure().await?;
        let stores = Stores::new()
            .at(HERE, Arc::new(first))
            .at(OTHER, Arc::new(second))
            .prefer(HERE);
        let app = search::install::<Task>(App::builder())
            .stores(stores)
            .context(Audience(1))
            .with(search::text::<Task>(|t| t.title))
            .with(search::using::<2>(model.clone()))
            .build()?;
        app.scope(async {
            original().save().await?;
            OTHER.scope(original().save()).await??;
            // Even identical answers cannot authorize a move to a new store.
            let pending = pause(&model).await;
            assert!(matches!(OTHER.scope(pending).await?, Err(Error::Changed)));
            let pending = pause(&model).await;
            let result = Scope::current()?
                .carry(pending)
                .with(search::using::<2>(Slow::default()))
                .await?;
            assert!(matches!(result, Err(Error::Changed)));

            let pending = pause(&model).await;
            let other = Scope::current()?.carry(pending).with(Audience(2)).await?;
            assert!(matches!(other, Err(Error::Changed)));
            assert!(
                Scope::current()?
                    .carry(search())
                    .with(Audience(2))
                    .await??
                    .is_empty()
            );

            // A content-dependent provider error needs the same check as a hit.
            model.1.store(true, Relaxed);
            assert!(matches!(
                search().await,
                Err(Error::Embedding(kor_ai::Error::Refused))
            ));
            let pending = pause(&model).await;
            Task {
                visible: false,
                ..original()
            }
            .save()
            .await?;
            assert!(matches!(pending.await, Err(Error::Changed)));
            original().save().await?;
            model.1.store(false, Relaxed);

            // A runner-up exists. Losing the sole winner does not request a refill.
            Task {
                id: 2,
                title: "other".into(),
                ..original()
            }
            .save()
            .await?;
            for change in [
                Task {
                    visible: false,
                    ..original()
                },
                Task {
                    branch: "Paris".into(),
                    ..original()
                },
                Task {
                    title: "revised".into(),
                    ..original()
                },
            ] {
                let pending = pause(&model).await;
                change.save().await?;
                assert!(pending.await?.is_empty());
                original().save().await?;
            }
            let pending = pause(&model).await;
            Task {
                id: 2,
                title: "trip".into(),
                ..original()
            }
            .save()
            .await?;
            assert_eq!(pending.await?[0].id, 1);
            Task::get(2).require().await?.delete().await?;
            let pending = pause(&model).await;
            Task {
                id: 2,
                title: "trip".into(),
                ..original()
            }
            .save()
            .await?;
            assert_eq!(pending.await?[0].id, 1);
            assert_eq!(search().await?[0].id, 2);
            Task::get(2).require().await?.delete().await?;
            let pending = pause(&model).await;
            Task::get(1).require().await?.delete().await?;
            assert!(pending.await?.is_empty());
            assert!(search().await?.is_empty());

            original().save().await?;
            let pending = pause(&model).await;
            Task::get(1).require().await?.delete().await?;
            Task {
                note: "new lifetime".into(),
                ..original()
            }
            .save()
            .await?;
            // A point belongs to text. No row or observation survives the first read.
            assert_eq!(pending.await?[0].note, "new lifetime");
            Test::Ok(())
        })
        .await??;
        Test::Ok(())
    })?;
    dir.close()?;
    Ok(())
}
