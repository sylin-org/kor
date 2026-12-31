#![forbid(unsafe_code)]
use futures_channel::oneshot;
use std::io::{self, Write};

kor::main!(with = dispatch::module(), async |app| {
    assert!(kor::Scope::current()?.path().is_empty());
    println!("running {}", app.modules().len());
    if dispatch::mode() == "stop" {
        // Only stdin blocks. The executor must handle a wake from another thread.
        io::stdout().flush()?;
        let (tx, rx) = oneshot::channel();
        std::thread::spawn(move || {
            let mut line = String::new();
            let _ = tx.send(io::stdin().read_line(&mut line).map(|_| line));
        });
        assert_eq!(rx.await??.trim(), "stop");
    }
    if dispatch::mode() == "failed" {
        return Err(io::Error::other("interrupted import").into());
    }
    Ok(())
});
