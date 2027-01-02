"""Run a test command against one disposable local PostgreSQL 17 instance."""

import os
import secrets
import socket
from pathlib import Path
from tempfile import TemporaryDirectory
import subprocess
import sys
import time


def docker(*args, env=None, check=True):
    return subprocess.run(
        ["docker", *args], env=env, check=check, timeout=20,
        text=True, capture_output=True,
    )


def wait_for_postgres(container):
    # The image's initialization server accepts local Unix sockets only.
    deadline = time.monotonic() + 60
    while time.monotonic() < deadline:
        ready = docker(
            "exec", container, "pg_isready", "-h", "127.0.0.1", "-p", "5432",
            "-U", "postgres", "-d", "postgres", "-t", "1", check=False,
        )
        if ready.returncode == 0:
            address = docker("port", container, "5432/tcp").stdout.strip()
            host, port = address.split(":")
            if host != "127.0.0.1" or not port.isdecimal():
                raise SystemExit("Expected one loopback PostgreSQL port.")
            return port
        if ready.returncode not in (1, 2):
            raise SystemExit("PostgreSQL stopped during startup.")
        time.sleep(0.25)
    raise SystemExit("PostgreSQL did not become ready in 60 seconds.")


def across_restart(command, env, container, port):
    # Restart only this disposable server. A live Rust process keeps the
    # observation, so a different host binding cannot mask a reused stamp.
    root = Path(os.environ.get("KOR_CHECK_ROOT", Path(__file__).resolve().parents[1] / "target")).resolve()
    root.mkdir(exist_ok=True)
    with TemporaryDirectory(prefix="restart-", dir=root) as folder:
        with subprocess.Popen(command, env=dict(env, KOR_TEST_RESTART=folder)) as child:
            request = Path(folder) / "retired"
            while not request.exists():
                if child.poll() is not None:
                    raise SystemExit("Expected the lifetime test to request a restart.")
                time.sleep(0.05)
            docker("restart", "--timeout", "5", container)
            if wait_for_postgres(container) != port:
                raise SystemExit("The restarted server changed its port.")
            (Path(folder) / "ready").touch()
            return child.wait()


def run(command, *, vector=False, restart=False):
    image = "pgvector/pgvector:pg17-trixie" if vector else "postgres:17-alpine"
    name = "kor-postgres-" + secrets.token_hex(16)
    label = "org.sylin.kor.test=" + name
    password = secrets.token_hex(24)
    container = None
    port = ""
    data = ("--tmpfs", "/var/lib/postgresql/data")
    if restart:
        # Docker reassigns dynamic ports and discards tmpfs on restart.
        # Keep a loopback port and an anonymous volume removed with the server.
        with socket.socket() as listener:
            listener.bind(("127.0.0.1", 0))
            port = str(listener.getsockname()[1])
        data = ("--volume", "/var/lib/postgresql/data")
    try:
        container = docker(
            "create", "--pull=never", "--name", name, "--label", label,
            "--log-driver=none", "--publish", f"127.0.0.1:{port}:5432",
            *data, "--env", "POSTGRES_PASSWORD",
            image, env=dict(os.environ, POSTGRES_PASSWORD=password),
        ).stdout.strip()
        docker("start", container)
        port = wait_for_postgres(container)
        connection = f"host=127.0.0.1 port={port} user=postgres dbname=postgres password={password}"
        env = dict(os.environ, KOR_TEST_POSTGRES=connection)
        env.pop("KOR_TEST_RESTART", None)
        if restart:
            return across_restart(command, env, container, port)
        return subprocess.run(command, env=env).returncode
    finally:
        # Recover the exact ID if the client was interrupted during creation.
        if not container:
            container = docker(
                "ps", "--all", "--quiet", "--no-trunc", "--filter", f"label={label}",
            ).stdout.strip()
        if container:
            try:
                docker("stop", "--timeout", "5", container, check=False)
            finally:
                docker("rm", "--force", "--volumes", container)


if __name__ == "__main__":
    command = sys.argv[1:]
    vector = command[:1] == ["--vector"]
    restart = command[:1] == ["--restart"]
    if vector or restart:
        command = command[1:]
    if not command:
        raise SystemExit("Usage: python -B scripts/check_postgres.py [--vector|--restart] cargo test ...")
    try:
        sys.exit(run(command, vector=vector, restart=restart))
    except (subprocess.SubprocessError, OSError) as error:
        raise SystemExit(f"PostgreSQL test setup or cleanup failed. {error}") from None
