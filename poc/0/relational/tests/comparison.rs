#![forbid(unsafe_code)]
#![cfg(any(feature = "sqlite", feature = "postgres"))]

use futures_executor::block_on;
use kor::{
    App, Scope,
    linqr::{
        entity::ColumnDef,
        guard::{AccessDecision, ColumnUsage, Guard, GuardContributor, Permit},
    },
    prelude::*,
};
use kor_data::{Conflict, Container, Error, Manage, Placement, Record, Store, Stores};
use kor_data_relational::{Column, Database, Error as SqlError, Session, Value};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
};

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

#[entity]
struct Issue {
    id: i64,
    title: String,
    assigned: bool,
    #[protected]
    note: String,
}

fn issue(title: &str) -> Issue {
    Issue {
        id: 1,
        title: title.into(),
        assigned: true,
        note: "Internal".into(),
    }
}

// A guard can check the continued validity of this grant on each use.
// The row rule separately uses a private field to determine membership.
struct Reader;
impl GuardContributor<AtomicBool> for Reader {
    fn check_column(
        &self,
        column: &ColumnDef,
        usage: ColumnUsage,
        live: &AtomicBool,
    ) -> AccessDecision {
        if live.load(SeqCst)
            && matches!(
                (column.path.as_slice(), usage),
                (["id"], ColumnUsage::Filter) | (["title"], ColumnUsage::Project)
            )
        {
            AccessDecision::Permit
        } else {
            AccessDecision::Deny("restricted".into())
        }
    }
}

#[derive(Default)]
struct Activity {
    opened: AtomicUsize,
    live: AtomicBool,
    revoke: AtomicBool,
    move_after_read: AtomicBool,
    away: AtomicBool,
    measured: AtomicBool,
    replies: AtomicUsize,
}

const HOME: Store = Store::named("home");
const AWAY: Store = Store::named("away");
struct Branch(&'static str);

async fn contract(db: Database) -> Test {
    let activity = Arc::new(Activity::default());
    let state = activity.clone();
    let db = db.wrap_sessions(move |real| {
        state.opened.fetch_add(1, SeqCst);
        Observed(real, state.clone())
    });
    let home = Arc::new(db.named_table::<Issue>("comparison_home")?);
    let other = Arc::new(db.named_table::<Issue>("comparison_other")?);
    let place = activity.clone();
    let app = App::builder()
        .stores(
            Stores::new()
                .at(HOME, home.clone())
                .at(AWAY, other.clone())
                .prefer(HOME)
                .place(move |_| {
                    if place.away.load(SeqCst) {
                        Placement::Prefer(AWAY)
                    } else {
                        Placement::Default
                    }
                }),
        )
        .with(Container::<Issue>::discriminator("branch", || {
            Ok(Scope::get::<Branch>()?.0.into())
        }))
        .build()?;
    app.scope(home.ensure()).await??;
    app.scope(other.ensure()).await??;
    app.scope(issue("Another branch").save())
        .with(Branch("west"))
        .await??;
    app.scope(issue("Another store").save())
        .with(Branch("east"))
        .with(AWAY)
        .await??;
    let mut edit = app
        .scope(issue("Original").save())
        .with(Branch("east"))
        .await??;
    let grant = Permit::from(Issue::rule(|i| i.assigned))
        .and(&Guard::new().with(Reader).on(&activity.live));
    activity.live.store(true, SeqCst);

    let another_host = App::builder()
        .store_shared(home.clone())
        .with(Container::<Issue>::discriminator("branch", || {
            Ok(Scope::get::<Branch>()?.0.into())
        }))
        .build()?;
    let compare = || edit.compare(&grant, |i| i.title);
    let before = activity.opened.load(SeqCst);
    assert_eq!(
        edit.compare(&grant, |i| {
            assert!(
                kor::Scope::current().is_ok(),
                "captured outside the caller's scope"
            );
            i.title
        })
        .await?,
        Conflict::Unavailable
    );
    assert_eq!(app.scope(compare()).await??, Conflict::Unavailable);
    assert_eq!(activity.opened.load(SeqCst), before);

    // The caller selects the host, branch and store for each comparison.
    let compared = |current: &str| Conflict::Compared {
        proposed: "Original".to_owned(),
        current: current.to_owned(),
    };
    assert_eq!(
        another_host.scope(compare()).with(Branch("east")).await??,
        compared("Original")
    );
    assert_eq!(
        app.scope(compare()).with(Branch("west")).await??,
        compared("Another branch")
    );
    assert_eq!(
        app.scope(compare())
            .with(Branch("east"))
            .with(AWAY)
            .await??,
        compared("Another store")
    );

    // Once selected, a placement change before dispatch must stop the read.
    let before = activity.opened.load(SeqCst);
    let moved = edit.compare(&grant, |i| {
        activity.away.store(true, SeqCst);
        i.title
    });
    assert_eq!(
        app.scope(moved).with(Branch("east")).await??,
        Conflict::Unavailable
    );
    assert!(activity.away.swap(false, SeqCst));
    assert_eq!(
        activity.opened.load(SeqCst),
        before,
        "comparison opened a different address"
    );

    app.scope(async {
        // The same source chosen for a different reason is still the same address.
        let mut peer = Issue::require(1).await?;
        peer.note = "Only the private text changed".into();
        peer.save().await?;
        let same = HOME.scope(edit.compare(&grant, |i| i.title)).await??;
        assert_eq!(
            same,
            Conflict::Compared {
                proposed: "Original".into(),
                current: "Original".into()
            }
        );
        assert!(!format!("{same:?}").contains("Original"));
        assert_eq!(edit.note, "Internal", "comparison refreshed the edit");
        assert_eq!(Issue::require(1).await?.note, peer.note);

        edit.title = "My edit".into();
        peer.title = "Published".into();
        peer.save().await?;
        let before = activity.opened.load(SeqCst);
        assert_eq!(
            edit.compare(&grant, |i| i.note).await?,
            Conflict::Unavailable
        );
        edit.assigned = false;
        assert_eq!(
            edit.compare(&grant, |i| i.title).await?,
            Conflict::Unavailable,
            "proposal ignored membership"
        );
        assert_eq!(
            activity.opened.load(SeqCst),
            before,
            "an ineligible proposal reached the store"
        );
        edit.assigned = true;
        edit.id = 2;
        assert_eq!(
            edit.compare(&grant, |i| i.title).await?,
            Conflict::Unavailable
        );
        edit.id = 1;
        let before = activity.opened.load(SeqCst);

        let compare = || edit.compare(&grant, |i| i.title);
        let pending = compare();
        assert_eq!(activity.opened.load(SeqCst), before);
        activity.measured.store(true, SeqCst);
        assert_eq!(
            pending.await?,
            Conflict::Compared {
                proposed: "My edit".into(),
                current: "Published".into()
            }
        );
        assert_eq!(activity.opened.load(SeqCst), before + 1);
        assert_eq!(activity.replies.load(SeqCst), 1);

        activity.revoke.store(true, SeqCst);
        assert_eq!(
            compare().await?,
            Conflict::Unavailable,
            "disclosed after revocation"
        );
        assert!(!activity.live.load(SeqCst));
        assert_eq!(compare().await?, Conflict::Unavailable);
        assert_eq!(activity.opened.load(SeqCst), before + 2);
        activity.live.store(true, SeqCst);
        activity.move_after_read.store(true, SeqCst);
        assert_eq!(
            compare().await?,
            Conflict::Unavailable,
            "delivered after a move"
        );
        assert!(activity.away.swap(false, SeqCst));
        assert_eq!(activity.replies.load(SeqCst), 3);
        activity.measured.store(false, SeqCst);

        peer.assigned = false;
        peer.save().await?;
        assert_eq!(
            compare().await?,
            Conflict::Unavailable,
            "current row ignored membership"
        );
        peer.delete().await?;
        assert_eq!(compare().await?, Conflict::Unavailable);
        issue("Replacement").save().await?;
        assert_eq!(
            compare().await?,
            Conflict::Compared {
                proposed: "My edit".into(),
                current: "Replacement".into()
            }
        );
        assert_eq!(edit.title, "My edit");
        assert_eq!(edit.note, "Internal");
        assert_eq!(Issue::require(1).await?.title, "Replacement");
        edit.save().await?;
        assert_eq!(Issue::require(1).await?.title, "My edit");
        Test::Ok(())
    })
    .with(Branch("east"))
    .await??;

    // A genuine failure on the authorized binding is actionable. It must
    // not look like a reader simply lost access to this particular issue.
    db.run(|s| s.execute("DROP TABLE comparison_home", &[]))
        .await?;
    assert!(matches!(
        app.scope(edit.compare(&grant, |i| i.title))
            .with(Branch("east"))
            .await?,
        Err(Error::Provider(_))
    ));
    Ok(())
}

// Inspect the real provider's reply before decoding it. Withdraw the grant
// or change the preferred store only after the database has returned data.
struct Observed(Box<dyn Session>, Arc<Activity>);

impl Session for Observed {
    fn query(&mut self, sql: &str, params: &[Value]) -> Result<Vec<Vec<Value>>, SqlError> {
        let rows = self.0.query(sql, params)?;
        if self.1.measured.load(SeqCst) && sql.contains("comparison_home") {
            assert_eq!(
                rows,
                [vec![Value::Text("Published".into())]],
                "overfetched the current row"
            );
            self.1.replies.fetch_add(1, SeqCst);
            if self.1.revoke.swap(false, SeqCst) {
                self.1.live.store(false, SeqCst);
            }
            if self.1.move_after_read.swap(false, SeqCst) {
                self.1.away.store(true, SeqCst);
            }
        }
        Ok(rows)
    }

    fn execute(&mut self, sql: &str, params: &[Value]) -> Result<u64, SqlError> {
        self.0.execute(sql, params)
    }

    fn columns(&mut self, table: &str) -> Result<Vec<Column>, SqlError> {
        self.0.columns(table)
    }

    fn unique_keys(&mut self, table: &str) -> Result<Vec<Vec<String>>, SqlError> {
        self.0.unique_keys(table)
    }
}
