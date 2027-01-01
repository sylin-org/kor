//! One caller transaction owns one worker. Native sessions need not be Send.

use std::sync::{Arc, Mutex};

use async_channel::{Receiver, Sender};
use kor_data::{
    Error as Refusal,
    provider::{Participant, enlist},
};
use linqr::BoxFuture;

use crate::{Access, Database, Error, Session, write::Parent};

pub(crate) enum Operation {
    Read,
    Snapshot,
    Write,
    Provision,
}

impl Database {
    pub(crate) async fn managed<R: Send + 'static>(
        &self,
        operation: Operation,
        work: impl FnOnce(&mut dyn Session, &mut Vec<Parent>) -> Result<R, Error> + Send + 'static,
    ) -> Result<R, Refusal> {
        let Some(owner) = enlist(|| Owner::start(self.clone()))? else {
            let alone = move |session: &mut dyn Session| {
                let mut parents = Vec::new();
                let result = work(session, &mut parents)?;
                Parent::check_all(parents, session)?;
                Ok(result)
            };
            return Ok(match operation {
                Operation::Read => self.session(Access::ReadOnly, alone).await?,
                Operation::Snapshot => self.snapshot(alone).await?,
                Operation::Write => self.transaction(alone).await?,
                Operation::Provision => self.provision(alone).await?,
            });
        };
        if !Arc::ptr_eq(&self.open, &owner.db.open) || self.owner != owner.db.owner {
            return Err(Refusal::SplitTransaction);
        }
        // Even a read may precede a write. Reserve the required isolation
        // at BEGIN. Only an explicit first-use provision can create a file.
        let access = match operation {
            Operation::Provision => Access::Provision,
            _ => Access::ReadWrite,
        };
        let (reply, answer) = async_channel::bounded(1);
        let mut pending = owner.admit()?;
        owner.send(Request::Run(Box::new(move |worker| {
            let _ = reply.try_send(worker.apply(access, work));
        })))?;
        // An outstanding future must not keep a cancelled scope's session
        // alive. A submitted operation is acknowledged only on receipt.
        // Dropping it, even just after the worker replied, prevents commit.
        let origin = Arc::downgrade(&owner);
        drop(owner);
        let result = answer
            .recv()
            .await
            .map_err(|_| Refusal::TransactionAborted)?;
        if !origin.upgrade().is_some_and(|owner| owner.is_current())
            || pending.state.lock().unwrap().closed
        {
            return Err(Refusal::TransactionAborted);
        }
        pending.received = true;
        result
    }
}

type Reply = Sender<Result<(), Refusal>>;

enum Request {
    Run(Box<dyn FnOnce(&mut Worker) + Send>),
    Commit(Reply),
    Rollback(Reply),
}

struct Owner {
    db: Database,
    sender: Option<Sender<Request>>,
    state: Arc<Mutex<Admission>>,
}

// A task can have obtained the participant from a carried scope just before
// the body exited. Close admission and check pending work in one step.
#[derive(Default)]
struct Admission {
    pending: usize,
    closed: bool,
}

struct Pending {
    state: Arc<Mutex<Admission>>,
    received: bool,
}

impl Drop for Pending {
    fn drop(&mut self) {
        let mut state = self.state.lock().unwrap();
        state.pending -= 1;
        state.closed |= !self.received;
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        self.state.lock().unwrap().closed = true;
    }
}

impl Owner {
    fn start(db: Database) -> Self {
        let (sender, requests) = async_channel::unbounded();
        let database = db.clone();
        let state = Arc::default();
        let worker = Arc::clone(&state);
        // A transaction waits for arbitrary application code between calls.
        // Do not occupy a shared blocking-pool slot for that entire interval.
        let sender = std::thread::Builder::new()
            .name("kor-sql".into())
            .spawn(move || Worker::serve(database, worker, requests))
            .ok()
            .map(|_| sender);
        Self { db, sender, state }
    }

    fn admit(&self) -> Result<Pending, Refusal> {
        let mut state = self.state.lock().unwrap();
        if state.closed {
            return Err(Refusal::TransactionAborted);
        }
        state.pending += 1;
        Ok(Pending {
            state: self.state.clone(),
            received: false,
        })
    }

    fn send(&self, request: Request) -> Result<(), Refusal> {
        self.sender
            .as_ref()
            .ok_or(Error::Unavailable)?
            .try_send(request)
            .map_err(|_| Refusal::TransactionAborted)
    }
}

impl Participant for Owner {
    fn commit(self: Arc<Self>) -> BoxFuture<'static, Result<(), Refusal>> {
        Box::pin(async move {
            {
                let mut state = self.state.lock().unwrap();
                if std::mem::replace(&mut state.closed, true) || state.pending != 0 {
                    return Err(Refusal::TransactionAborted);
                }
            }
            let (reply, answer) = async_channel::bounded(1);
            self.send(Request::Commit(reply))?;
            answer.recv().await.map_err(|_| Refusal::UnknownCommit)?
        })
    }

    fn rollback(self: Arc<Self>) -> BoxFuture<'static, Result<(), Refusal>> {
        Box::pin(async move {
            self.state.lock().unwrap().closed = true;
            if self.sender.is_none() {
                // The worker never started, so no connection was acquired.
                return Ok(());
            }
            let (reply, answer) = async_channel::bounded(1);
            self.send(Request::Rollback(reply))?;
            answer
                .recv()
                .await
                .map_err(|_| Refusal::TransactionAborted)?
        })
    }
}

struct Worker {
    db: Database,
    state: Arc<Mutex<Admission>>,
    session: Option<Box<dyn Session>>,
    parents: Vec<Parent>,
    viable: bool,
}

impl Worker {
    fn serve(db: Database, state: Arc<Mutex<Admission>>, requests: Receiver<Request>) {
        let mut worker = Self {
            db,
            state,
            session: None,
            parents: Vec::new(),
            viable: true,
        };
        while let Ok(request) = requests.recv_blocking() {
            match request {
                Request::Run(work) => work(&mut worker),
                Request::Commit(reply) => {
                    let result = worker.commit(&reply);
                    let finished = matches!(result, Ok(()) | Err(Refusal::UnknownCommit));
                    let _ = reply.try_send(result);
                    if finished {
                        break;
                    }
                    // For a known failure Data runs the error handler first
                    // and then requests rollback, retaining both outcomes.
                }
                Request::Rollback(reply) => {
                    let _ = reply.try_send(worker.rollback());
                    break;
                }
            }
        }
    }

    fn apply<R>(
        &mut self,
        access: Access,
        work: impl FnOnce(&mut dyn Session, &mut Vec<Parent>) -> Result<R, Error>,
    ) -> Result<R, Refusal> {
        if !self.viable || self.state.lock().unwrap().closed {
            return Err(Refusal::TransactionAborted);
        }
        let session = match &mut self.session {
            Some(session) => session,
            None => {
                let begin = self.db.begin()?;
                let mut session = (self.db.open)(self.db.owner.as_deref(), access)?;
                if self.state.lock().unwrap().closed {
                    return Err(Refusal::TransactionAborted);
                }
                session.execute(begin, &[])?;
                self.session.insert(session)
            }
        };
        self.viable = false;
        session.execute("SAVEPOINT kor_operation", &[])?;
        if self.state.lock().unwrap().closed {
            return Err(Refusal::TransactionAborted);
        }
        let previous = self.parents.len();
        let result = work(session.as_mut(), &mut self.parents);
        let recovered = if result.is_err() {
            self.parents.truncate(previous);
            session.execute("ROLLBACK TO SAVEPOINT kor_operation", &[])
        } else {
            Ok(0)
        };
        let released =
            recovered.and_then(|_| session.execute("RELEASE SAVEPOINT kor_operation", &[]));
        self.viable = released.is_ok();
        // Preserve the original operation error. Catching it is safe only
        // if the native engine also confirmed the savepoint was restored.
        let result = result?;
        released?;
        Ok(result)
    }

    fn commit(&mut self, reply: &Reply) -> Result<(), Refusal> {
        if !std::mem::replace(&mut self.viable, false) {
            return Err(Refusal::TransactionAborted);
        }
        let Some(session) = self.session.as_deref_mut() else {
            return Ok(());
        };
        Parent::check_all(std::mem::take(&mut self.parents), session)?;
        if reply.is_closed() {
            return Err(Refusal::TransactionAborted);
        }
        let outcome = crate::commit(session);
        if matches!(outcome, Ok(()) | Err(Error::UnknownCommit)) {
            self.session.take();
        }
        outcome.map_err(Into::into)
    }

    fn rollback(&mut self) -> Result<(), Refusal> {
        if let Some(mut session) = self.session.take() {
            session
                .rollback()
                .map_err(|error| Refusal::Provider(Box::new(error)))?;
        }
        Ok(())
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        // Includes cancellation, panic and loss of the transaction owner.
        let _ = self.rollback();
    }
}
