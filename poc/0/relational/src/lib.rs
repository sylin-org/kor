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
