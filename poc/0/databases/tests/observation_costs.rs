#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor::prelude::*;
use kor_data::{Database, Record, manage};
use std::time::Instant;

type Test = Result<(), Box<dyn std::error::Error>>;
const SAVES: i64 = 64;

#[entity]
struct Counter {
    id: i64,
    value: i64,
}

async fn sample() -> Test {
    let started = Instant::now();
    for value in 1..=SAVES {
        Counter { id: 1, value }.save().await?;
    }
    let elapsed = started.elapsed();
    eprintln!("{SAVES} saves in {elapsed:?}");
    assert_eq!(Counter::get(1).require().await?.value, SAVES);
    Ok(())
}

#[test]
#[ignore = "local SQLite timing, see docs/study/observation/costs.md"]
fn repeated_saves() -> Test {
    let dir = p1_relational::scratch()?;
    let file = dir.path().join("counts.sqlite");
    let app = kor::app!(using = [manage::<Counter>()])?
        .with(Database::new("sqlite", file.to_string_lossy()).create_if_missing())
        .build()?;
    block_on(app.scope(Counter { id: 1, value: 0 }.save()))??;

    use kor_data::Writes;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::Relaxed},
    };

    // Rotate the first case. None omits the source, Some(0) keeps it idle.
    let mut cases = [None, Some(0), Some(1), Some(4)];
    for _ in 0..cases.len() {
        for interests in cases {
            eprint!("{interests:?} ");
            let Some(n) = interests else {
                block_on(app.scope(sample()))??;
                continue;
            };
            let writes = Writes::default();
            let mut listeners = Vec::new();
            for _ in 0..n {
                let count = Arc::new(AtomicUsize::new(0));
                let received = count.clone();
                let guard = writes.watch(|_| true).subscribe(move |e| {
                    received.fetch_add(e.confirmed, Relaxed);
                })?;
                listeners.push((guard, count));
            }
            block_on(app.scope(sample()).with(writes))??;
            for (_, count) in listeners {
                assert_eq!(count.load(Relaxed), SAVES as usize);
            }
        }
        cases.rotate_left(1);
    }
    Ok(())
}
