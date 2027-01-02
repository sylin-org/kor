#![forbid(unsafe_code)]
#![cfg(feature = "sqlite")]

use futures_executor::block_on;
use kor::{App, AppBuilder};
use kor_data::{AccessError, Error, Manage, Record, Refused};
use p1_domain::{Country, Todo};

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;

async fn add_task(title: &str) -> Result<Todo, Refused<Todo>> {
    p1_records::task(title, false).save().await
}

fn refused(host: AppBuilder) -> Test<Refused<Todo>> {
    let app = host.build()?;
    let refusal = block_on(app.scope(add_task("Print the proof")))?
        .err()
        .unwrap();
    assert_eq!(refusal.proposal.title, "Print the proof");
    let message = refusal.to_string();
    for clue in ["Todo", ".store(table)"] {
        assert!(message.contains(clue), "{message} omits {clue}");
    }
    Ok(refusal)
}

#[test]
fn a_save_checks_the_running_hosts_binding() -> Test {
    let dir = p1_relational::scratch()?;
    let db = p1_relational::sqlite(dir.path());
    let tasks = || db.table::<Todo>();
    for host in [
        App::builder(),
        App::builder().with(add_task),
        App::builder().with(tasks()?),
        App::builder().store(db.table::<Country>()?),
    ] {
        assert!(matches!(
            refused(host)?.reason,
            Error::Access(AccessError::Unmanaged(_))
        ));
    }
    assert!(matches!(
        refused(App::builder().manage::<Todo>())?.reason,
        Error::NoSource
    ));
    let refusal = refused(App::builder().read_from(tasks()?))?;
    assert!(
        matches!(refusal.reason, Error::ReadOnly),
        "lost the read-only reason"
    );
    let id = refusal.proposal.id;
    let writer = App::builder().store(tasks()?).build()?;
    assert!(dir.path().read_dir()?.next().is_none());

    // The binding exists, but the host has yet to provision the file.
    let offline = block_on(writer.scope(refusal.proposal.save()))?
        .err()
        .unwrap();
    assert!(matches!(offline.reason, Error::Unavailable));
    assert!(matches!(
        block_on(writer.scope(Todo::get(id).require()))?,
        Err(Error::Unavailable)
    ));
    assert!(dir.path().read_dir()?.next().is_none());
    block_on(tasks()?.ensure())?;
    assert!(matches!(
        block_on(writer.scope(Todo::get(id).require()))?,
        Err(Error::NotFound)
    ));
    let saved = block_on(writer.scope(offline.proposal.save()))??;
    assert_eq!(saved.id, id);
    let reader = App::builder().read_from(tasks()?).build()?;
    assert_eq!(
        block_on(reader.scope(Todo::get(id).require()))??.title,
        "Print the proof"
    );
    dir.close()?;
    Ok(())
}

#[test]
fn conflicting_sources_still_fail_before_opening_the_store() -> Test {
    let dir = p1_relational::scratch()?;
    let db = p1_relational::sqlite(dir.path());
    let tasks = || db.table::<Todo>();
    let archive = || db.named_table::<Todo>("archive");
    for host in [
        App::builder().store(tasks()?).store(archive()?),
        App::builder().store(archive()?).store(tasks()?),
        App::builder().store(tasks()?).read_from(archive()?),
        App::builder().read_from(archive()?).store(tasks()?),
    ] {
        assert!(host.build().is_err());
    }
    assert!(dir.path().read_dir()?.next().is_none());
    dir.close()?;
    Ok(())
}
