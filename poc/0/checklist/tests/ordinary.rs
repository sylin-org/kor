#![forbid(unsafe_code)]
use futures_executor::block_on;
use kor_data::Database;
use p1_checklist::{add, app, pending};

#[test]
fn get_back_to_work() -> Result<(), Box<dyn std::error::Error>> {
    let dir = p1_relational::scratch()?;
    let path = dir.path().join("checklist.sqlite");
    let open = || Database::new("sqlite", path.to_string_lossy()).create_if_missing();
    let today = app()?.with(open()).build()?;
    block_on(today.scope(add("Order paper")))??;
    drop(today);
    let tomorrow = app()?.with(open()).build()?;
    assert_eq!(block_on(tomorrow.scope(pending()))??, ["Order paper"]);
    Ok(())
}
