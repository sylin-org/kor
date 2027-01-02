"""Count identifier renders and provider opens in a disposable two-adapter host."""

import json
import os
import shutil
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory

from check_prototype import POC, ROOT, copy_inputs
from measure_recipe import peak_bytes


def replace(path, marker, replacement):
    source = path.read_text(encoding="utf-8")
    if source.count(marker) != 1:
        raise AssertionError(f"Expected one {marker!r} in {path}")
    path.write_text(source.replace(marker, replacement), encoding="utf-8")


def instrument(work):
    copy_inputs(work)
    package = work / POC / "databases"
    replace(package / "Cargo.toml", "[dependencies]", """[dependencies]
kor-data-mongodb = { path = "../../../adapters/kor-data-mongodb" }
stats_alloc = "=0.1.10"
""")
    (package / "examples").mkdir(exist_ok=True)
    shutil.copyfile(ROOT / "scripts/layout.rs", package / "examples/layout.rs")
    for name, directory, file, marker in [
        ("RENDERS", "pillars/kor-data", "container.rs", "if base.to_ascii_lowercase()"),
        ("OPENS", "adapters/kor-data-sqlite", "lib.rs", "let db = Connection::open_with_flags"),
        ("OPENS", "adapters/kor-data-mongodb", "lib.rs", "Client::with_uri_str(uri)"),
    ]:
        src = work / directory / "src"
        with (src / "lib.rs").open("a", encoding="utf-8") as lib:
            lib.write(f"\npub static {name}: std::sync::atomic::AtomicUsize = "
                      "std::sync::atomic::AtomicUsize::new(0);\n")
        replace(src / file, marker,
                f"crate::{name}.fetch_add(1, std::sync::atomic::Ordering::Relaxed);\n{marker}")


def run(work):
    instrument(work)
    env = dict(os.environ, CARGO_INCREMENTAL="0", CARGO_PROFILE_DEV_DEBUG="0")
    env.setdefault("CARGO_TARGET_DIR", str(work / "target"))
    output = subprocess.check_output(
        ["cargo", "build", "-p", "p1-databases", "--example", "layout",
         "--message-format=json-render-diagnostics"], cwd=work / POC, env=env, text=True,
    )
    executable, = [entry["executable"] for entry in map(json.loads, output.splitlines())
                   if entry.get("executable") and entry["target"]["name"] == "layout"]
    with subprocess.Popen([executable], cwd=work) as process:
        print(f"peak_bytes={peak_bytes(process)}", flush=True)
        return process.returncode


if __name__ == "__main__":
    if "KOR_TEST_MONGODB" not in os.environ:
        raise SystemExit("Run under python -B scripts/check_mongodb.py")
    target = Path(os.environ.get("KOR_CHECK_ROOT", ROOT / "target")).resolve()
    target.mkdir(exist_ok=True)
    with TemporaryDirectory(prefix="layout-", dir=target) as scratch:
        raise SystemExit(run(Path(scratch)))
