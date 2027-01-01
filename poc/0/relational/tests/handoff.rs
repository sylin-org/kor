#![forbid(unsafe_code)]
#![cfg(all(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Error, Manage, Pending, Record, Tenant, on_enter};
use kor_data_relational::{
    Database, Error as RelationalError, Handoff, Outbox, Related, SchemaChange,
};
use p1_domain::TicketId;
use p1_staffing::{Agent, AgentId, Ticket, staffing};

type Test<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[entity]
struct Customer {
    id: i64,
    #[unique]
    email: String,
    attachment: Vec<u8>,
    caption: Option<String>,
}

const CUSTOMERS: &str = "move_customers";
const EAST: Tenant = Tenant(7);
const WEST: Tenant = Tenant(12);

#[derive(Clone, Copy)]
struct Keys {
    owner: AgentId,
    first: TicketId,
    second: TicketId,
}

struct Host {
    app: App,
    jobs: Outbox<Ticket>,
}

fn roster(db: &Database) -> Test<Related<Agent, Ticket>> {
    let tickets = db
        .named_table::<Ticket>("move_tickets")?
        .with(on_enter("notify", Ticket::assigned()))?;
    Ok(db
        .named_table::<Agent>("move_agents")?
        .related(tickets, staffing()?)?)
}

async fn host(db: &Database, expected: SchemaChange) -> Test<Host> {
    let customers = db.named_table::<Customer>(CUSTOMERS)?;
    let roster = roster(db)?;
    assert_eq!(customers.ensure().await?, expected);
    assert_eq!(roster.ensure().await?, expected);
    assert_eq!(roster.audit().await?, Default::default());
    let (agents, tickets) = roster.into_tables();
    let jobs = tickets.outbox()?;
    let app = App::builder()
        .store(customers)
        .store(agents)
        .store(tickets)
        .build()?;
    Ok(Host { app, jobs })
}

fn handoff(source: &Database, destination: &Database) -> Test<Handoff> {
    Ok(source
        .handoff_to(destination)
        .include(source.named_table::<Customer>(CUSTOMERS)?)?
        .include_related(roster(source)?)?)
}

#[test]
fn sqlite_to_postgres_and_back() -> Test {
    let dir = p1_relational::scratch()?;
    block_on(async {
        let source = p1_relational::sqlite(dir.path()).with_legacy_tenants();
        let server = p1_relational::isolated_postgres("round_trip")
            .await?
            .with_legacy_tenants();
        let destination =
            kor_data_sqlite::sqlite(dir.path().join("returned.sqlite")).with_legacy_tenants();
        let ids = Keys {
            owner: AgentId::fresh(),
            first: TicketId::fresh(),
            second: TicketId::fresh(),
        };
        let initial = host(&source, SchemaChange::Created).await?;
        for tenant in [EAST, WEST] {
            initial.app.scope(seed(ids, tenant)).with(tenant).await??;
        }
        check(&initial, ids, false).await?;
        let mut original = initial.app.scope(Customer::require(1)).with(EAST).await??;
        let pending = initial
            .app
            .scope(customer(9, "late", Vec::new()).save())
            .with(EAST);

        handoff(&source, &server)?.transfer().await?;
        let refused = pending.await?.err().unwrap();
        assert!(matches!(refused.reason, Error::Incompatible));
        assert!(matches!(
            initial
                .app
                .scope(original.save())
                .with(EAST)
                .await?
                .err()
                .unwrap()
                .reason,
            Error::Incompatible
        ));
        let pg = host(&server, SchemaChange::Unchanged).await?;
        check(&pg, ids, false).await?;
        pg.app.scope(revise(ids)).with(EAST).await??;
        // Repeating a completed transfer cannot overwrite later edits or replay jobs.
        assert!(matches!(
            handoff(&source, &server)?.transfer().await,
            Err(RelationalError::Incompatible)
        ));
        check(&pg, ids, true).await?;

        handoff(&server, &destination)?.transfer().await?;
        for old in [&initial, &pg] {
            old.app
                .scope(async {
                    let mut agent = Agent::require(ids.owner).await?;
                    agent.capacity = 3;
                    assert!(matches!(
                        agent.save().await.err().unwrap().reason,
                        Error::Incompatible
                    ));
                    let mut ticket = Ticket::require(ids.first).await?;
                    ticket.assigned = false;
                    assert!(matches!(
                        ticket.save().await.err().unwrap().reason,
                        Error::Incompatible
                    ));
                    let draft = customer(10, "obsolete", vec![0, 1]);
                    let refused = draft.save().await.err().unwrap();
                    assert!(matches!(refused.reason, Error::Incompatible));
                    Test::Ok(())
                })
                .with(EAST)
                .await??;
        }
        let returned = host(&destination, SchemaChange::Unchanged).await?;
        check(&returned, ids, true).await?;
        // The retired writer stays fenced. An edit from the original reader
        // can be submitted to the new writer in the current scope.
        original.caption = Some("Returned".into());
        returned.app.scope(original.save()).with(EAST).await??;
        assert_eq!(
            returned
                .app
                .scope(Customer::require(1))
                .with(EAST)
                .await??
                .caption
                .as_deref(),
            Some("Returned")
        );
        assert!(
            initial
                .app
                .scope(Customer::require(1))
                .with(EAST)
                .await??
                .caption
                .is_none()
        );
        assert!(
            returned
                .app
                .scope(Customer::require(1))
                .with(WEST)
                .await??
                .caption
                .is_none()
        );

        // The next entry starts from PostgreSQL's latest revision.
        returned
            .app
            .scope(async {
                let mut ticket = Ticket::require(ids.first).await?;
                ticket.assigned = false;
                ticket.save().await?;
                ticket.assigned = true;
                ticket.save().await?;
                Test::Ok(())
            })
            .with(EAST)
            .await??;
        let jobs = returned.jobs.pending().await?;
        assert_eq!(jobs.len(), 5);
        assert!(jobs.contains(&Pending {
            name: "notify".into(),
            tenant: EAST,
            key: ids.first,
            revision: 7,
        }));
        Test::Ok(())
    })?;
    dir.close()?;
    Ok(())
}

fn customer(id: i64, email: &str, attachment: Vec<u8>) -> Customer {
    Customer {
        id,
        email: email.into(),
        attachment,
        caption: None,
    }
}

async fn seed(ids: Keys, tenant: Tenant) -> Test {
    customer(2, "z@example.org", vec![0, 255, tenant.0 as u8])
        .save()
        .await?;
    customer(1, "a@example.org", Vec::new()).save().await?;
    Agent {
        id: ids.owner,
        name: if tenant == EAST { "Léa" } else { "李" }.into(),
        capacity: 1,
    }
    .save()
    .await?;
    let mut first = Ticket {
        id: ids.first,
        subject: "Draft".into(),
        assigned: false,
        assignee: Some(ids.owner),
        reporter: None,
    }
    .save()
    .await?;
    first.assigned = true;
    first.save().await?;
    first.subject = "Zulu".into();
    first.save().await?;
    Ticket {
        id: ids.second,
        subject: "Beta".into(),
        assigned: false,
        assignee: None,
        reporter: Some(ids.owner),
    }
    .save()
    .await?;
    Ok(())
}

async fn revise(ids: Keys) -> Test {
    let duplicate = customer(3, "a@example.org", vec![])
        .save()
        .await
        .err()
        .unwrap();
    assert!(matches!(duplicate.reason, Error::Conflict));
    let mut file = Customer::require(2).await?;
    file.attachment = vec![255, 0, 128, 1];
    file.caption = Some(String::new());
    file.save().await?;

    let mut second = Ticket::require(ids.second).await?;
    second.assignee = Some(ids.owner);
    second.assigned = true;
    assert!(matches!(
        second.save().await.err().unwrap().reason,
        Error::Rejected(_)
    ));
    let mut agent = Agent::require(ids.owner).await?;
    agent.capacity = 2;
    agent.save().await?;
    second.save().await?;

    let mut first = Ticket::require(ids.first).await?;
    first.assigned = false;
    first.save().await?;
    first.subject = "Alpha".into();
    first.assigned = true;
    first.save().await?;
    Ok(())
}

// Expected values are independent of the source's database reads.
async fn check(host: &Host, ids: Keys, revised: bool) -> Test {
    let mut expected = Vec::new();
    for tenant in [EAST, WEST] {
        let edited = revised && tenant == EAST;
        host.app
            .scope(async {
                let customers = Customer::records().order_by(|c| c.email).all().await?;
                let [a, z] = customers.as_slice() else {
                    panic!("expected both customers")
                };
                assert_eq!((a.id, a.email.as_str()), (1, "a@example.org"));
                assert!(a.attachment.is_empty() && a.caption.is_none());
                assert_eq!((z.id, z.email.as_str()), (2, "z@example.org"));
                if edited {
                    assert_eq!(z.attachment, [255, 0, 128, 1]);
                    assert_eq!(z.caption.as_deref(), Some(""));
                } else {
                    assert_eq!(z.attachment, [0, 255, tenant.0 as u8]);
                    assert!(z.caption.is_none());
                }

                let agents = Agent::records().all().await?;
                let [owner] = agents.as_slice() else {
                    panic!("expected one owner")
                };
                assert_eq!(owner.id, ids.owner);
                assert_eq!(owner.name, if tenant == EAST { "Léa" } else { "李" });
                assert_eq!(owner.capacity, if edited { 2 } else { 1 });

                let rows = Ticket::records().order_by(|t| t.subject).all().await?;
                let actual: Vec<_> = rows
                    .iter()
                    .map(|t| (t.id, t.subject.as_str(), t.assigned, t.assignee, t.reporter))
                    .collect();
                let parent = Some(ids.owner);
                if edited {
                    assert_eq!(
                        actual,
                        [
                            (ids.first, "Alpha", true, parent, None),
                            (ids.second, "Beta", true, parent, parent),
                        ]
                    );
                } else {
                    assert_eq!(
                        actual,
                        [
                            (ids.second, "Beta", false, None, parent),
                            (ids.first, "Zulu", true, parent, None),
                        ]
                    );
                }
                Test::Ok(())
            })
            .with(tenant)
            .await??;

        let notify = |key, revision| Pending {
            name: "notify".into(),
            tenant,
            key,
            revision,
        };
        expected.push(notify(ids.first, 2));
        if edited {
            expected.push(notify(ids.second, 2));
            expected.push(notify(ids.first, 5));
        }
    }
    expected.sort_by_key(|job| (job.tenant.0, job.revision, job.key));
    assert_eq!(host.jobs.pending().await?, expected);
    Ok(())
}
