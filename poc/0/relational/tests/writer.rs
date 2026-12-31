#![forbid(unsafe_code)]
#![cfg(feature = "sqlite")]

use kor::{App, AppBuilder};
use kor_data::{Manage, Record, Refused, Tracked, writes};
use p1_domain::{Country, Todo};

async fn add_task(title: &str) -> Result<Tracked<Todo>, Refused<Todo>> {
    p1_records::task(title, false).save().await
}

fn refused(host: AppBuilder, problem: &str) {
    let Err(error) = host.build() else {
        panic!("accepted an unsatisfied writer requirement")
    };
    let message = error.to_string();
    for clue in [problem, "add_task", "Writer", "Todo"] {
        assert!(message.contains(clue), "{message} omits {clue}");
    }
}

#[test]
fn check_the_operation_before_opening_the_store() -> Result<(), Box<dyn std::error::Error>> {
    let dir = p1_relational::scratch()?;
    let db = p1_relational::sqlite(dir.path());
    let tasks = || db.table::<Todo>();
    let archive = || db.named_table::<Todo>("archive");
    let operation = || writes::<Todo>(add_task);

    for host in [
        App::builder(),
        App::builder().with(add_task),
        App::builder().with(tasks()?),
        App::builder().manage::<Todo>(),
        App::builder().read_from(tasks()?),
        App::builder().store(db.table::<Country>()?),
    ] {
        refused(host.with(operation()), "Missing");
    }
    refused(
        App::builder()
            .with(operation())
            .store(tasks()?)
            .store(archive()?),
        "Multiple",
    );
    refused(
        App::builder()
            .store(archive()?)
            .store(tasks()?)
            .with(operation()),
        "Multiple",
    );

    // A second binding cannot shadow the declared writer in the running scope.
    for host in [
        App::builder().store(tasks()?).read_from(archive()?),
        App::builder().read_from(archive()?).store(tasks()?),
    ] {
        assert!(host.with(operation()).build().is_err());
    }

    // Removing the consumer leaves ordinary registration checks in place.
    let duplicate = App::builder().store(tasks()?).store(archive()?);
    assert!(duplicate.build().is_err());
    drop(App::builder().read_from(tasks()?).build()?);
    drop(App::builder().with(operation()).store(tasks()?).build()?);
    drop(App::builder().store(tasks()?).with(operation()).build()?);
    // Publishing the very same function as a value is an independent choice.
    let exported = App::builder().with(add_task).with(operation());
    drop(exported.store(tasks()?).build()?);
    assert!(dir.path().read_dir()?.next().is_none());
    dir.close()?;
    Ok(())
}
