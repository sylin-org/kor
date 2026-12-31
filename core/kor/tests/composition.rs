#![forbid(unsafe_code)]

use std::ptr;
use std::sync::mpsc::{Sender, channel};

use kor::{App, Installation, LinqSource, Module};

struct Invoicing(String);
struct Taxation;
struct Inventory;

fn accounting(text: &str) -> Module {
    Module::new().with(Invoicing(text.into())).with(Taxation)
}

fn erp(text: &str) -> Module {
    Module::new().with(accounting(text)).with(Inventory)
}

fn invoicing(app: &kor::AppBuilder) -> Installation<'_> {
    app.installations()
        .find(|i| i.value::<Invoicing>().is_some())
        .unwrap()
}

#[test]
fn grouping_changes_the_path_and_preserves_the_scope() {
    let direct = accounting("Invoice");
    let nested = erp("Sales invoice");

    let standalone = App::new().with(direct);
    let suite = App::new().with(nested);
    let a = invoicing(&standalone);
    let b = invoicing(&suite);
    assert_eq!(a.path(), [0, 0]);
    assert_eq!(b.path(), [0, 0, 0]);
    assert!(ptr::eq(a.scope(), &standalone));
    assert!(ptr::eq(b.scope(), &suite));
    assert_eq!(a.value::<Invoicing>().unwrap().0, "Invoice");
    assert_eq!(b.value::<Invoicing>().unwrap().0, "Sales invoice");
    assert!(a.scope().values::<Inventory>().next().is_none());
    assert_eq!(b.scope().values::<Inventory>().count(), 1);
}

#[test]
fn repeated_siblings_have_distinct_paths_and_one_owner() {
    let app = App::new()
        .with(Module::new())
        .with(accounting("Retail"))
        .with(accounting("Wholesale"));
    let moved = Box::new(app);
    let other = App::new().with(accounting("Overseas"));
    let mut found = Vec::new();
    for item in moved.installations() {
        assert!(ptr::eq(item.scope(), &*moved));
        if let Some(invoice) = item.value::<Invoicing>() {
            found.push((item.path().to_vec(), invoice.0.as_str()));
        }
    }
    assert_eq!(found, [(vec![1, 0], "Retail"), (vec![2, 0], "Wholesale")]);
    assert_eq!(
        moved
            .values::<Invoicing>()
            .map(|v| v.0.as_str())
            .collect::<Vec<_>>(),
        ["Retail", "Wholesale"]
    );
    assert_eq!(invoicing(&other).path(), [0, 0]);
}

#[test]
fn constructing_and_calling_another_host_never_redirects_a_borrow() {
    let outer = App::new().with(accounting("Invoice"));
    let current = invoicing(&outer);
    let read_outer = || {
        current
            .scope()
            .values::<Invoicing>()
            .next()
            .unwrap()
            .0
            .as_str()
    };
    assert_eq!(read_outer(), "Invoice");

    let inner = App::new().with(accounting("Sales invoice"));
    assert_eq!(invoicing(&inner).path(), current.path());
    assert_eq!(inner.structure().query(|m| m.depth > 1).count().unwrap(), 2);
    assert_eq!(read_outer(), "Invoice");

    let call_inner = |prefix: &str| {
        let item = invoicing(&inner);
        assert!(ptr::eq(item.scope(), &inner));
        item.value::<Invoicing>()
            .unwrap()
            .0
            .strip_prefix(prefix)
            .ok_or("missing prefix")
    };
    assert_eq!(call_inner("VIP "), Err("missing prefix"));
    assert_eq!(read_outer(), "Invoice");
    assert_eq!(call_inner("Sales "), Ok("invoice"));
    assert_eq!(read_outer(), "Invoice");
}

struct Receipt(&'static str, Sender<&'static str>);

impl Drop for Receipt {
    fn drop(&mut self) {
        self.1.send(self.0).unwrap();
    }
}

#[test]
fn identical_paths_release_once_per_owner_in_either_order() {
    for reverse_build in [false, true] {
        for reverse_drop in [false, true] {
            let (released, log) = channel();
            let build = |name| App::new().with(Module::new().with(Receipt(name, released.clone())));
            let (a, b) = if reverse_build {
                let b = build("B");
                (build("A"), b)
            } else {
                (build("A"), build("B"))
            };
            let (first, last, x, y) = if reverse_drop {
                (b, a, "B", "A")
            } else {
                (a, b, "A", "B")
            };
            assert!(log.try_recv().is_err());
            drop(first);
            assert_eq!(log.try_recv(), Ok(x));
            assert_eq!(last.values::<Receipt>().next().unwrap().0, y);
            let rebuilt = build("fresh");
            assert_eq!(rebuilt.values::<Receipt>().next().unwrap().0, "fresh");
            drop(last);
            drop(rebuilt);
            assert_eq!(log.try_iter().collect::<Vec<_>>(), [y, "fresh"]);
        }
    }
}

#[test]
fn another_thread_can_own_a_host_or_borrow_it_from_its_owner() {
    let app = App::new().with(accounting("Shared"));
    std::thread::scope(|s| {
        let worker = s.spawn(|| invoicing(&app));
        assert!(ptr::eq(worker.join().unwrap().scope(), &app));
    });
    let moved = std::thread::spawn(move || app).join().unwrap();
    assert_eq!(invoicing(&moved).value::<Invoicing>().unwrap().0, "Shared");
}

#[test]
fn the_question_and_the_ownership_tree_agree() -> Result<(), Box<dyn std::error::Error>> {
    let standalone = App::new().with(accounting("Invoice"));
    let suite = App::new().with(erp("Sales invoice"));
    for (app, total, nested) in [(&standalone, 3, 2), (&suite, 5, 4), (&App::new(), 0, 0)] {
        let snapshot = app.structure();
        let live: Vec<_> = app.installations().collect();
        assert_eq!(live.len(), total);
        assert_eq!(snapshot.len(), total);
        for (row, item) in snapshot.iter().zip(&live) {
            assert_eq!(row.path, item.path());
            assert_eq!(row.depth, item.path().len());
            assert!(ptr::eq(item.scope(), app));
        }
        let direct = live.iter().filter(|i| i.path().len() > 1).count();
        assert_eq!(direct, nested);
        assert_eq!(snapshot.query(|m| m.depth > 1).count()?, direct);
    }
    Ok(())
}
