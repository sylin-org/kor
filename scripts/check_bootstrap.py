"""Grow a real KoR command by editing only its manifest. Run after cargo fetch."""

import os
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parents[1]
FACADE = (ROOT / "core/kor").as_posix()
ENTRY = b"kor::main!();\n"
SCAN = """
pub struct Document(pub String);
pub struct Counter(pub &'static str);

fn read() -> std::io::Result<Document> {
    let text = std::fs::read_to_string("notes.txt")?;
    println!("read:{}", text.len());
    Ok(Document(text))
}

pub fn module() -> kor::Module {
    kor::Module::new().with(kor::acquire(read)).on_start::<Document>()
}
"""
COUNTER = """
use kor_scan::{Counter, Document};

struct Count;

fn count(doc: &Document) -> Count {
    println!("LABEL:{}", doc.0.METHOD().count());
    Count
}

pub fn module() -> kor::Module {
    kor::Module::new()
        .package(kor::package!())
        .with(Counter("LABEL"))
        .with(kor::provide(count))
        .on_start::<Count>()
}
"""
EMBEDDED = """
use kor_scan::Counter;
use kor::{App, CompositionError};

fn keys(app: &App) -> Vec<String> {
    let mut keys: Vec<_> = app.modules().into_iter().map(|m| m.dependency.unwrap()).collect();
    keys.sort();
    keys
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let full = kor::app!()?.build()?;
    let small = kor::app!(without = ["acme-europe-kor-counter"])?.build()?;
    let chosen = kor::app!()?.select::<Counter>("acme-europe-kor-counter").build()?;
    let explicit = App::builder().with(kor_scan::module()).build()?;
    let kind = |counter: &Counter| counter.0;

    assert_eq!(keys(&full), ["acme-europe-kor-counter", "kor-counter", "kor-scan"]);
    let vendor = full.modules().into_iter()
        .find(|m| m.dependency.as_deref() == Some("acme-europe-kor-counter")).unwrap();
    assert_eq!(vendor.package.as_deref(), Some("acme-counter"));
    assert_eq!(keys(&small), ["kor-counter", "kor-scan"]);
    assert_eq!(explicit.modules().len(), 1);
    assert!(explicit.modules()[0].dependency.is_none());
    assert_eq!(small.run(kind)?, "lines");
    assert_eq!(chosen.run(kind)?, "words");
    assert!(matches!(full.bind(kind), Err(CompositionError::AmbiguousDependency { .. })));
    Ok(())
}
"""


def write(work, path, body):
    file = work / path
    file.parent.mkdir(parents=True, exist_ok=True)
    file.write_bytes(body.encode("utf-8"))


def populate(work):
    write(work, "notes.txt", "a report\nof three lines\nis short\n")
    write(work, "cli/src/main.rs", ENTRY.decode())
    write(work, "cli/src/bin/embedded.rs", EMBEDDED)
    write(work, "cli/src/bin/renamed.rs", EMBEDDED.replace("kor::", "engine::"))
    write(work, "cli/build.rs", 'fn main() { println!("cargo:rerun-if-changed={}", kor_tool::WATCH); }\n')

    def contributor(name, code="", deps=""):
        write(work, f"{name}/src/lib.rs", "#![forbid(unsafe_code)]\n" + code)
        write(work, f"{name}/Cargo.toml", f"""[package]
name = "{name}"
version = "0.1.0"
edition = "2024"
[dependencies]
{deps}
""")

    # No module() symbol. Selecting one of these by accident must fail to compile.
    for helper in ["kor-indirect", "kor-test", "kor-foreign"]:
        contributor(helper)
    contributor("kor-tool", 'pub const WATCH: &str = "build.rs";\n')
    contributor("kor-scan", SCAN, 'kor.workspace = true\nkor-indirect = {path="../kor-indirect"}')
    for name, label, method in [
        ("acme-counter", "words", "split_whitespace"),
        ("kor-extra", "lines", "lines"),
    ]:
        code = COUNTER.replace("LABEL", label).replace("METHOD", method)
        contributor(name, code, "kor.workspace = true\nkor-scan.workspace = true\n[features]\nshort=[]")

    write(work, "Cargo.toml", f"""[workspace]
members = ["cli", "acme-counter", "kor-*"]
resolver = "3"
[workspace.dependencies]
kor = {{path="{FACADE}"}}
kor-scan = {{path="kor-scan"}}
""")


def check(work):
    env = dict(os.environ, CARGO_NET_OFFLINE="true", CARGO_TARGET_DIR=str(work / "target"))
    active, inactive = ("windows", "unix") if sys.platform == "win32" else ("unix", "windows")

    def cargo(*args, reject=()):
        cmd = ["cargo", *args]
        result = subprocess.run(cmd, cwd=work, env=env, capture_output=True, encoding="utf-8")
        if (work / "cli/src/main.rs").read_bytes() != ENTRY:
            raise AssertionError("The application entry point changed")
        if reject:
            if not result.returncode or not all(term in result.stderr for term in reject):
                raise AssertionError(f"Expected a diagnostic containing {reject}\n{result.stderr}")
        elif result.returncode:
            raise RuntimeError(f"{' '.join(cmd)} failed\n{result.stdout}{result.stderr}")
        return sorted(result.stdout.splitlines())

    def manifest(deps="", facade='kor = {workspace=true, features=["launcher"]}'):
        write(work, "cli/Cargo.toml", f"""[package]
name = "cli"
version = "0.1.0"
edition = "2024"
[dependencies]
{facade}
kor-scan.workspace = true
{deps}
[build-dependencies]
kor-tool = {{path="../kor-tool"}}
[dev-dependencies]
kor-test = {{path="../kor-test"}}
[target.'cfg({inactive})'.dependencies]
kor-foreign = {{path="../kor-foreign"}}
""")
        cargo("generate-lockfile", "--offline")

    def run(label, *counts, feature=None, binary="cli"):
        args = ["run", "--frozen", "--quiet", "-p", "cli", "--bin", binary]
        if feature:
            args.extend(["--features", feature])
        actual = cargo(*args)
        expected = sorted(["read:33", *counts]) if binary == "cli" else []
        if actual != expected:
            raise AssertionError(f"{label} expected {expected}, received {actual}")
        print(f"Passed {label}", flush=True)

    manifest()
    run("inherited scanner only")
    add = ["add", "--offline", "-p", "cli", "--path", "acme-counter", "--rename", "kor-counter"]
    cargo(*add)
    run("add a contributor by alias", "words:7")
    cargo("remove", "--offline", "-p", "cli", "kor-counter")
    run("remove it")
    cargo(*add)
    run("restore it", "words:7")

    manifest('manual = {package="kor-extra", path="../kor-extra"}')
    run("plain alias opts out")
    for key in ["mykor-counter", "acme-kor", "korcounter", "acme_kor_counter", "KOR-counter"]:
        manifest(f'{key} = {{package="acme-counter", path="../acme-counter"}}')
        run(f"ignore {key}")

    optional = 'kor-extra = {path="../kor-extra", optional=true}\n'
    manifest(optional)
    run("optional dependency off")
    run("implicit feature on", "lines:3", feature="kor-extra")
    manifest(optional + """[features]
notes = ["reports"]
reports = ["dep:kor-extra"]
compact = ["kor-extra?/short"]
short = ["kor-extra/short"]
""")
    run("grouped feature on", "lines:3", feature="notes")
    run("weak forwarding alone", feature="compact")
    run("strong forwarding", "lines:3", feature="short")
    manifest(f"""[target.'cfg({active})'.dependencies]
kor-extra = {{path="../kor-extra"}}""")
    run("target-specific contributor", "lines:3")
    manifest('[target.wasm32-unknown-unknown.dependencies]\nkor-extra = {path="../kor-extra"}')
    cargo("check", "--frozen", "-p", "cli", "--bin", "cli", reject=("without", "kor-extra"))

    vendor = 'acme-europe-kor-counter = {package="acme-counter", path="../acme-counter"}\n'
    regular = 'kor-counter = {package="kor-extra", path="../kor-extra"}\n'
    for label, deps in [("vendor first", vendor + regular), ("vendor last", regular + vendor)]:
        manifest(deps)
        run(label, "words:7", "lines:3")
        run(f"{label}, independent hosts", binary="embedded")
    manifest(vendor + regular, f'engine = {{package="kor", path="{FACADE}", features=["launcher"]}}')
    run("renamed facade", binary="renamed")

    for key in ["kor-bad", "independent-kor-tools"]:
        manifest(f'{key} = {{package="kor-indirect", path="../kor-indirect"}}')
        cargo("check", "--frozen", "-p", "cli", "--bin", "cli", reject=("module", key.replace("-", "_")))
        print(f"Rejected {key} without a module entry point")


if __name__ == "__main__":
    target = Path(os.environ.get("KOR_CHECK_ROOT", ROOT / "target")).resolve()
    target.mkdir(exist_ok=True)
    with TemporaryDirectory(prefix="bootstrap-", dir=target) as directory:
        workspace = Path(directory)
        populate(workspace)
        check(workspace)
