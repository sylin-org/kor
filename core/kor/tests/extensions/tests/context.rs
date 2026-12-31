#![forbid(unsafe_code)]

use commands::Region;
use kor::{App, Lifecycle, Module, Scope, ScopeError, managed};
use std::any::type_name;
use std::cell::Cell;
use std::future::{pending, poll_fn};
use std::sync::mpsc::{Sender, channel};
use std::task::{Context, Poll, Waker};

type Test = Result<(), Box<dyn std::error::Error>>;

fn record() -> Result<(String, String), ScopeError> {
    Ok((indexer::key(42)?, archive::path(42)?))
}

#[test]
fn a_nested_installation_and_its_caller_use_their_own_region() -> Test {
    struct Branch(Sender<Scope>);
    impl Lifecycle for Branch {
        fn installed(&self, scope: Scope) {
            self.0.send(scope).unwrap();
        }
    }

    let (send, installed) = channel();
    let branch = Module::new()
        .context(Region("branch"))
        .with(managed(Branch(send)));
    let app = App::builder()
        .context(Region("root"))
        .with(Module::new().with(branch))
        .build()?;
    let scope = installed.try_recv()?;
    app.run(|| -> Test {
        assert_eq!(indexer::key(42)?, "root:record:42");
        assert_eq!(
            scope.enter(record)?,
            ("branch:record:42".into(), "branch/records/42.json".into())
        );
        assert_eq!(archive::path(42)?, "root/records/42.json");
        Ok(())
    })??;
    Ok(())
}

#[test]
fn only_the_request_needs_a_region_and_both_consumers_keep_it_across_suspension() -> Test {
    let app = App::builder()
        .with_named("indexer", indexer::module())?
        .with_named("archive", archive::module())?
        .build()?;
    let west = App::builder().context(Region("west")).build()?;
    // Explanation sees the installations. The two Scope::get calls live inside
    // ordinary Rust. The host declares the precondition on this operation.
    let facts = app.explain();
    facts.why("indexer")?;
    facts.why("archive")?;
    let mut cx = Context::from_waker(Waker::noop());
    let refused = app
        .scope(async { panic!("the body must stay idle") })
        .requiring::<Region>();
    assert_eq!(
        std::pin::pin!(refused).poll(&mut cx),
        Poll::Ready(Err(ScopeError::Missing {
            input: type_name::<Region>()
        }))
    );

    let mut suspended = false;
    let request = app
        .scope(poll_fn(|cx| {
            if std::mem::replace(&mut suspended, true) {
                return Poll::Ready(record());
            }
            assert_eq!(indexer::key(42).unwrap(), "east:record:42");
            cx.waker().wake_by_ref();
            Poll::Pending
        }))
        .requiring::<Region>()
        .with(Region("east"));
    let mut request = std::pin::pin!(request);
    assert!(request.as_mut().poll(&mut cx).is_pending());
    assert_eq!(
        west.run(record)??,
        ("west:record:42".into(), "west/records/42.json".into())
    );
    let Poll::Ready(answer) = request.poll(&mut cx) else {
        panic!("the request should finish after one suspension");
    };
    assert_eq!(
        answer??,
        ("east:record:42".into(), "east/records/42.json".into())
    );
    assert_eq!(archive::path(42), Err(ScopeError::Outside));
    Ok(())
}

#[test]
fn cancellation_uses_the_request_region_then_restores_the_caller() -> Test {
    struct Cleanup<'a>(&'a Cell<Option<String>>);
    impl Drop for Cleanup<'_> {
        fn drop(&mut self) {
            self.0.set(archive::path(42).ok());
        }
    }

    let app = App::builder().context(Region("home")).build()?;
    app.run(|| -> Test {
        let released = Cell::new(None);
        let request = app
            .scope(async {
                let _cleanup = Cleanup(&released);
                assert_eq!(indexer::key(42).unwrap(), "away:record:42");
                pending::<()>().await;
            })
            .with(Region("away"))
            .requiring::<Region>();
        let mut cx = Context::from_waker(Waker::noop());
        let mut request = Box::pin(request);
        assert!(request.as_mut().poll(&mut cx).is_pending());
        assert!(released.take().is_none());
        drop(request);
        assert_eq!(released.take().as_deref(), Some("away/records/42.json"));
        assert_eq!(indexer::key(42)?, "home:record:42");
        Ok(())
    })??;
    Ok(())
}
