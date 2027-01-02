#![forbid(unsafe_code)]
#![cfg(all(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::{App, prelude::*};
use kor_data::{Error, Manage, Pending, Record, on_enter};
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

// Work is identified within one binding. The same domain keys and
// reactions must survive a handoff of two independent sets of tables.
const EAST: usize = 0;
const WEST: usize = 1;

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

fn roster(db: &Database, site: usize) -> Test<Related<Agent, Ticket>> {
    let tickets = db
        .named_table::<Ticket>(format!("move_tickets_{site}"))?
        .with(on_enter("notify", Ticket::assigned()))?;
    Ok(db
        .named_table::<Agent>(format!("move_agents_{site}"))?
        .related(tickets, staffing()?)?)
}

async fn host(db: &Database, expected: SchemaChange) -> Test<[Host; 2]> {
    Ok([
        open(db, expected, EAST).await?,
        open(db, expected, WEST).await?,
    ])
}

async fn open(db: &Database, expected: SchemaChange, site: usize) -> Test<Host> {
    let customers = db.named_table::<Customer>(format!("move_customers_{site}"))?;
    let roster = roster(db, site)?;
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
    let mut plan = source.handoff_to(destination);
    for site in [EAST, WEST] {
        plan = plan
            .include(source.named_table::<Customer>(format!("move_customers_{site}"))?)?
            .include_related(roster(source, site)?)?;
    }
    Ok(plan)
}

#[test]
fn sqlite_to_postgres_and_back() -> Test {
    let dir = p1_relational::scratch()?;
    block_on(async {
        let source = p1_relational::sqlite(dir.path());
        let server = p1_relational::isolated_postgres("round_trip").await?;
        let destination = kor_data_sqlite::sqlite(dir.path().join("returned.sqlite"));
        let ids = Keys {
            owner: AgentId::fresh(),
            first: TicketId::fresh(),
            second: TicketId::fresh(),
        };
        let initial = host(&source, SchemaChange::Created).await?;
        for site in [EAST, WEST] {
            initial[site].app.scope(seed(ids, site)).await??;
        }
        check(&initial, ids, false).await?;
        let mut original = initial[EAST]
            .app
            .scope(Customer::get(1).require())
            .await??;
        let pending = initial[EAST]
            .app
            .scope(customer(9, "late", Vec::new()).save());

        handoff(&source, &server)?.transfer().await?;
        let refused = pending.await?.err().unwrap();
        assert!(matches!(refused.reason, Error::Incompatible));
        assert!(matches!(
            initial[EAST]
                .app
                .scope(original.save())
                .await?
                .err()
                .unwrap()
                .reason,
            Error::Incompatible
        ));
        let pg = host(&server, SchemaChange::Unchanged).await?;
        check(&pg, ids, false).await?;
        pg[EAST].app.scope(revise(ids)).await??;
        // Repeating a completed transfer cannot overwrite later edits or replay jobs.
        assert!(matches!(
            handoff(&source, &server)?.transfer().await,
            Err(RelationalError::Incompatible)
        ));
        check(&pg, ids, true).await?;

        handoff(&server, &destination)?.transfer().await?;
        for old in [&initial, &pg] {
            old[EAST]
                .app
                .scope(async {
                    let mut agent = Agent::get(ids.owner).require().await?;
                    agent.capacity = 3;
                    assert!(matches!(
                        agent.save().await.err().unwrap().reason,
                        Error::Incompatible
                    ));
                    let mut ticket = Ticket::get(ids.first).require().await?;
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
                .await??;
        }
        let returned = host(&destination, SchemaChange::Unchanged).await?;
        check(&returned, ids, true).await?;
        // The retired writer stays fenced. An edit from the original reader
        // can be submitted to the new writer in the current scope.
        original.caption = Some("Returned".into());
        returned[EAST].app.scope(original.save()).await??;
        assert_eq!(
            returned[EAST]
                .app
                .scope(Customer::get(1).require())
                .await??
                .caption
                .as_deref(),
            Some("Returned")
        );
        assert!(
            initial[EAST]
                .app
                .scope(Customer::get(1).require())
                .await??
                .caption
                .is_none()
        );
        assert!(
            returned[WEST]
                .app
                .scope(Customer::get(1).require())
                .await??
                .caption
                .is_none()
        );

        // The next notification continues the committed work sequence.
        returned[EAST]
            .app
            .scope(async {
                let mut ticket = Ticket::get(ids.first).require().await?;
                ticket.assigned = false;
                ticket.save().await?;
                ticket.assigned = true;
                ticket.save().await?;
                Test::Ok(())
            })
            .await??;
        let jobs = returned[EAST].jobs.pending().await?;
        assert_eq!(jobs.len(), 4);
        assert_eq!(returned[WEST].jobs.pending().await?.len(), 1);
        assert!(jobs.contains(&Pending {
            name: "notify".into(),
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

async fn seed(ids: Keys, site: usize) -> Test {
    customer(2, "z@example.org", vec![0, 255, site as u8])
        .save()
        .await?;
    customer(1, "a@example.org", Vec::new()).save().await?;
    Agent {
        id: ids.owner,
        name: if site == EAST { "Léa" } else { "李" }.into(),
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
    let mut file = Customer::get(2).require().await?;
    file.attachment = vec![255, 0, 128, 1];
    file.caption = Some(String::new());
    file.save().await?;

    let mut second = Ticket::get(ids.second).require().await?;
    second.assignee = Some(ids.owner);
    second.assigned = true;
    assert!(matches!(
        second.save().await.err().unwrap().reason,
        Error::Rejected(_)
    ));
    let mut agent = Agent::get(ids.owner).require().await?;
    agent.capacity = 2;
    agent.save().await?;
    second.save().await?;

    let mut first = Ticket::get(ids.first).require().await?;
    first.assigned = false;
    first.save().await?;
    first.subject = "Alpha".into();
    first.assigned = true;
    first.save().await?;
    Ok(())
}

// Expected values are independent of the source's database reads.
async fn check(hosts: &[Host; 2], ids: Keys, revised: bool) -> Test {
    for (site, host) in hosts.iter().enumerate() {
        let mut expected = Vec::new();
        let edited = revised && site == EAST;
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
                    assert_eq!(z.attachment, [0, 255, site as u8]);
                    assert!(z.caption.is_none());
                }

                let agents = Agent::records().all().await?;
                let [owner] = agents.as_slice() else {
                    panic!("expected one owner")
                };
                assert_eq!(owner.id, ids.owner);
                assert_eq!(owner.name, if site == EAST { "Léa" } else { "李" });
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
            .await??;

        let notify = |key, revision| Pending {
            name: "notify".into(),
            key,
            revision,
        };
        expected.push(notify(ids.first, 2));
        if edited {
            expected.push(notify(ids.second, 2));
            expected.push(notify(ids.first, 5));
        }
        expected.sort_by_key(|job| (job.revision, job.key));
        assert_eq!(host.jobs.pending().await?, expected);
    }
    Ok(())
}
