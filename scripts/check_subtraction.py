"""Run the same independent program as optional parts of KoR disappear."""

import os
import re
import shutil
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parents[1]
PROGRAM = ROOT / "scripts/subtraction/retained.rs"
MANIFEST = """
[package]
name = "retained"
version = "0.0.0"
edition = "2024"
publish = false

[features]
native = ["kor/launcher"]
discover = ["kor/discovery"]
watch = ["kor/watch"]

[dependencies]
kor = { path = "core/kor", default-features = false }

[lints]
workspace = true
"""


def check(work):
    # Copy just the library inputs. No examples, integration suites or sibling repos.
    for package in ("core/kor", "core/kor-macros"):
        shutil.copytree(ROOT / package / "src", work / package / "src")
        shutil.copyfile(ROOT / package / "Cargo.toml", work / package / "Cargo.toml")
    shutil.copyfile(ROOT / "core/kor/README.md", work / "core/kor/README.md")
    shutil.copyfile(ROOT / "Cargo.lock", work / "Cargo.lock")
    workspace = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    # Path dependencies include the two copied packages. Leave other pillars out.
    workspace = re.sub(r"(?m)^members = \[[^\]]*\]", "", workspace, count=1)
    (work / "Cargo.toml").write_text(workspace + MANIFEST, encoding="utf-8")
    (work / "src").mkdir()
    shutil.copyfile(PROGRAM, work / "src/main.rs")
    src = work / "core/kor/src"

    def cargo(*args, cwd=work):
        return subprocess.run(
            ["cargo", *args], cwd=cwd, check=True, text=True, capture_output=True,
            env=dict(os.environ, CARGO_NET_OFFLINE="true", CARGO_TARGET_DIR=str(work / "target")),
        )

    def packages(*args, cwd=work):
        tree = cargo("tree", "--frozen", "--target", "all", "--prefix", "none", *args, cwd=cwd)
        return {line.split()[0] for line in tree.stdout.splitlines()}

    # A workspace build can unify the renderer's features with those of its host.
    # Select the actual third-party crate independently.
    renderer = ROOT / "core/kor/tests/launch"
    console = ["-p", "studio-kor-console"]
    cargo("test", "--frozen", *console, cwd=renderer)
    graph = packages(*console, cwd=renderer)
    unexpected = graph & {"kor-macros", "toml_edit", "futures-executor", "linqr-stream"}
    if unexpected:
        raise AssertionError(f"Rendering pulled in {unexpected}")
    print("Standalone renderer passed", flush=True)

    # Add only the consumer to the copied lockfile. Freeze all subsequent builds.
    cargo("metadata", "--offline", "--format-version", "1", "--all-features")

    def run(features, expected):
        flags = ["-p", "retained", "--no-default-features"]
        if features:
            flags.extend(["--features", features])
        graph = packages(*flags, "--edges", "normal,build,no-proc-macro")
        if graph != expected:
            raise AssertionError(f"{features} changed runtime packages: {graph ^ expected}")
        discovered = "kor-macros" in packages(*flags)
        if discovered != ("discover" in features or "native" in features):
            raise AssertionError(f"Unexpected discovery graph for {features}")
        result = cargo("run", "--frozen", "--quiet", *flags)
        banner = "retained 0.0.0\n1 module loaded\n  Unnamed module\n" if "native" in features else ""
        if result.stdout or result.stderr != banner:
            raise AssertionError((features, result.stdout, result.stderr))
        print(f"Passed {features or 'explicit'} with {sorted(graph)}", flush=True)

    base = {"retained", "kor", "linqr"}
    live = base | {"linqr-stream", "futures-core", "futures-task", "futures-util", "pin-project-lite"}
    (src / "settings/toml.rs").unlink()
    run("native,watch", live | {"futures-executor", "slab"})
    (src / "report.rs").unlink()
    run("discover,watch", live)
    (src / "launcher.rs").unlink()
    run("watch", live)
    (src / "watch.rs").unlink()
    run("", base)


if __name__ == "__main__":
    target = Path(os.environ.get("KOR_CHECK_ROOT", ROOT / "target")).resolve()
    target.mkdir(exist_ok=True)
    with TemporaryDirectory(prefix="subtraction-", dir=target) as directory:
        try:
            check(Path(directory))
        except subprocess.CalledProcessError as error:
            print(error.stdout, error.stderr)
            raise
