"""Run a test command against a disposable, authenticated MongoDB replica set."""

import os
import secrets
import subprocess
import sys
import time


# The stock entrypoint creates the account on a private standalone server,
# then starts the replica set. Keep its internal membership key in tmpfs.
START = """
umask 077
openssl rand -hex 48 > /data/configdb/member.key
chown mongodb:mongodb /data/configdb/member.key
exec docker-entrypoint.sh mongod --replSet kor --keyFile /data/configdb/member.key --bind_ip_all
"""

INITIALIZE = """
db.auth(process.env.MONGO_INITDB_ROOT_USERNAME, process.env.MONGO_INITDB_ROOT_PASSWORD);
const hello = db.hello();
if (hello.isreplicaset && !hello.setName) {
    rs.initiate({_id: "kor", members: [{_id: 0, host: "localhost:27017"}]});
}
quit(hello.setName === "kor" && hello.isWritablePrimary ? 0 : 1);
"""


def docker(*args, env=None, check=True):
    return subprocess.run(
        ["docker", *args], env=env, check=check, timeout=20,
        text=True, capture_output=True,
    )


def wait_for_primary(container):
    address = docker("port", container, "27017/tcp").stdout.strip()
    host, _, port = address.partition(":")
    if host != "127.0.0.1" or not port.isdecimal():
        raise SystemExit("Expected one loopback MongoDB port.")
    deadline = time.monotonic() + 60
    while time.monotonic() < deadline:
        ready = docker(
            "exec", container, "mongosh", "--quiet", "--norc",
            "mongodb://127.0.0.1:27017/admin?directConnection=true&serverSelectionTimeoutMS=1500",
            "--eval", INITIALIZE, check=False,
        )
        if ready.returncode == 0:
            return port
        if docker("inspect", "--format", "{{.State.Running}}", container).stdout.strip() != "true":
            raise SystemExit("MongoDB stopped during startup.")
        time.sleep(0.25)
    raise SystemExit("MongoDB did not elect a primary in 60 seconds.")


def run(command):
    name = "kor-mongo-" + secrets.token_hex(16)
    label = "org.sylin.kor.test=" + name
    user = "kor_" + secrets.token_hex(12)
    password = secrets.token_hex(24)
    network = container = None
    try:
        network = docker(
            "network", "create", "--label", label,
            "--opt", "com.docker.network.bridge.enable_icc=false",
            "--opt", "com.docker.network.bridge.enable_ip_masquerade=false", name,
        ).stdout.strip()
        container = docker(
            "create", "--pull=never", "--name", name, "--label", label,
            "--network", network, "--publish", "127.0.0.1::27017", "--log-driver=none",
            "--tmpfs", "/data/db", "--tmpfs", "/data/configdb",
            "--env", "MONGO_INITDB_ROOT_USERNAME", "--env", "MONGO_INITDB_ROOT_PASSWORD",
            "mongo:9.0", "bash", "-ec", START,
            env=dict(os.environ, MONGO_INITDB_ROOT_USERNAME=user, MONGO_INITDB_ROOT_PASSWORD=password),
        ).stdout.strip()
        docker("start", container)
        port = wait_for_primary(container)
        url = (
            f"mongodb://{user}:{password}@127.0.0.1:{port}/"
            "?authSource=admin&directConnection=true&replicaSet=kor"
        )
        return subprocess.run(command, env=dict(os.environ, KOR_TEST_MONGODB=url)).returncode
    finally:
        # Recover exact IDs if the Docker client was interrupted during creation.
        try:
            if not container:
                container = docker(
                    "ps", "--all", "--quiet", "--no-trunc", "--filter", f"label={label}",
                ).stdout.strip()
            if container:
                try:
                    docker("stop", "--timeout", "5", container, check=False)
                finally:
                    docker("rm", "--force", "--volumes", container)
        finally:
            if not network:
                network = docker(
                    "network", "ls", "--quiet", "--no-trunc", "--filter", f"label={label}",
                ).stdout.strip()
            if network:
                docker("network", "rm", network)


if __name__ == "__main__":
    if len(sys.argv) < 2:
        raise SystemExit("Usage: python -B scripts/check_mongodb.py cargo test ...")
    try:
        sys.exit(run(sys.argv[1:]))
    except (subprocess.SubprocessError, OSError) as error:
        raise SystemExit(f"MongoDB test setup or cleanup failed. {error}") from None
