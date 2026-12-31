#![forbid(unsafe_code)]

// Run as an independent application against each smaller copy of KoR.
use kor::{App, Module, Setting};

type Result = std::result::Result<(), Box<dyn std::error::Error>>;

struct Workers(usize);
const WORKERS: Setting<Workers> =
    Setting::parse("workers", Workers(2), |s| s.parse().ok().map(Workers));

fn pool() -> Module {
    Module::new().with(WORKERS.offer())
}

#[cfg(feature = "native")]
kor::main!(with = pool(), async |app| { verify(app) });

#[cfg(not(feature = "native"))]
fn main() -> Result {
    #[cfg(feature = "discover")]
    let host = kor::app!()?;
    #[cfg(not(feature = "discover"))]
    let host = App::builder();
    verify(&host.with(pool()).build()?)
}

fn verify(one_shot: &App) -> Result {
    let batches = |workers: &Workers| 8_usize.div_ceil(workers.0);
    assert_eq!(one_shot.run(batches)?, 4);

    let embedded = App::builder()
        .with_named("intake", pool())?
        .pin(WORKERS, Workers(4))
        .build()?;
    assert_eq!(embedded.run(batches)?, 2);
    assert_eq!(one_shot.run(batches)?, 4);

    #[cfg(feature = "watch")]
    monitor()?;
    Ok(())
}

#[cfg(feature = "watch")]
fn monitor() -> Result {
    use kor::{Phase, Shared, managed};
    use std::net::{Ipv4Addr, TcpListener};
    use std::sync::mpsc;
    use std::task::{Context, Poll, Waker};

    type Inbox = Shared<TcpListener, std::io::Error>;
    let inbox = Inbox::new(|| async { TcpListener::bind((Ipv4Addr::LOCALHOST, 0)) });
    let mut app = App::builder()
        .with(pool())
        .with_named("inbox", managed(inbox))?
        .build()?;
    let (pause, orders) = mpsc::channel();
    let resume = pause.clone();

    let service = app.launch(async |app| -> Result {
        let capacity = app.run(|workers: &Workers| workers.0)?;
        let full = app.watch(|c| c.leases >= capacity);
        full.when(move |c| pause.send(("pause", c.leases)).unwrap())
            .otherwise(move |c| resume.send(("resume", c.leases)).unwrap());
        assert_eq!(
            app.explain().why("inbox")?.provider.phase,
            Some(Phase::Idle)
        );

        for _ in 0..2 {
            let first = app.run(Inbox::lease)?.await?;
            let address = first.local_addr()?;
            let second = app.run(Inbox::lease)?.await?;
            assert_eq!(second.local_addr()?, address);
            // Yield to the host while both workers hold the same listener.
            let mut busy = true;
            std::future::poll_fn(|cx| {
                if std::mem::take(&mut busy) {
                    cx.waker().wake_by_ref();
                    Poll::Pending
                } else {
                    Poll::Ready(())
                }
            })
            .await;
            drop(first);
            assert!(TcpListener::bind(address).is_err());
            drop(second);
            drop(TcpListener::bind(address)?);
        }
        Ok(())
    });

    // The host drives the service one turn at a time.
    {
        let mut service = std::pin::pin!(service);
        let mut cx = Context::from_waker(Waker::noop());
        assert!(service.as_mut().poll(&mut cx).is_pending());
        assert_eq!(orders.try_recv()?, ("pause", 2));
        assert!(service.as_mut().poll(&mut cx).is_pending());
        assert_eq!(orders.try_recv()?, ("resume", 2));
        assert_eq!(orders.try_recv()?, ("pause", 2));
        let Poll::Ready(outcome) = service.poll(&mut cx) else {
            panic!("shutdown did not complete")
        };
        outcome?;
    }
    assert_eq!(orders.try_recv()?, ("resume", 2));
    assert!(matches!(
        orders.try_recv(),
        Err(mpsc::TryRecvError::Disconnected)
    ));
    assert!(app.explain().closed);
    Ok(())
}
