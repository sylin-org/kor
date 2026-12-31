#![forbid(unsafe_code)]

use commands::{Command, Commands, Conflict};
use kor::{App, CompositionError, Lifecycle, Module, Scope, managed, provide};
use std::collections::BTreeMap;
use std::error::Error;
use std::sync::mpsc::{self, Sender};

type Test = Result<(), Box<dyn Error>>;
type Menu = (&'static str, Vec<&'static str>);
type Menus = BTreeMap<&'static str, Vec<&'static str>>;

fn branch(name: &'static str) -> Result<Module, CompositionError> {
    Ok(Module::new()
        .local_named("commands", commands::table())?
        .with(provide(move |table: &Commands| -> Menu {
            (name, table.verbs().collect())
        })))
}

#[test]
fn each_branch_publishes_its_own_menu_before_startup() -> Test {
    for reverse in [false, true] {
        let mut extensions = [
            ("indexer", indexer::module()),
            ("archive", archive::module()),
        ];
        if reverse {
            extensions.reverse();
        }
        let mut east = branch("east")?;
        for (name, extension) in extensions {
            east = east.local_named(name, extension)?;
        }
        let mut branches = [("east", east), ("west", branch("west")?)];
        if reverse {
            branches.reverse();
        }
        let mut suite = Module::new();
        for (name, branch) in branches {
            suite = suite.local_named(name, branch)?;
        }
        let suite = suite.with(provide(|menus: Vec<&Menu>| -> Menus {
            menus.into_iter().cloned().collect()
        }));
        let mut app = App::builder()
            .with_named(
                "runtime",
                provide(|| -> Command { panic!("not a declaration") }),
            )?
            .with_named("suite", suite)?
            .require::<Menus>()
            .build()?;
        assert_eq!(
            app.run(Menus::clone)?,
            Menus::from([("east", vec!["key", "path"]), ("west", vec![]),])
        );

        let facts = app.explain();
        for (branch, owners) in [("east", &["indexer", "archive"][..]), ("west", &[])] {
            let table = facts.why(&format!("suite/{branch}/commands"))?;
            let edge = facts
                .edges()
                .iter()
                .find(|e| e.output == table.provider.id)
                .unwrap();
            assert!(edge.optional && edge.all && edge.resolved);
            assert_eq!(edge.providers.len(), owners.len());
            assert_eq!(edge.candidates, edge.providers);
            for owner in owners {
                let source = facts.why(&format!("suite/{branch}/{owner}"))?;
                assert!(
                    edge.providers
                        .iter()
                        .any(|&id| facts.providers()[id].module == source.provider.id)
                );
            }
        }
        app.start()?;
    }
    Ok(())
}

struct Notify(Sender<()>);
impl Lifecycle for Notify {
    fn installed(&self, _: Scope) {
        self.0.send(()).unwrap();
    }
}

#[test]
fn duplicate_placements_report_both_sites_before_installation() {
    let (send, installed) = mpsc::channel();
    let key = Command::new("key", indexer::key);
    let host = App::builder()
        .with(managed(Notify(send.clone())))
        .with(key)
        .with(commands::table())
        .with(key);
    let sites = host
        .installations()
        .filter(|item| item.value::<Command>().is_some())
        .map(|item| item.origin())
        .collect::<Vec<_>>();
    let Err(error) = host.build() else {
        panic!("duplicate placements must fail even when nobody requests the table");
    };
    let conflict = error.source().unwrap().downcast_ref::<Conflict>().unwrap();
    assert_eq!(conflict.verb, "key");
    assert_ne!(conflict.first, conflict.second);
    assert_eq!(sites, [conflict.first, conflict.second]);
    assert_eq!(installed.try_recv(), Err(mpsc::TryRecvError::Empty));
}
