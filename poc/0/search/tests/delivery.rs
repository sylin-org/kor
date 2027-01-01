#![forbid(unsafe_code)]

use futures_executor::block_on;
use futures_lite::future::{poll_once, yield_now};
use kor::{App, Scope, prelude::*};
use kor_ai::{Embed, Vector};
use kor_data::{Manage, Record, Store, Stores};
use linqr::ScopeExt;
use search::{Error, Similar};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering::Relaxed},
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
    Task::records()
        .seal(&Task::rule(|t| t.visible))
        .query(|t| t.branch == "Lisbon")
        .similar_to("trip")
        .take(1)
        .await
}

#[derive(Default, Clone)]
struct Slow(Arc<AtomicBool>, Arc<AtomicBool>);
struct Audience(i64);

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
fn only_the_confirmed_selection_may_supply_answers() -> Test {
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
        let app = App::builder()
            .stores(stores)
            .context(Audience(1))
            .context(
                search::text(|t: &Task| &t.title)
                    .under(|a: &Audience| {
                        let start = a.0;
                        Task::rule(|t| t.id >= start)
                    })
                    .under(|_: &Audience| Task::rule(|t| t.id < 3)),
            )
            .context(search::using::<2>(model.clone()))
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
                    title: "private details".into(),
                    ..original()
                },
                Task {
                    id: 2,
                    title: "trip".into(),
                    ..original()
                },
            ] {
                let pending = pause(&model).await;
                change.save().await?;
                let error = pending.await.unwrap_err();
                assert!(matches!(error, Error::Changed));
                assert!(!format!("{error:?} {error}").contains("private details"));
                original().save().await?;
            }
            assert_eq!(search().await?[0].id, 2);
            Task::require(2).await?.delete().await?;
            let pending = pause(&model).await;
            Task::require(1).await?.delete().await?;
            assert!(matches!(pending.await, Err(Error::Changed)));
            assert!(search().await?.is_empty());

            original().save().await?;
            let pending = pause(&model).await;
            Task::require(1).await?.delete().await?;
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
