#![forbid(unsafe_code)]

use kor::AppBuilder;
use std::cell::RefCell;

#[test]
fn discovered_and_embedded_banners_supply_the_same_scope_input()
-> Result<(), Box<dyn std::error::Error>> {
    use kor::{App, Contribution, Scope, assemble, report::Banner};

    struct Count(usize);
    let explicit = App::builder();
    #[cfg(feature = "custom")]
    let explicit = explicit.with(kor::Module::from(studio_kor_console::module()));
    for host in [kor::app!()?, explicit] {
        let app = host
            .with(assemble(|items: &[Contribution<'_, Banner>]| {
                Ok::<_, std::convert::Infallible>(Count(items.len()))
            }))
            .context_from::<Count>()
            .build()?;
        assert_eq!(
            app.run(Scope::get::<Count>)??.0,
            usize::from(cfg!(feature = "custom"))
        );
    }
    Ok(())
}

struct Section<'a> {
    name: &'static str,
    log: &'a RefCell<Vec<(&'static str, &'static str)>>,
}

impl Section<'_> {
    #[cfg(feature = "custom")]
    fn accept(&mut self, _: &studio_kor_console::Console) {
        self.log.borrow_mut().push(("accept", self.name));
    }

    fn install(self, app: AppBuilder) -> AppBuilder {
        self.log.borrow_mut().push(("install", self.name));
        app.with(kor::report::BootSection {
            title: self.name,
            text: self.name.into(),
        })
    }
}

#[test]
fn typed_contributors_are_offered_before_installation() -> Result<(), Box<dyn std::error::Error>> {
    let log = RefCell::new(Vec::new());
    let section = |name| {
        log.borrow_mut().push(("evaluate", name));
        Section { name, log: &log }
    };
    let app = Some("Queue");
    let host =
        kor::app!(using = [section(app.ok_or("missing title")?), section("Dispatch"),])?.build()?;

    let mut expected = vec![("evaluate", "Queue"), ("evaluate", "Dispatch")];
    if cfg!(feature = "custom") {
        expected.extend([("accept", "Queue"), ("accept", "Dispatch")]);
        assert_eq!(host.banner()?, "1 modules, 1 console\nQueue\nDispatch\n");
    }
    expected.extend([("install", "Queue"), ("install", "Dispatch")]);
    assert_eq!(*log.borrow(), expected);
    Ok(())
}

#[test]
fn an_excluded_contributor_needs_no_accept_method() {
    struct Pair<A, B>(A, B);
    impl<A: Send + Sync + 'static, B: Send + Sync + 'static> Pair<A, B> {
        fn install(self, app: AppBuilder) -> AppBuilder {
            app.with(self.0).with(self.1)
        }
    }

    let app = kor::app!(
        without = ["studio-kor-console"],
        using = [Pair::<u8, u16>(1, 2)]
    )
    .unwrap()
    .build()
    .unwrap();
    assert!(app.modules().is_empty());
    assert_eq!(app.run(|a: &u8, b: &u16| (*a, *b)).unwrap(), (1, 2));
}
