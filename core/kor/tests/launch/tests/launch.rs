#![forbid(unsafe_code)]

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

const SERVICE: &str = env!("CARGO_BIN_EXE_service");
const QUIET: &str = env!("CARGO_BIN_EXE_quiet");
const LOADED: usize = if cfg!(feature = "custom") { 2 } else { 1 };

fn execute(bin: &str, mode: &str, success: bool) -> (String, String) {
    let output = Command::new(bin).arg(mode).output().unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.success(), success, "{stderr}");
    (String::from_utf8(output.stdout).unwrap(), stderr)
}

#[test]
fn the_report_is_replaceable_and_quiet_mode_preserves_work() {
    assert_eq!(
        execute(env!("CARGO_BIN_EXE_finite"), "", true).0,
        "started\nimported\nclosed\n"
    );
    let (work, report) = execute(SERVICE, "section", true);
    assert_eq!(work, format!("started\nrunning {LOADED}\nclosed\n"));
    assert_eq!(execute(QUIET, "section", true), (work, String::new()));
    if cfg!(feature = "custom") {
        assert_eq!(report, "2 modules, 1 console\nImport\n");
    } else {
        assert_eq!(
            report,
            "dispatch 0.1.0\n1 module loaded\n  Dispatch\nOperations\nImport\n"
        );
    }
    assert!(!execute(SERVICE, "", true).1.contains("Import"));
}

#[test]
fn validation_publishes_nothing_and_both_kinds_of_failure_finish_cleanup() {
    let (work, report) = execute(SERVICE, "invalid", false);
    assert!(work.is_empty());
    assert!(!report.contains("loaded") && !report.contains("console"));
    assert!(report.contains("u32"));
    let (work, diagnostic) = execute(SERVICE, "ambiguous", false);
    assert_eq!(work, "closed\n");
    assert!(diagnostic.contains("Banner"));
    assert_eq!(
        execute(QUIET, "ambiguous", true),
        (
            format!("started\nrunning {LOADED}\nclosed\n"),
            String::new()
        )
    );
    assert_eq!(execute(SERVICE, "bad-input", false).0, "closed\n");
    let (work, error) = execute(SERVICE, "failed", false);
    assert_eq!(work, format!("started\nrunning {LOADED}\nclosed\n"));
    assert!(error.contains("interrupted import"));
}

#[test]
fn a_service_stays_alive_until_its_body_receives_a_stop_signal() {
    let mut child = Command::new(SERVICE)
        .arg("stop")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    assert_eq!(lines.next().unwrap().unwrap(), "started");
    assert_eq!(lines.next().unwrap().unwrap(), format!("running {LOADED}"));
    assert!(child.try_wait().unwrap().is_none());
    writeln!(child.stdin.take().unwrap(), "stop").unwrap();
    assert!(child.wait().unwrap().success());
    assert_eq!(lines.next().unwrap().unwrap(), "closed");
    assert!(lines.next().is_none());
}
