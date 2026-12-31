#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

/// Each race or file-backed check owns one private directory.
pub fn scratch() -> std::io::Result<tempfile::TempDir> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target");
    std::fs::create_dir_all(&root)?;
    tempfile::tempdir_in(root)
}

#[cfg(feature = "sqlite")]
pub fn sqlite(dir: &std::path::Path) -> kor_data_relational::Database {
    kor_data_sqlite::sqlite(dir.join("records.sqlite"))
}

#[cfg(feature = "postgres")]
pub fn postgres() -> kor_data_relational::Database {
    let config = std::env::var("KOR_TEST_POSTGRES")
        .expect("Run the test command under python -B scripts/check_postgres.py");
    kor_data_postgres::postgres(config)
}

/// Handoff checks need an entire managed catalog to themselves. The
/// disposable server and all its databases expire with the test command.
#[cfg(all(feature = "sqlite", feature = "postgres"))]
pub async fn isolated_postgres(
    name: &str,
) -> Result<kor_data_relational::Database, Box<dyn std::error::Error>> {
    assert!(
        !name.is_empty()
            && name.len() <= 50
            && name.bytes().all(|c| c.is_ascii_lowercase() || c == b'_')
    );
    let create = format!("CREATE DATABASE \"{name}\"");
    postgres()
        .run(move |session| session.execute(&create, &[]))
        .await?;
    let config = std::env::var("KOR_TEST_POSTGRES")?;
    Ok(kor_data_postgres::postgres(format!(
        "{config} dbname={name}"
    )))
}
