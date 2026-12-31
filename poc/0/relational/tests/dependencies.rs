#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::{App, new};
use kor_data::{Manage, Record, Tenant};
use kor_data_relational::{Column, Database, Dialect, Error, Session, Value};
use p1_staffing::{Agent, AgentId, Ticket, staffing};
use std::sync::mpsc;

type Test = Result<(), Box<dyn std::error::Error>>;

#[cfg(feature = "sqlite")]
#[test]
fn sqlite() -> Test {
    let dir = p1_relational::scratch()?;
    block_on(contract(
        p1_relational::sqlite(dir.path()).with_legacy_tenants(),
    ))?;
    dir.close()?;
    Ok(())
}

#[cfg(feature = "postgres")]
#[test]
fn postgres() -> Test {
    block_on(contract(p1_relational::postgres().with_legacy_tenants()))
}

struct Observed {
    real: Box<dyn Session>,
    counts: mpsc::Sender<Vec<Value>>,
}

impl Session for Observed {
    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, Error> {
        let rows = self.real.query(sql, params)?;
        if sql.contains("COUNT(") {
            assert!(sql.contains(r#"AND "__kor_tenant" = "#));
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
    roster.ensure().await?;
    let (agents, tickets) = roster.into_tables();
    let app = App::builder().store(agents).store(tickets).build()?;
    let tenant = Tenant(37);
    let one_count = |owner: AgentId| {
        let key = match db.dialect() {
            Dialect::Postgres => Value::Uuid(owner.0.as_u128()),
            Dialect::SqliteHeadless => Value::Bytes(owner.0.to_bytes().into()),
            _ => unreachable!(),
        };
        assert_eq!(
            counts.try_iter().collect::<Vec<_>>(),
            [vec![Value::I64(tenant.0), key]]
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
        Test::Ok(())
    })
    .with(tenant)
    .await?
}
