#![forbid(unsafe_code)]

use command_host::at_startup;
use commands::{Command, Commands, Conflict, Region};
use kor::{App, CompositionError, Lifecycle, Module, RunError, Scope, managed};
use std::error::Error;
use std::sync::mpsc::{self, Sender};

type Test = Result<(), Box<dyn Error>>;

#[test]
fn a_host_can_collect_its_own_literals_before_build() -> Test {
    let empty = App::builder();
    let commands = Commands::collect(empty.values::<Command>())?;
    assert_eq!(commands.verbs().count(), 0);

    for extensions in [
        [indexer::module(), archive::module()],
        [archive::module(), indexer::module()],
    ] {
        let host = App::builder().context(Region("eu")).with_all(extensions);
        let commands = Commands::collect(host.values::<Command>())?;
        let app = host.with(commands).build()?;
        let (key, path) = app.run(|table: &Commands| {
            assert_eq!(table.verbs().collect::<Vec<_>>(), ["key", "path"]);
            (
                (table.get("key").unwrap().run)(42),
                (table.get("path").unwrap().run)(42),
            )
        })?;
        assert_eq!(key?, "eu:record:42");
        assert_eq!(path?, "eu/records/42.json");
    }
    Ok(())
}

#[test]
fn ordinary_collections_require_at_least_one_visible_command() {
    let east = Module::new()
        .local(at_startup())
        .local(indexer::module())
        .local(archive::module());
    let west = Module::new().local(at_startup());
    let host = App::builder()
        .with_named("east", east)
        .unwrap()
        .with_named("west", west)
        .unwrap();
    assert_eq!(host.values::<Command>().count(), 0);
    assert_eq!(
        host.installations()
            .filter(|item| item.value::<Command>().is_some())
            .count(),
        2
    );
    let Err(CompositionError::Requirement { cause, .. }) = host.build() else {
        panic!("the empty west branch cannot use the private commands from the east")
    };
    assert!(matches!(*cause, CompositionError::MissingDependency { .. }));
}

#[test]
fn a_consumer_in_the_same_branch_can_collect_private_commands() -> Test {
    let group = Module::new()
        .with(at_startup())
        .local_named("indexer", indexer::module())?
        .local_named("archive", archive::module())?;
    let mut app = App::builder().with_named("tools", group)?.build()?;
    let inputs = app.of::<Command>().consumers();
    assert_eq!(inputs.len(), 1);
    assert!(inputs[0].all && inputs[0].resolved);
    assert_eq!(inputs[0].providers.len(), 2);
    app.start()?;
    assert_eq!(
        app.run(|table: &Commands| table.verbs().collect::<Vec<_>>())?,
        ["key", "path"]
    );
    Ok(())
}

struct Notify(Sender<()>);
impl Lifecycle for Notify {
    fn installed(&self, _: Scope) {
        self.0.send(()).unwrap();
    }
}

#[test]
fn startup_detects_a_duplicate_after_the_installation_callback() -> Test {
    let (send, installed) = mpsc::channel();
    let duplicate = Command::new("key", archive::path);
    let mut app = App::builder()
        .with(at_startup())
        .with(indexer::module())
        .with(managed(Notify(send)))
        .with(duplicate)
        .build()?;
    installed.try_recv()?;
    let Err(RunError::Acquisition { source, .. }) = app.start() else {
        panic!("duplicate command")
    };
    let conflict = source.downcast_ref::<Conflict>().unwrap();
    assert_eq!(conflict.verb, "key");
    assert_ne!(conflict.first, conflict.second);
    assert_eq!(conflict.second, duplicate.origin);
    Ok(())
}
