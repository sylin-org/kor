#![forbid(unsafe_code)]

use futures_executor::block_on;
use kor::App;
use kor_data::{Manage, Record};
use kor_data_relational::Error;
use p6_attachments::Attachment;

type Test = Result<(), Box<dyn std::error::Error>>;

#[test]
fn keep_and_replace_attachments_without_a_preview_contributor() -> Test {
    let home = p1_relational::scratch()?;
    block_on(async {
        let db = p1_relational::sqlite(home.path());
        let files = db.table::<Attachment>()?;
        files.ensure().await?;
        assert!(matches!(files.outbox(), Err(Error::Unsupported)));
        let app = App::builder().store(files).build()?;
        app.scope(async {
            let mut log = Attachment::new(1, "log.txt", b"startup");
            log.screenshot = false;
            log.save().await?;
            let mut private = Attachment::new(2, "private.png", b"private");
            private.allowed = false;
            private.save().await?;
            Attachment::new(3, "screen.png", b"first").save().await?;
            let mut file = Attachment::get(3).require().await?;
            let first_image = file.content.clone();
            file.replace(b"second");
            file.save().await?;
            assert_ne!(file.content.version(), first_image.version());
            assert_eq!(&*first_image.open().await?, b"first");
            let pending = Attachment::query(Attachment::awaiting_preview().test())
                .all()
                .await?;
            assert_eq!(pending.len(), 1);
            assert_eq!(pending[0].filename, "screen.png");
            assert_eq!(&*pending[0].content.open().await?, b"second");
            assert!(pending[0].preview.open().await?.is_empty());
            let log = Attachment::get(1).require().await?;
            assert_eq!(&*log.content.open().await?, b"startup");
            Test::Ok(())
        })
        .await?
    })?;
    home.close()?;
    Ok(())
}
