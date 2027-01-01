use super::Observation;
use crate::Error;
use futures_lite::{Stream, stream};
use std::pin::Pin;

/// One pass over a selection. Dropping the cursor stops producer demand.
pub type Cursor = Pin<Box<dyn Stream<Item = Result<Observation, Error>> + Send>>;

/// Adapt a synchronous native cursor without keeping a runtime worker blocked
/// behind a slow consumer. The producer must stop when the callback returns false.
/// A lost worker must never look like a successful end of input.
pub fn cursor(
    scan: impl FnOnce(&mut dyn FnMut(Observation) -> bool) -> Result<(), Error> + Send + 'static,
) -> Result<Cursor, Error> {
    let (send, recv) = async_channel::bounded(1);
    std::thread::Builder::new()
        .name("kor-data-read".into())
        .spawn(move || {
            let result = scan(&mut |row| send.send_blocking(Ok(Some(row))).is_ok());
            let _ = send.send_blocking(result.map(|()| None));
        })
        .map_err(|error| Error::Provider(Box::new(error)))?;
    Ok(Box::pin(stream::unfold(Some(recv), |state| async move {
        let recv = state?;
        match recv.recv().await.unwrap_or(Err(Error::Unavailable)) {
            Ok(Some(row)) => Some((Ok(row), Some(recv))),
            Ok(None) => None,
            Err(error) => Some((Err(error), None)),
        }
    })))
}
