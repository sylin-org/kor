#![forbid(unsafe_code)]
#![cfg(feature = "entity")]

use std::task::{Context, Poll, Waker};

use kor::prelude::*;
use kor::{App, RetryIds};

#[entity]
struct Draft {
    title: String,
}

fn now<F: Future>(future: F) -> F::Output {
    let Poll::Ready(result) = std::pin::pin!(future).poll(&mut Context::from_waker(Waker::noop()))
    else {
        panic!("this example has no pending IO");
    };
    result
}

#[test]
fn a_retry_replays_the_prefix_and_only_extends_it_when_needed() {
    let host = App::builder();
    let ids = RetryIds::default();
    let first = now(host.scope(async { DraftId::fresh() }).with(ids.attempt())).unwrap();
    let work = || async {
        let draft = new!(Draft {
            title: "First".into()
        });
        let next = host.scope(async { DraftId::fresh() }).await.unwrap();
        (draft.id, next)
    };
    let pair = now(host.scope(work()).with(ids.attempt())).unwrap();
    assert_eq!(pair.0, first);
    assert_ne!(pair.0, pair.1);
    assert_eq!(pair, now(host.scope(work()).with(ids.attempt())).unwrap());
    assert_ne!(
        pair,
        now(host.scope(work()).with(RetryIds::default().attempt())).unwrap()
    );
    assert_ne!(pair, now(host.scope(work())).unwrap());
    assert_ne!(first, DraftId::fresh());
}

#[test]
fn a_nested_retry_cannot_advance_the_parent_or_another_host() {
    let parent = App::builder();
    let other = App::builder();
    let outer = RetryIds::default();
    let inner = RetryIds::default();
    let run = || async {
        let a = DraftId::fresh();
        let b = parent
            .scope(async { DraftId::fresh() })
            .with(inner.attempt())
            .await
            .unwrap();
        let c = other.scope(async { DraftId::fresh() }).await.unwrap();
        (a, b, c, DraftId::fresh())
    };
    let first = now(parent.scope(run()).with(outer.attempt())).unwrap();
    let second = now(parent.scope(run()).with(outer.attempt())).unwrap();
    assert_eq!((first.0, first.1, first.3), (second.0, second.1, second.3));
    assert_ne!(first.2, second.2);
    assert_ne!(first.0, first.1);
    let adjacent = now(parent
        .scope(async { (DraftId::fresh(), DraftId::fresh()) })
        .with(outer.attempt()))
    .unwrap();
    assert_eq!(adjacent, (first.0, first.3));
}
