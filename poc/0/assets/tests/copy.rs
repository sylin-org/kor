#![forbid(unsafe_code)]

use futures_executor::block_on;
use futures_lite::StreamExt;
use kor::{App, Module, prelude::*};
use kor_data::{Blob, Database, Error, Manage, ReadRows, Record, Store, manage};

type Test = Result<(), Box<dyn std::error::Error>>;
const HOME: Store = Store::named("home");
const COLD: Store = Store::named("cold");

#[entity]
struct Letter {
    id: i64,
    body: Blob,
}

#[test]
fn a_stream_cannot_copy_a_foreign_content_reference() -> Test {
    let scratch = p1_relational::scratch()?;
    let native = kor_data_sqlite::module();
    let mut model = manage::<Letter>();
    model.accept(&native);
    let app = model
        .install(
            App::builder()
                .with(Module::from(native))
                .with(kor_data::module()),
        )
        .with(
            Database::new("sqlite", scratch.path().join("home").to_string_lossy())
                .named(HOME)
                .create_if_missing(),
        )
        .with(
            Database::new("sqlite", scratch.path().join("cold").to_string_lossy())
                .named(COLD)
                .create_if_missing(),
        )
        .default_store(HOME)
        .build()?;
    block_on(app.scope(async {
        Letter {
            id: 1,
            body: vec![1, 2, 3].into(),
        }
        .insert()
        .await?;
        let failed = Letter::all().insert().with(COLD).await.unwrap_err();
        assert_eq!(failed.confirmed, 0);
        assert!(matches!(failed.reason, Error::RouteChanged));
        assert!(Letter::all().with(COLD).await?.is_empty());

        let mut rows = Letter::query(|l| l.id == 1).rows();
        let mut letter = rows.try_next().await?.unwrap();
        let original = letter.body.version();
        letter.body = COLD
            .scope(letter.body.copy_for::<Letter>(|l| l.body, None))
            .await??;
        letter.insert().with(COLD).await?;
        let cold = COLD.scope(Letter::require(1)).await??;
        assert_ne!(original, cold.body.version());
        drop(rows);
        let denied = Letter::require(1)
            .await?
            .delete()
            .await
            .expect_err("content deletion is unsupported");
        assert!(matches!(denied.reason, Error::Incompatible));
        app.run(|db: &kor_data::Databases| db.retire(HOME))??;
        std::fs::rename(scratch.path().join("home"), scratch.path().join("offline"))?;
        assert_eq!(&*cold.body.open().await?, &[1, 2, 3]);
        Test::Ok(())
    }))?
}
