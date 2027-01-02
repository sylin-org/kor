#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::{App, new};
use kor_data::{Error, Manage, Record, transaction};
use kor_data_relational::{Column, Database, Error as SqlError, Session, Value};
use p1_staffing::{Agent, Ticket, staffing};
use std::sync::mpsc::{Sender, channel};
use std::task::{Context, Waker};
use std::time::Duration;

type Test = Result<(), Box<dyn std::error::Error>>;
const WAIT: Duration = Duration::from_secs(20);
const PEOPLE: &str = "adopting_people";
const WORK: &str = "adopting_work";

#[cfg(feature = "sqlite")]
#[test]
fn sqlite() -> Test {
    let dir = p1_relational::scratch()?;
    block_on(contract(p1_relational::sqlite(dir.path())))?;
    dir.close()?;
    Ok(())
}

#[cfg(feature = "postgres")]
#[test]
fn postgres() -> Test {
    block_on(contract(p1_relational::postgres()))
}

async fn contract(db: Database) -> Test {
    let people = || db.named_table::<Agent>(PEOPLE);
    let work = || db.named_table::<Ticket>(WORK);
    people()?.ensure().await?;
    work()?.ensure().await?;
    let parents = App::builder().store(people()?).build()?;
    let children = App::builder().store(work()?).build()?;
    let agent = |name: &str| {
        new!(Agent {
            name: name.into(),
            capacity: 1
        })
    };
    let original = parents.scope(agent("Sam").save()).await??;
    let spare = parents.scope(agent("Jo").save()).await??;
    let assignment = new!(Ticket {
        subject: "Return".into(),
        assigned: true,
        assignee: Some(original.id),
        reporter: None
    });
    let id = assignment.id;
    children.scope(assignment.save()).await??;

    // This application sees only the parent table. Hold its real connection
    // open before BEGIN so the installer can still acquire the SQLite writer.
    let (ready, opened) = channel();
    let old = db.clone().wrap_sessions(move |real| BeforeBegin {
        real,
        ready: ready.clone(),
    });
    let editor = App::builder()
        .store(old.named_table::<Agent>(PEOPLE)?)
        .build()?;
    let mut sam = editor.scope(Agent::get(original.id).require()).await??;
    let mut jo = editor.scope(Agent::get(spare.id).require()).await??;
    sam.capacity = 0;
    jo.capacity = 2;
    let mut pending = Box::pin(editor.scope(transaction(async {
        jo.save().await?;
        sam.save().await?;
        Ok(())
    })));
    assert!(
        pending
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_pending()
    );
    let release = opened.recv_timeout(WAIT)?;
    let pair = people()?.related(work()?, staffing()?)?;
    pair.adopt().await?;
    release.send(())?;
    assert!(
        matches!(pending.await?, Err(Error::Incompatible)),
        "an open parent writer survived adoption"
    );
    assert_eq!((jo.capacity, sam.capacity), (2, 0));
    let stale = parents.scope(original.delete()).await?.unwrap_err();
    assert!(matches!(stale.reason, Error::Incompatible));

    // A current parent-only writer knows about the live child without
    // registering Ticket. Both proposals must have stayed out of the store.
    let (agents, tickets) = pair.into_tables();
    let current = App::builder().store(agents).build()?;
    let mut owner = current.scope(Agent::get(sam.id).require()).await??;
    assert_eq!(owner.capacity, 1);
    assert_eq!(
        current.scope(Agent::get(jo.id).require()).await??.capacity,
        1
    );
    owner.capacity = 0;
    assert!(matches!(
        current.scope(owner.save()).await?.err().unwrap().reason,
        Error::Rejected(codes) if codes == ["over_limit"]
    ));
    owner.capacity = 1;
    let refused = current.scope(owner.delete()).await?.unwrap_err();
    assert!(matches!(refused.reason, Error::Rejected(codes) if codes == ["missing_parent"]));

    let desk = App::builder().store(tickets).build()?;
    let child = desk.scope(Ticket::get(id).require()).await??;
    desk.scope(child.delete()).await??;
    current.scope(refused.proposal.delete()).await??;
    assert!(current.scope(Agent::get(sam.id)).await??.is_none());
    Ok(())
}

struct BeforeBegin {
    real: Box<dyn Session>,
    ready: Sender<Sender<()>>,
}

impl Session for BeforeBegin {
    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, SqlError> {
        if matches!(
            sql,
            "BEGIN IMMEDIATE" | "BEGIN ISOLATION LEVEL SERIALIZABLE"
        ) {
            let (release, wait) = channel();
            self.ready.send(release).unwrap();
            wait.recv_timeout(WAIT).unwrap();
        }
        self.real.execute(sql, params)
    }

    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, SqlError> {
        self.real.query(sql, params)
    }

    fn columns(&mut self, table: &str) -> Result<Vec<Column>, SqlError> {
        self.real.columns(table)
    }

    fn unique_keys(&mut self, table: &str) -> Result<Vec<Vec<String>>, SqlError> {
        self.real.unique_keys(table)
    }
}
