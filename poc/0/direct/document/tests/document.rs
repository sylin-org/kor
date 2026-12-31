#![forbid(unsafe_code)]

use std::error::Error;
use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

type Test = Result<(), Box<dyn Error>>;

fn workspace() -> std::io::Result<tempfile::TempDir> {
    let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target");
    fs::create_dir_all(&target)?;
    tempfile::Builder::new()
        .prefix("document-")
        .tempdir_in(target)
}

fn document(dir: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_p0-document"));
    cmd.current_dir(dir)
        .arg("library.sqlite")
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd
}

fn success(result: Output) -> String {
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout).unwrap()
}

#[test]
fn create_reopen_and_reject_a_duplicate_without_replacing_the_original() -> Test {
    println!("SQLite {}", rusqlite::version());
    let temp = workspace()?;
    let dir = temp.path();
    let key = "author's key";
    let bytes = [0, 255, 12, 0, 8, 217];
    fs::write(dir.join("first"), bytes)?;
    fs::write(dir.join("empty"), [])?;
    let create = |title, input| document(dir, &["create", key, title, input]).output();
    assert_eq!(success(create("First draft", "first")?), "1\n");
    let duplicate = create("Replacement", "empty")?;
    assert!(!duplicate.status.success());
    assert!(String::from_utf8(duplicate.stderr)?.contains("already exists"));
    let read = || document(dir, &["read", key, "copy"]).output();
    assert_eq!(success(read()?), "1\tFirst draft\n");
    assert_eq!(fs::read(dir.join("copy"))?, bytes);
    fs::write(dir.join("copy"), b"keep this")?;
    assert!(!read()?.status.success());
    assert_eq!(fs::read(dir.join("copy"))?, b"keep this");
    Ok(())
}

#[test]
fn two_processes_edit_the_same_revision_and_only_one_wins() -> Test {
    let temp = workspace()?;
    let dir = temp.path();
    fs::write(dir.join("original"), [7, 0, 255])?;
    success(document(dir, &["create", "doc", "Draft", "original"]).output()?);
    for name in ["left", "right"] {
        assert_eq!(
            success(document(dir, &["read", "doc", name]).output()?),
            "1\tDraft\n"
        );
    }

    let edit = |title| document(dir, &["rename", "doc", "1", title]).spawn();
    let left = edit("First")?;
    let right = edit("Second")?;
    let mut writes = [
        ("First", left.wait_with_output()?),
        ("Second", right.wait_with_output()?),
    ];
    writes.sort_by_key(|(_, output)| !output.status.success());
    let [(title, winner), (_, loser)] = writes;
    assert_eq!(success(winner), "2\n");
    assert!(!loser.status.success());
    assert!(String::from_utf8(loser.stderr)?.contains("stale or missing"));
    let after = success(document(dir, &["read", "doc", "after"]).output()?);
    assert_eq!(after, format!("2\t{title}\n"));
    assert_eq!(fs::read(dir.join("after"))?, [7, 0, 255]);
    Ok(())
}
