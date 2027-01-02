//! Await a scoped read or compose a write.
use crate::{
    Choice, Error, ReadRows, Record, Records,
    operation::Choices,
    provider::{Group, GroupLimit, Intent},
    record,
    rows::selected,
};
use futures_lite::{Stream, StreamExt};
use kor::Scope;
use linqr::{BoxFuture, Query};
use std::{future::IntoFuture, num::NonZeroUsize, pin::Pin, sync::Arc};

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
    pub fn explain(&self) -> Result<crate::Explanation, Error> {
        self.choices.clone().scope()?.enter(|| self.query.explain())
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

/// One composed write. The destination can group compatible managed inputs.
#[must_use]
pub struct WriteMany<T: Record> {
    input: Input<T>,
    intent: Intent,
    choices: Choices,
}

/// Confirmations cover complete submissions only. Never use the count
/// alone as evidence for deleting particular source records.
#[derive(Debug)]
pub struct Interrupted {
    pub confirmed: usize,
    /// Number of additional inputs whose commit could not be established.
    pub uncertain: usize,
    pub reason: Error,
}
impl std::fmt::Display for Interrupted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Stopped after {} confirmed writes. {} inputs need reconciliation. {}",
            self.confirmed, self.uncertain, self.reason
        )
    }
}
impl std::error::Error for Interrupted {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.reason)
    }
}

fn destination<T: Record>() -> Result<record::Selected<T>, Error> {
    let target = selected::<T>()?;
    if target.source.write.is_none() {
        return Err(Error::ReadOnly);
    }
    Ok(target)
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
    /// Inspect the target without polling the input. For a copy, inspect
    /// the source separately before chaining the write.
    pub fn explain(&self) -> Result<crate::Explanation, Error> {
        self.choices.clone().scope()?.enter(|| {
            let target = destination::<T>()?;
            crate::explain::describe(
                &target.source,
                &target.partition,
                target.supplier,
                crate::Action::Write {
                    intent: self.intent,
                    retained: crate::retains::<T>()?,
                },
            )
        })
    }
    async fn write(self, progress: &mut Progress) -> Result<(), Error> {
        let outer = Scope::current().map_err(Error::Scope)?;
        let target = self.choices.scoped(async move {
            let target = destination::<T>()?;
            let destination = Scope::current().map_err(Error::Scope)?;
            let mut sink = Sink {
                destination,
                target,
                intent: self.intent,
                progress,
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
        })?;
        // Mark the destination once, including any private provider
        // transactions. The producer still inherits the original parent.
        #[cfg(feature = "watch")]
        let target = if Scope::get::<crate::Writes>().is_ok() {
            target.with(crate::outcomes::Submission)
        } else {
            target
        };
        target.await.map_err(Error::Scope)?
    }
}

struct Sink<'a, T: Record> {
    destination: Scope,
    target: record::Selected<T>,
    intent: Intent,
    progress: &'a mut Progress,
}

struct Progress {
    confirmed: usize,
    uncertain: usize,
    #[cfg(feature = "watch")]
    report: crate::outcomes::Report,
}

impl Progress {
    fn acknowledge(&mut self, count: usize, result: Result<(), Error>) -> Result<(), Error> {
        match result {
            Ok(()) => self.confirmed += count,
            Err(Error::UnknownCommit | Error::RollbackFailed { .. }) => self.uncertain = count,
            Err(_) => {}
        }
        #[cfg(feature = "watch")]
        self.report.acknowledged(self.confirmed);
        result
    }
}

impl<T: Record> Sink<'_, T> {
    async fn copy(&mut self, read: ReadMany<T>) -> Result<(), Error> {
        read.choices
            .run(async move {
                let source = Arc::new(selected::<T>()?);
                let group = self.plan(&source)?;
                let mut rows = read.query.rows();
                Scope::current()
                    .map_err(Error::Scope)?
                    .carry(async move {
                        if let Some(group) = group {
                            let mut pending = Vec::new();
                            while let Some(row) = rows.try_next().await? {
                                pending.push(row);
                                if pending.len() == group.size.get() {
                                    self.flush(&group, &pending).await?;
                                    pending.clear();
                                }
                            }
                            if !pending.is_empty() {
                                self.flush(&group, &pending).await?;
                            }
                        } else {
                            while let Some(row) = rows.try_next().await? {
                                self.write(row).await?;
                            }
                        }
                        Ok(())
                    })
                    .with(source)
                    .await
                    .map_err(Error::Scope)?
            })
            .await?
    }

    fn plan(&self, source: &record::Selected<T>) -> Result<Option<Group<T>>, Error> {
        let (Some(from), Some(to)) = (&source.source.database, &self.target.source.database) else {
            return Err(Error::Incompatible);
        };
        if from.overlaps(to) {
            return Err(Error::Incompatible);
        }
        if !from.read_ahead() {
            return Ok(None);
        }
        self.destination.enter(|| {
            let limit = Scope::get::<GroupLimit>().map_or(NonZeroUsize::MAX, |n| n.0);
            if limit == NonZeroUsize::MIN {
                return Ok(None);
            }
            let writer = self.target.source.write.as_ref().ok_or(Error::ReadOnly)?;
            let Some(mut offer) =
                writer
                    .clone()
                    .group(&self.target.partition, self.intent, crate::retains::<T>()?)
            else {
                return Ok(None);
            };
            offer.size = offer.size.min(limit);
            Ok((offer.size.get() > 1).then_some(offer))
        })
    }

    async fn flush(&mut self, group: &Group<T>, values: &[T]) -> Result<(), Error> {
        let target = &self.target;
        let intent = self.intent;
        let result = self
            .destination
            .carry(async {
                // Validate every input in the destination environment. The source
                // cursor still owns its mandatory filters and membership checks.
                let policy = crate::rules::<T>().map_err(Error::Access)?;
                let mut proposals = Vec::with_capacity(values.len());
                for value in values {
                    let (_, proposal) = record::prepare(
                        record::current::<T>()?,
                        value,
                        intent,
                        &policy,
                        Some(target),
                    )?;
                    proposals.push(proposal);
                }
                let writer = target.source.write.as_ref().ok_or(Error::ReadOnly)?;
                target.source.prepare().await?;
                #[cfg(feature = "watch")]
                self.progress.report.pending(values.len());
                if let Some(submit) = &group.submit {
                    return submit(proposals).await;
                }
                let outcome = crate::transaction(async {
                    for proposal in proposals {
                        writer.write(proposal).await?;
                    }
                    Ok(())
                })
                .await?;
                match outcome {
                    crate::Outcome::Committed(()) => Ok(()),
                    crate::Outcome::RolledBack(reason) => Err(Error::RollbackRequested(reason)),
                }
            })
            .await
            .map_err(Error::Scope)?;
        self.progress.acknowledge(values.len(), result)
    }

    async fn write(&mut self, value: T) -> Result<(), Error> {
        let result = self
            .destination
            .carry(record::write_checked(
                &value,
                self.intent,
                Some(&self.target),
                #[cfg(feature = "watch")]
                &mut self.progress.report,
            ))
            .await
            .map_err(Error::Scope)?;
        self.progress.acknowledge(1, result)
    }
}

impl<T: Record> IntoFuture for WriteMany<T> {
    type Output = Result<usize, Interrupted>;
    type IntoFuture = BoxFuture<'static, Self::Output>;
    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let mut progress = Progress {
                confirmed: 0,
                uncertain: 0,
                #[cfg(feature = "watch")]
                report: crate::outcomes::Report::start(crate::WriteUnit::Batch),
            };
            let result = self.write(&mut progress).await;
            #[cfg(feature = "watch")]
            {
                use crate::WriteStatus;
                let status = match &result {
                    Ok(()) => WriteStatus::Succeeded,
                    Err(_) if progress.uncertain != 0 => WriteStatus::Unknown,
                    Err(_) => WriteStatus::Failed,
                };
                progress
                    .report
                    .finish(status, progress.confirmed, progress.uncertain);
            }
            match result {
                Ok(()) => Ok(progress.confirmed),
                Err(reason) => Err(Interrupted {
                    confirmed: progress.confirmed,
                    uncertain: progress.uncertain,
                    reason,
                }),
            }
        })
    }
}
