#![forbid(unsafe_code)]
//! Isolated file libraries for the external placement checks.

pub fn scratch() -> std::io::Result<tempfile::TempDir> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target");
    std::fs::create_dir_all(&root)?;
    tempfile::tempdir_in(root)
}
