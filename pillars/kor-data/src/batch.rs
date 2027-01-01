//! Await a scoped read or compose a write.
use crate::{
    Choice, Error, ReadRows, Record, Records, operation::Choices, provider::Intent, record,
    rows::selected,
};
use futures_lite::{Stream, StreamExt};
use kor::Scope;
use linqr::{BoxFuture, Query};
use std::{future::IntoFuture, pin::Pin, sync::Arc};

/// Compose a whole-record LinqR question before execution.
pub trait WriteQuery<T: Record>: Sized {
    fn with(self, choice: impl Into<Choice>) -> ReadMany<T>;
    fn save(self) -> WriteMany<T>;
    fn insert(self) -> WriteMany<T>;
}
impl<T: Record> WriteQuery<T> for Query<Records<T>> {
    fn with(self, choice: impl Into<Choice>) -> ReadMany<T> {
        ReadMany::new(self).with(choice)
    }
    fn save(self) -> WriteMany<T> {
        ReadMany::new(self).save()
    }
    fn insert(self) -> WriteMany<T> {
        ReadMany::new(self).insert()
    }
}
/// Await to collect. Compose a write to pull only as the writer is ready.
#[must_use]
pub struct ReadMany<T: Record> {
    query: Query<Records<T>>,
    choices: Choices,
}
impl<T: Record> ReadMany<T> {
    pub(crate) fn new(query: Query<Records<T>>) -> Self {
        Self {
            query,
            choices: Choices::default(),
        }
    }
    pub fn with(mut self, choice: impl Into<Choice>) -> Self {
        self.choices = self.choices.with(choice);
        self
    }
    pub fn save(self) -> WriteMany<T> {
        WriteMany::new(Input::Read(Box::new(self)), Intent::Replace)
    }
    pub fn insert(self) -> WriteMany<T> {
        WriteMany::new(Input::Read(Box::new(self)), Intent::Create)
    }
}
impl<T: Record> IntoFuture for ReadMany<T> {
    type Output = Result<Vec<T>, Error>;
    type IntoFuture = BoxFuture<'static, Self::Output>;
    fn into_future(self) -> Self::IntoFuture {
        let collect: BoxFuture<'static, Self::Output> = Box::pin(self.query.all());
        Box::pin(async move { self.choices.run(collect).await? })
    }
}

/// An independent producer of complete records. Its caller owns the source.
/// Use a managed query directly to check both endpoints for overlap.
pub struct InputRows<T: Record>(Pin<Box<dyn Stream<Item = Result<T, Error>> + Send>>);

/// Feed complete records from a collection without copying them.
pub fn records<T: Record>(
    items: impl IntoIterator<Item = T, IntoIter: Send + 'static>,
) -> InputRows<T> {
    stream(futures_lite::stream::iter(items.into_iter().map(Ok)))
}

/// Consume a fallible stream in the enclosing scope, independently of the write.
pub fn stream<T: Record>(
    items: impl Stream<Item = Result<T, Error>> + Send + 'static,
) -> InputRows<T> {
    InputRows(Box::pin(items))
}

impl<T: Record> InputRows<T> {
    pub fn save(self) -> WriteMany<T> {
        WriteMany::new(Input::Rows(self), Intent::Replace)
    }
    pub fn insert(self) -> WriteMany<T> {
        WriteMany::new(Input::Rows(self), Intent::Create)
    }
}

enum Input<T: Record> {
    Read(Box<ReadMany<T>>),
    Rows(InputRows<T>),
}

/// A sequence of ordinary writes. Earlier confirmations survive later failures.
#[must_use]
pub struct WriteMany<T: Record> {
    input: Input<T>,
    intent: Intent,
    choices: Choices,
}

/// Only successfully acknowledged writes are counted. The next write may
/// have an unknown outcome. Inspect the reason before attempting a retry.
#[derive(Debug)]
pub struct Interrupted {
    pub confirmed: usize,
    pub reason: Error,
}
impl std::fmt::Display for Interrupted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Stopped after {} confirmed writes. {}",
            self.confirmed, self.reason
        )
    }
}
impl std::error::Error for Interrupted {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.reason)
    }
}

impl<T: Record> WriteMany<T> {
    fn new(input: Input<T>, intent: Intent) -> Self {
        Self {
            input,
            intent,
            choices: Choices::default(),
        }
    }
    pub fn with(mut self, choice: impl Into<Choice>) -> Self {
        self.choices = self.choices.with(choice);
        self
    }
    async fn write(self, confirmed: &mut usize) -> Result<(), Error> {
        let outer = Scope::current().map_err(Error::Scope)?;
        self.choices
            .run(async move {
                let target = selected::<T>()?;
                if target.source.write.is_none() {
                    return Err(Error::ReadOnly);
                }
                let destination = Scope::current().map_err(Error::Scope)?;
                let mut sink = Sink {
                    destination,
                    target,
                    intent: self.intent,
                    confirmed,
                };
                // Enter the shared parent before applying the read's own choices.
                outer
                    .carry(async move {
                        match self.input {
                            Input::Read(read) => sink.copy(*read).await,
                            Input::Rows(mut input) => {
                                while let Some(row) = input.0.next().await {
                                    sink.write(row?).await?;
                                }
                                Ok(())
                            }
                        }
                    })
                    .await
                    .map_err(Error::Scope)?
            })
            .await?
    }
}

struct Sink<'a, T: Record> {
    destination: Scope,
    target: record::Selected<T>,
    intent: Intent,
    confirmed: &'a mut usize,
}
impl<T: Record> Sink<'_, T> {
    async fn copy(&mut self, read: ReadMany<T>) -> Result<(), Error> {
        read.choices
            .run(async move {
                let source = Arc::new(selected::<T>()?);
                distinct(&source, &self.target)?;
                let mut rows = read.query.rows();
                Scope::current()
                    .map_err(Error::Scope)?
                    .carry(async move {
                        while let Some(row) = rows.try_next().await? {
                            self.write(row).await?;
                        }
                        Ok(())
                    })
                    .with(source)
                    .await
                    .map_err(Error::Scope)?
            })
            .await?
    }
    async fn write(&mut self, value: T) -> Result<(), Error> {
        self.destination
            .carry(record::write_checked(
                &value,
                self.intent,
                Some(&self.target),
            ))
            .await
            .map_err(Error::Scope)??;
        *self.confirmed += 1;
        Ok(())
    }
}

fn distinct<T: Record>(from: &record::Selected<T>, to: &record::Selected<T>) -> Result<(), Error> {
    let (Some(a), Some(b)) = (&from.source.database, &to.source.database) else {
        return Err(Error::Incompatible);
    };
    if a.overlaps(b) {
        return Err(Error::Incompatible);
    }
    Ok(())
}

impl<T: Record> IntoFuture for WriteMany<T> {
    type Output = Result<usize, Interrupted>;
    type IntoFuture = BoxFuture<'static, Self::Output>;
    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let mut confirmed = 0;
            match self.write(&mut confirmed).await {
                Ok(()) => Ok(confirmed),
                Err(reason) => Err(Interrupted { confirmed, reason }),
            }
        })
    }
}
