#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::{new, prelude::Queryable};
use kor_data::{Manage, Record, transaction};
use kor_data_relational::{Column, Database, Dialect, Error, Session, Value};
use p1_records::{Account, account, accounts};
use p1_staffing::{Agent, AgentId, Ticket, staffing};
use std::sync::mpsc;

type Test = Result<(), Box<dyn std::error::Error>>;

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

struct Observed {
    real: Box<dyn Session>,
    counts: mpsc::Sender<Vec<Value>>,
}

impl Session for Observed {
    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, Error> {
        let rows = self.real.query(sql, params)?;
        if sql.contains("COUNT(") {
            assert!(sql.contains(r#"AND "__kor_scope_account" = "#));
            assert!(sql.contains(r#"AND "assignee" = "#));
            self.counts.send(params.to_vec()).unwrap();
        }
        Ok(rows)
    }

    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, Error> {
        self.real.execute(sql, params)
    }

    fn columns(&mut self, table: &str) -> Result<Vec<Column>, Error> {
        self.real.columns(table)
    }

    fn unique_keys(&mut self, table: &str) -> Result<Vec<Vec<String>>, Error> {
        self.real.unique_keys(table)
    }
}

async fn contract(db: Database) -> Test {
    let (send, counts) = mpsc::channel();
    let db = db.wrap_sessions(move |real| Observed {
        real,
        counts: send.clone(),
    });
    let roster = db
        .named_table::<Agent>("dependency_agents")?
        .related(db.named_table::<Ticket>("dependency_tickets")?, staffing()?)?;
    let (agents, tickets) = roster.into_tables();
    let agents = std::sync::Arc::new(agents);
    let tickets = std::sync::Arc::new(tickets);
    let app = accounts::<Agent>()
        .with(account::<Ticket>())
        .store_shared(agents.clone())
        .store_shared(tickets.clone())
        .build()?;
    app.scope(agents.ensure_related(&tickets)).await??;
    let account = Account("desk");
    let one_count = |owner: AgentId| {
        let key = match db.dialect() {
            Dialect::Postgres => Value::Uuid(owner.0.as_u128()),
            Dialect::SqliteHeadless => Value::Bytes(owner.0.to_bytes().into()),
            _ => unreachable!(),
        };
        assert_eq!(
            counts.try_iter().collect::<Vec<_>>(),
            [vec![Value::Bytes(account.0.as_bytes().to_vec()), key]]
        );
    };
    app.scope(async {
        let agent = |name: &str| {
            new!(Agent {
                name: name.into(),
                capacity: 2
            })
        };
        let sam = agent("Sam").save().await?.id;
        let mut jo = agent("Jo").save().await?;
        let mut ticket = new!(Ticket {
            subject: "Question".into(),
            assigned: false,
            assignee: Some(sam),
            reporter: None
        })
        .save()
        .await?;
        counts.try_iter().for_each(drop);

        ticket.assigned = true;
        ticket.save().await?;
        one_count(sam);
        ticket.reporter = Some(jo.id);
        ticket.save().await?;
        assert!(counts.try_recv().is_err());

        ticket.assignee = Some(jo.id);
        ticket.save().await?;
        one_count(jo.id);
        jo.name = "Joanne".into();
        jo.save().await?;
        assert!(counts.try_recv().is_err());

        jo.capacity = 1;
        jo.save().await?;
        one_count(jo.id);

        ticket.reporter = Some(sam);
        jo.name = "Jo".into();
        transaction(async {
            ticket.save().await?;
            jo.save().await?;
            Ok(())
        })
        .await?;
        assert!(
            counts.try_recv().is_err(),
            "reporter edit counted assignments"
        );

        ticket.assignee = Some(sam);
        transaction(async {
            jo.save().await?;
            ticket.save().await?;
            Ok(())
        })
        .await?;
        one_count(sam);
        // Both changes affect Jo. Check her final count once.
        ticket.assignee = Some(jo.id);
        jo.capacity = 2;
        transaction(async {
            ticket.save().await?;
            jo.save().await?;
            Ok(())
        })
        .await?;
        one_count(jo.id);

        // Each agent is full. Neither half of a swap would work alone.
        let mut other = ticket.duplicate();
        other.id = p1_domain::TicketId::fresh();
        other.assignee = Some(sam);
        let mut other = other.save().await?;
        let mut member = Agent::get(sam).require().await?;
        member.capacity = 1;
        jo.capacity = 1;
        transaction(async {
            member.save().await?;
            jo.save().await?;
            Ok(())
        })
        .await?;
        counts.try_iter().for_each(drop);
        std::mem::swap(&mut ticket.assignee, &mut other.assignee);
        transaction(async {
            ticket.save().await?;
            other.save().await?;
            Ok(())
        })
        .await?;
        assert_eq!(
            counts.try_iter().count(),
            2,
            "collapsed different assignees"
        );
        assert_eq!(Ticket::get(ticket.id).require().await?.assignee, Some(sam));
        assert_eq!(Ticket::get(other.id).require().await?.assignee, Some(jo.id));

        member.capacity = 2;
        jo.capacity = 0;
        let result = transaction(async {
            member.save().await?;
            jo.save().await?;
            Ok(())
        })
        .await;
        assert!(
            matches!(result, Err(kor_data::Error::Rejected(codes)) if codes == ["over_limit"]),
            "only checked the first parent"
        );
        assert_eq!(Agent::get(member.id).require().await?.capacity, 1);
        Test::Ok(())
    })
    .with(account)
    .await?
}
