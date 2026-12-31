#![forbid(unsafe_code)]
#![cfg(feature = "watch")]

use std::pin::Pin;
use std::sync::{Arc, mpsc};
use std::task::{Context, Poll, Waker};

use kor::watch::Change::Entered;
use kor::{App, Scope, ScopeError, Source};

#[derive(linqr::Queryable, Clone, PartialEq)]
struct Job {
    id: i32,
    queued: bool,
}

struct Audience(&'static str);

fn poll<F: Future>(future: Pin<&mut F>) -> Poll<F::Output> {
    future.poll(&mut Context::from_waker(Waker::noop()))
}

#[test]
fn operation_reactions_end_on_return_drop_or_deadline_while_the_host_keeps_listening()
-> Result<(), Box<dyn std::error::Error>> {
    let app = App::builder().context(Audience("host")).build()?;
    let jobs = Source::ordered(|job: &Job| job.id, 0, vec![]);
    let queued = jobs.watch(|job| job.queued);
    let commit = |revision, queued| jobs.commit(revision, vec![Job { id: 7, queued }]);
    let (send, changes) = mpsc::channel();
    let observed = || {
        let mut result = changes.try_iter().collect::<Vec<_>>();
        result.sort_unstable();
        result
    };
    let report = |action: &'static str| {
        let send = send.clone();
        move |job: &Job| {
            assert!(job.queued);
            send.send((Scope::get::<Audience>().unwrap().0, action))
                .unwrap();
        }
    };
    app.react(|| {
        queued.when(report("add")).otherwise(report("remove"));
    })?;

    // The request ends when its reader closes. A shorter operation must also
    // stop if its independent deadline signal resolves first.
    let reader = queued.on(Entered, |_| {})?;
    let deadline = Arc::new(queued.on(Entered, |_| {})?);
    let work = || async {
        queued.when(report("add")).otherwise(report("remove"));
        reader.finished().await
    };
    let mut request = Box::pin(app.scope(work()).with(Audience("request")));
    let mut abandoned = Box::pin(app.scope(work()).with(Audience("abandoned")));
    let signal = deadline.clone();
    let mut limited = Box::pin(
        app.scope(work())
            .with(Audience("limited"))
            .until(async move {
                signal.finished().await.unwrap();
            }),
    );
    std::thread::scope(|threads| {
        threads
            .spawn(|| assert!(poll(request.as_mut()).is_pending()))
            .join()
            .unwrap();
    });
    assert!(poll(abandoned.as_mut()).is_pending());
    assert!(poll(limited.as_mut()).is_pending());
    commit(1, true)?;
    assert_eq!(
        observed(),
        [
            ("abandoned", "add"),
            ("host", "add"),
            ("limited", "add"),
            ("request", "add")
        ]
    );

    drop(abandoned);
    deadline.stop();
    assert_eq!(
        poll(limited.as_mut()),
        Poll::Ready(Err(ScopeError::Deadline))
    );
    commit(2, false)?;
    assert_eq!(observed(), [("host", "remove"), ("request", "remove")]);

    reader.stop();
    assert_eq!(poll(request.as_mut()), Poll::Ready(Ok(Ok(()))));
    // The completed futures still exist. Their reactions must already be gone.
    commit(3, true)?;
    assert_eq!(observed(), [("host", "add")]);
    assert!(Scope::current().is_err());
    Ok(())
}
