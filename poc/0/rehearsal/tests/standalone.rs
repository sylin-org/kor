#![forbid(unsafe_code)]
use futures_executor::block_on;
use kor_data::Database;
use p1_checklist::{add, app, pending};
use p3_rehearsal::{exercise, rehearsals};

#[test]
fn training_never_requires_a_directory() -> Result<(), Box<dyn std::error::Error>> {
    let dir = p1_relational::scratch()?;
    let path = dir.path().join("work.sqlite");
    let file = || Database::new("sqlite", path.to_string_lossy()).create_if_missing();
    let ordinary = app()?.with(file()).build()?;
    let practice = app()?.with(file()).with(rehearsals()).build()?;
    block_on(async {
        ordinary.scope(add("real")).await??;
        practice.scope(add("exercise")).with(exercise(3)).await??;
        assert_eq!(practice.scope(pending()).await??, ["real"]);
        assert_eq!(
            practice.scope(pending()).with(exercise(3)).await??,
            ["exercise"]
        );
        practice.scope(add("another")).with(exercise(4)).await??;
        assert_eq!(
            practice.scope(pending()).with(exercise(4)).await??,
            ["another"]
        );
        drop(practice);
        let reopened = app()?.with(file()).build()?;
        assert_eq!(reopened.scope(pending()).await??, ["real"]);
        Ok(())
    })
}
