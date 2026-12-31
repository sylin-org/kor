#![forbid(unsafe_code)]
use kor::{App, CompositionError, Module, ScopeError, ScopeKey, ScopeKeys, scope_keys};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

struct Feed;
struct Room(&'static str);
struct Sender(&'static str);

#[test]
fn peers_share_one_definition_and_only_read_values_on_demand() {
    let reads = Arc::new(AtomicUsize::new(0));
    let counted = reads.clone();
    let feed = ScopeKey::<Feed>::new("room", move |r: &Room| {
        counted.fetch_add(1, Ordering::SeqCst);
        r.0.into()
    });
    let host = App::builder()
        .use_scope_keys::<Feed>()
        .with(ScopeKey::<Feed>::new("sender", |s: &Sender| s.0.into()))
        .with(
            Module::new()
                .with(feed)
                .local(ScopeKey::<Feed>::new("hidden", |_: &()| unreachable!())),
        )
        .use_scope_keys::<Feed>()
        .context(Room("news"))
        .context(Sender("Jo"))
        .build()
        .unwrap();
    let keys = host
        .run(|binding: &Arc<ScopeKeys<Feed>>| {
            let active = scope_keys::<Feed>().unwrap();
            assert!(Arc::ptr_eq(binding, &active));
            active
        })
        .unwrap();
    assert_eq!(keys.names().collect::<Vec<_>>(), ["room", "sender"]);
    assert_eq!(reads.load(Ordering::SeqCst), 0);
    assert_eq!(keys.current(), Err(ScopeError::Outside));
    host.run(|| {
        let address = scope_keys::<Feed>().unwrap().current().unwrap();
        assert_eq!(address, [("room", "news".into()), ("sender", "Jo".into())]);
    })
    .unwrap();
    assert_eq!(reads.load(Ordering::SeqCst), 1);
}

#[test]
fn empty_declarations_require_an_installed_consumer() {
    let plain = App::builder().build().unwrap();
    plain
        .run(|| assert!(scope_keys::<Feed>().is_err()))
        .unwrap();
    let participating = App::builder().use_scope_keys::<Feed>().build().unwrap();
    participating
        .run(|| assert!(scope_keys::<Feed>().unwrap().current().unwrap().is_empty()))
        .unwrap();
    let invalid = App::builder()
        .use_scope_keys::<Feed>()
        .with(ScopeKey::<Feed>::new("", |_: &Room| unreachable!()))
        .build();
    assert!(matches!(invalid, Err(CompositionError::Assembly { .. })));
}
