"""Run each P6a media case in its own process. All sizes are bytes."""

import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parents[1]


def build(storage, release):
    command = [
        "cargo", "build", "--frozen", "--manifest-path", "poc/0/Cargo.toml",
        "-p", "p4-assets", "--example", "recipe", "--message-format=json-render-diagnostics",
    ]
    if storage:
        command.extend(["--features", "storage"])
    if release:
        command.append("--release")
    output = subprocess.check_output(command, cwd=ROOT, encoding="utf-8")
    for line in output.splitlines():
        item = json.loads(line)
        if item.get("executable") and item["target"]["name"] == "recipe":
            return item["executable"]
    raise SystemExit("Cargo did not report the recipe executable.")


def peak_bytes(child):
    if sys.platform in ("linux", "darwin"):
        _, status, usage = os.wait4(child.pid, 0)
        child.returncode = os.waitstatus_to_exitcode(status)
        return usage.ru_maxrss * (1024 if sys.platform == "linux" else 1)
    child.wait()
    if os.name == "nt" and hasattr(child, "_handle"):
        import ctypes

        class Counters(ctypes.Structure):
            _fields_ = [
                ("size", ctypes.c_uint32), ("faults", ctypes.c_uint32),
                ("peak", ctypes.c_size_t), ("other", ctypes.c_size_t * 7),
            ]

        stats = Counters()
        stats.size = ctypes.sizeof(stats)
        # The process handle remains valid after exit until Popen releases it.
        if ctypes.windll.kernel32.K32GetProcessMemoryInfo(
            ctypes.c_void_p(int(child._handle)), ctypes.byref(stats), stats.size,
        ):
            return stats.peak
    return "unavailable"


def measure(executable, folder, action, storage):
    with subprocess.Popen([executable, folder, action], stdout=subprocess.PIPE, text=True) as child:
        output = child.stdout.read().strip()
        peak = peak_bytes(child)
        if child.returncode:
            raise subprocess.CalledProcessError(child.returncode, child.args)
    sizes = {key: int(value) for key, value in (part.split("=") for part in output.split())}
    # Estimate complete encoded buffer copies at the explicit Rust boundaries.
    # Vec -> Arc on read and encode. Inline SQLite also copies into a Vec on
    # read and into the SQL parameter on save. Exclude codec and OS internals.
    boundaries = 1 if storage else 2
    copies = (sizes["managed_opens"] + int(sizes["saved"] > 0)) * boundaries
    copied = (sizes["input"] * sizes["managed_opens"] + sizes["saved"]) * boundaries
    source = "supplied" if action == "borrowed" else ("file" if storage else "inline")
    print(f"{source} {action} {output} estimated_png_copies={copies} "
          f"estimated_png_copy_bytes={copied} peak_bytes={peak}", flush=True)


def run(storage, release):
    executable = build(storage, release)
    target = ROOT / "poc/0/target"
    target.mkdir(exist_ok=True)
    with TemporaryDirectory(prefix="recipe-", dir=target) as home:
        subprocess.run([executable, home, "prepare"], check=True)
        if not storage:
            measure(executable, home, "borrowed", storage)
        for action in ("stop", "replace", "keep"):
            measure(executable, home, action, storage)
        subprocess.run([executable, home, "verify"], check=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--storage", action="store_true", help="also reopen from file storage")
    parser.add_argument("--release", action="store_true", help="measure optimized builds")
    args = parser.parse_args()
    run(False, args.release)
    if args.storage:
        run(True, args.release)
