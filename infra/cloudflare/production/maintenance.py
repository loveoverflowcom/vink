"""Opt-in, local origin maintenance. The caller holds release.py's host lock."""
from datetime import datetime, timezone
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time

from artifacts import require, sha

STATE = Path("/var/lib/vink-production-release")
GUARD = STATE / "origin-maintenance.json"
RELEASES = Path("/opt/vink-prod/releases")
CURRENT = RELEASES.parent / "current"
ENV = Path("/etc/vink-prod/release.env")
RUNTIME = Path("/etc/vink-prod/runtime")
BACKUPS = Path("/var/backups/vink-prod")
OWNERS = {"vink": ("vink-app", "app"), "vink_identity": ("vink-identity", "identity")}
SERVICES = {"app": ("APP", "web"), "worker": ("WORKER", "worker"), "identity": ("IDENTITY", "identity")}

COMPOSE_FILES = ["services/postgres/compose.yaml", "infra/production/compose.yaml",
                 "infra/production/auth-resend.compose.yaml", "infra/production/auth-google.compose.yaml"]
BASE, RESEND, GOOGLE = COMPOSE_FILES[:2], COMPOSE_FILES[:3], COMPOSE_FILES
GOOGLE_SETTINGS = {"VINK_IDENTITY_GOOGLE_REALM": "prod",
                   "VINK_IDENTITY_GOOGLE_PROXY": "http://vink-google-egress:3128",
                   "VINK_IDENTITY_GOOGLE_CLIENT_SECRET_FILE": "/run/vink-google/client.json"}


def has_notifications(tree):
    manifest = tree / "infra/production/compose.yaml"
    return manifest.is_file() and "  notifications:" in manifest.read_text().splitlines()


def running_services(images):
    return dict(SERVICES, notifications=("NOTIFICATIONS", "notifications")) if "notifications" in images else SERVICES


def durable(path, data):
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as out:
        scratch = Path(out.name)
        try:
            out.write(data)
            out.flush()
            os.fsync(out.fileno())
            os.replace(scratch, path)
            sync_dir(path.parent)
        finally:
            scratch.unlink(missing_ok=True)


def sync_dir(path):
    fd = os.open(path, os.O_RDONLY | os.O_DIRECTORY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


def write_state(path, state, phase, **fields):
    state.update(phase=phase, **fields)
    durable(path, json.dumps(state, sort_keys=True).encode())


def ledger_files(releases, rev, owner):
    files = sorted((releases / rev / "services" / owner / "migrations").glob("*.sql"))
    ledger = {}
    for file in files:
        version = file.name.split("_", 1)[0]
        require(version.isascii() and version.isdecimal() and version not in ledger and file.is_file()
                and not file.is_symlink(), "invalid migration inventory")
        ledger[version] = hashlib.sha384(file.read_bytes()).hexdigest()
    require(ledger, "missing migration inventory")
    return dict(sorted(ledger.items(), key=lambda entry: int(entry[0])))


def matches_ledger(applied, old, new):
    return list(applied.items()) == list(new.items())[:len(applied)] and old.items() <= applied.items()


def readback(command, **kw):
    return subprocess.check_output(command, text=True, **kw).strip()


def boot_fence():
    startup = readback(["systemctl", "show", "--value", "-p", "ExecStartPre", "vink-prod.service"])
    require(f"argv[]=/usr/bin/test ! -e {GUARD} ;" in startup, "install the Vink systemd start fence")
    restart = subprocess.run(["systemctl", "is-enabled", "podman-restart.service"],
                             capture_output=True, text=True, check=False)
    require(restart.stdout.strip() in {"disabled", "masked", "not-found"}, "Podman boot restart must be inactive")
    require(subprocess.run(["systemctl", "is-active", "--quiet", "podman-restart.service"]).returncode in {3, 4},
            "Podman boot restart must be inactive")


def overlay_files(overlay):
    # Older maintenance journals only recorded whether Resend was present.
    if type(overlay) is bool:
        return RESEND if overlay else BASE
    require(overlay in (BASE, RESEND, GOOGLE), "unknown journal Compose files")
    return overlay


def startup_files(unit):
    # Include attached and long options in discovery so an extra file cannot hide behind them.
    paths = re.findall(r"(?<!\S)(?:-f|--file)(?:\s+|=)?([^\s;]*)", unit)
    for files in (BASE, RESEND, GOOGLE):
        if paths == [str(CURRENT / path) for path in files]:
            return files
    raise ValueError("unknown Vink startup Compose files")


def unit_files():
    def files(prop):
        return startup_files(readback(["systemctl", "show", "--value", "-p", prop, "vink-prod.service"]))

    start = files("ExecStart")
    require(start == files("ExecStop"), "Vink start and stop Compose files differ")
    return start


def check_files(files, *trees):
    for tree in trees:
        for name in files:
            path = tree / name
            require(path.is_file() and not path.is_symlink(), f"missing or unsafe Compose file: {name}")


def topology_change(old, new, *, bootstrap=False):
    """First manifest that prevents the unchanged-topology backup exemption."""
    for name in COMPOSE_FILES:
        if bootstrap and name == "infra/production/compose.yaml":
            continue
        before, after = old / name, new / name
        if before.is_symlink() or after.is_symlink():
            return name
        if name == "infra/production/auth-google.compose.yaml" and not before.exists() and not after.exists():
            continue  # Both releases predate the optional Google overlay.
        if not before.is_file() or not after.is_file() or before.read_bytes() != after.read_bytes():
            return name
    return None


def auth_flag(release_env, name, active):
    prefix = f"VINK_PROD_AUTH_{name}=".encode()
    values = [line[len(prefix):] for line in release_env.splitlines() if line.startswith(prefix)]
    require(len(values) <= 1 and (not values or values[0] in (b"enabled", b"disabled")),
            "invalid or duplicate release auth flag")
    return "enabled" if active and values == [b"enabled"] else "disabled"


def observed_overlay(files, labels, flags, release_env):
    files = overlay_files(files)
    expected = ",".join(str(CURRENT / path) for path in files)
    # A legacy Resend rollout could recreate only Identity. Google requires the full project.
    allowed = {expected, ",".join(str(CURRENT / path) for path in BASE)} if files == RESEND else {expected}
    require(SERVICES.keys() <= labels.keys() == flags.keys() and labels["identity"] == expected
            and all(value in allowed for value in labels.values()),
            "running Compose labels differ from the Vink unit")
    app, identity = flags["app"], flags["identity"]
    sign_in = auth_flag(release_env, "SIGN_IN", files != BASE)
    require(app.get("VINK_AUTH_SIGN_IN") == sign_in and flags["worker"].get("VINK_AUTH_SIGN_IN") == "disabled",
            "running App/Worker auth differs")
    if files != BASE:
        require(identity.get("VINK_IDENTITY_AUTHORITY") == "native"
                and identity.get("VINK_IDENTITY_MAIL_TRANSPORT") == "resend-api", "running Identity overlay differs")
    else:
        require(identity.get("VINK_IDENTITY_MAIL_TRANSPORT") != "resend-api",
                "running Resend transport requires the unit overlay")
    google = auth_flag(release_env, "GOOGLE", files == GOOGLE)
    require((files != GOOGLE or "VINK_AUTH_GOOGLE" in app) and app.get("VINK_AUTH_GOOGLE", "disabled") == google
            and all(values.get("VINK_AUTH_GOOGLE", "disabled") == "disabled"
                    for name, values in flags.items() if name != "app"), "running Google flag differs")
    for name, values in flags.items():
        if files == GOOGLE and name == "identity":
            require(GOOGLE_SETTINGS.items() <= values.items(), "running Identity Google overlay differs")
        else:
            require(not GOOGLE_SETTINGS.keys() & values.keys(), "unexpected Google settings")
    return files


def live_files(release_env, target, services, container):
    files = unit_files()
    check_files(files, CURRENT, target)
    labels, flags = {}, {}
    # Filter inside Podman. Never read the rest of Config.Env or pass it through a journal.
    keys = ["VINK_AUTH_SIGN_IN", "VINK_AUTH_GOOGLE", "VINK_IDENTITY_AUTHORITY",
            "VINK_IDENTITY_MAIL_TRANSPORT", *GOOGLE_SETTINGS]
    template = ('{{range .Config.Env}}{{if eq (index (split . "=") 0) '
                + " ".join(f'"{key}"' for key in keys) + '}}{{println .}}{{end}}{{end}}')
    for service in services:
        cid = container(service, running=True)
        labels[service] = readback(["podman", "inspect", "--format",
                                    '{{index .Config.Labels "com.docker.compose.project.config_files"}}', cid])
        values = readback(["podman", "inspect", "--format", template, cid])
        flags[service] = dict(line.split("=", 1) for line in values.splitlines())
    return observed_overlay(files, labels, flags, release_env)


def daily_backup(owners):
    """Describe the latest completed timer-format set. Never start a backup here."""
    observation = {"timestamp": None, "manifest_sha256": None, "warnings": []}
    warnings = observation["warnings"]
    try:
        stamps = sorted(path for path in BACKUPS.iterdir() if re.fullmatch(r"[0-9]{8}T[0-9]{6}Z", path.name)
                        and path.is_dir() and not path.is_symlink())
        if not stamps:
            warnings.append("no completed daily backup")
            return observation
        backup = stamps[-1]
        observation["timestamp"] = backup.name
        stamp = datetime.strptime(backup.name, "%Y%m%dT%H%M%SZ").replace(tzinfo=timezone.utc)
        if not 0 <= time.time() - stamp.timestamp() <= 26 * 3600:
            warnings.append("backup outside 26-hour window")
        manifest = (backup / "SHA256SUMS").read_bytes()
        observation["manifest_sha256"] = sha(manifest)
        entries = manifest.decode("ascii").splitlines()
        for db in sorted(owners):
            dump = backup / (db + ".dump")
            if (not any(re.fullmatch(r"[a-f0-9]{64}  " + re.escape(db + ".dump"), line) for line in entries)
                    or dump.is_symlink() or not dump.is_file() or dump.stat().st_size == 0):
                warnings.append("backup missing " + db)
    except (OSError, ValueError):
        warnings.append("daily backup inventory unavailable")
    return observation


def checked_backup(owners):
    backup = Path(os.environ["VINK_VERIFIED_BACKUP"]).resolve()
    require(backup.parent == BACKUPS and re.fullmatch(r"\d{8}T\d{6}Z", backup.name), "invalid verified backup")
    sums = backup / "SHA256SUMS"
    require(0 <= time.time() - sums.stat().st_mtime < 86400, "verified backup is older than 24h")
    require({line.split()[-1] for line in sums.read_text().splitlines()} == {db + ".dump" for db in owners},
            "backup database set differs from the production owners")
    subprocess.run(["sha256sum", "--check", "--strict", "SHA256SUMS"], cwd=backup, check=True,
                   stdout=subprocess.DEVNULL)
    return sha(sums.read_bytes())


def switch_sql(metadata, names):
    """Swap the owner DBs atomically; retain the migrated DBs, disconnected."""
    statements = ["BEGIN", "SET LOCAL lock_timeout = '5s'"]
    for owner in names:
        saved, failed = names[owner]
        original, copy = metadata[owner]
        statements.append(
            f"DO $$ BEGIN IF (SELECT oid FROM pg_database WHERE datname='{owner}') "
            f"IS DISTINCT FROM {original}::oid OR (SELECT oid FROM pg_database WHERE datname='{saved}') "
            f"IS DISTINCT FROM {copy}::oid OR EXISTS (SELECT FROM pg_database WHERE datname='{failed}') "
            "THEN RAISE EXCEPTION 'rollback database identities changed'; END IF; END $$")
        statements.extend([f"ALTER DATABASE {owner} ALLOW_CONNECTIONS false",
                           f"ALTER DATABASE {owner} RENAME TO {failed}",
                           f"ALTER DATABASE {saved} RENAME TO {owner}",
                           f"ALTER DATABASE {owner} ALLOW_CONNECTIONS true"])
    return ";\n".join(statements + ["COMMIT;"])


class Origin:
    def __init__(self, old, spec, old_images):
        self.old, self.new = old, spec["source_sha"]
        self.spec, self.old_images = spec, old_images
        self.work = STATE / f"maintenance-{self.new}"
        self.state_path = self.work / "state.json"
        self.owners = OWNERS
        if "notifications" in spec["images"] or "notifications" in old_images:
            self.owners = {"vink_notifications": ("vink-notifications", "notifications"), **OWNERS}
        self.names = {db: (f"{db}_saved_{self.new[:16]}", f"{db}_failed_{self.new[:16]}") for db in self.owners}
        self.postgres = self.container("postgres", running=True)
        self.before = {db: ledger_files(RELEASES, old, owner) for db, (owner, _) in self.owners.items()}
        self.after = {db: ledger_files(RELEASES, self.new, owner) for db, (owner, _) in self.owners.items()}

    @staticmethod
    def container(name, running=False):
        args = ["podman", "ps", "-q" if running else "-aq",
                "--filter", "label=io.podman.compose.project=vink-prod",
                "--filter", f"label=com.docker.compose.service={name}"]
        result = readback(args)
        require(re.fullmatch(r"[0-9a-f]{12,64}", result), f"expected one Vink {name} container")
        return result

    def sql(self, query, db="postgres"):
        return readback(["podman", "exec", "-i", self.postgres, "psql", "-XAtq", "-v", "ON_ERROR_STOP=1",
                         "-U", "vink", "-d", db], input=query)

    def ledger(self, db):
        rows = self.sql("SELECT version, success, encode(checksum, 'hex') "
                        "FROM public._sqlx_migrations ORDER BY version;", db)
        ledger = {}
        for row in rows.splitlines():
            version, success, checksum = row.split("|")
            require(success == "t" and version not in ledger, "failed or duplicate migration")
            ledger[version] = checksum
        return ledger

    def check_ledgers(self, expected):
        for db in self.owners:
            require(self.ledger(db) == expected[db], f"{db} migration history differs")

    def db_oids(self):
        names = [*self.owners, *(name for pair in self.names.values() for name in pair)]
        names_sql = ", ".join(f"'{name}'" for name in names)
        rows = self.sql(f"SELECT datname, oid FROM pg_database WHERE datname IN ({names_sql});")
        return {name: int(oid) for name, oid in (row.split("|") for row in rows.splitlines())}

    def drain(self):
        for service in running_services(self.old_images):
            ref = self.old_images[running_services(self.old_images)[service][1]]
            cid = self.container(service)
            expected = readback(["podman", "image", "inspect", "--format", "{{.Id}}", ref])
            running, image_id, _ = readback(["podman", "inspect", "--format",
                                             "{{.State.Running}} {{.Image}} {{.State.ExitCode}}", cid]).split()
            require(image_id == expected, f"unexpected predecessor: {service}")
            if running == "true":
                subprocess.run(["podman", "stop", "-t", "20", cid], check=True)
            require(readback(["podman", "inspect", "--format", "{{.State.Running}} {{.State.ExitCode}}", cid])
                    == "false 0", f"ungraceful stop: {service}; inspect before continuing")
        self.require_drained()

    def require_drained(self):
        for service in running_services(self.old_images):
            require(readback(["podman", "inspect", "--format", "{{.State.Running}} {{.State.ExitCode}}",
                              self.container(service)]) == "false 0", f"{service} is running or did not drain")
        require(self.sql("SELECT count(*) FROM pg_stat_activity WHERE datname IN ('vink','vink_identity','vink_notifications');") == "0",
                "owner DB still has clients")

    def backup(self):
        dest = self.work / "backup"
        if not dest.exists():
            with tempfile.TemporaryDirectory(dir=self.work) as tmp:
                pair = Path(tmp) / "pair"
                pair.mkdir()
                sums = []
                for db in self.owners:
                    dump = pair / (db + ".dump")
                    with dump.open("wb") as out:
                        # The App's restore fence row stays out (#691): a restored App starts closed.
                        fence = ["--exclude-table-data=app_recovery_fence"] if db == "vink" else []
                        subprocess.run(["podman", "exec", self.postgres, "pg_dump", "-Fc", "-U", "vink", *fence, db],
                                       stdout=out, check=True)
                        out.flush()
                        os.fsync(out.fileno())
                    with dump.open("rb") as stream:
                        subprocess.run(["podman", "exec", "-i", self.postgres, "pg_restore", "--list"], stdin=stream,
                                       stdout=subprocess.DEVNULL, check=True)
                    with dump.open("rb") as stream:
                        sums.append(f"{hashlib.file_digest(stream, 'sha256').hexdigest()}  {dump.name}\n")
                durable(pair / "SHA256SUMS", "".join(sums).encode())
                pair.rename(dest)
                sync_dir(self.work)
        subprocess.run(["sha256sum", "--check", "--strict", "SHA256SUMS"], cwd=dest, check=True,
                       stdout=subprocess.DEVNULL)
        return sha((dest / "SHA256SUMS").read_bytes())

    def clone_rollback(self, originals):
        self.require_drained()
        observed = self.db_oids()
        for db, (_, role) in self.owners.items():
            saved, failed = self.names[db]
            require(observed.get(db) == originals[db] and failed not in observed, "owner database identity changed")
            # Database-level ACL is not copied by CREATE DATABASE TEMPLATE.
            attrs = self.sql(f"SELECT datdba = 'vink'::regrole AND datallowconn AND datconnlimit = -1 "
                             f"AND NOT datistemplate AND NOT EXISTS (SELECT FROM pg_db_role_setting "
                             f"WHERE setdatabase = pg_database.oid) FROM pg_database WHERE datname = '{db}';")
            require(attrs == "t", "unsupported database owner settings")
            if saved not in observed:
                self.sql("SET lock_timeout = '5s';\n"
                         f"CREATE DATABASE {saved} WITH TEMPLATE {db} OWNER vink ALLOW_CONNECTIONS false;")
            self.sql(f"REVOKE ALL ON DATABASE {saved} FROM PUBLIC;"
                     f"GRANT CONNECT ON DATABASE {saved} TO vink_{role}_migrator, vink_{role}_runtime;")
            acl = ("SELECT ARRAY(SELECT entry::text FROM "
                   "unnest(coalesce(datacl, acldefault('d',datdba))) entry ORDER BY 1) "
                   "FROM pg_database WHERE datname = ")
            same_acl = self.sql(f"SELECT ({acl}'{db}') = ({acl}'{saved}');")
            require(same_acl == "t", "rollback copy database ACL differs")
            require(self.sql(f"SELECT NOT datallowconn AND datdba = 'vink'::regrole FROM pg_database "
                             f"WHERE datname='{saved}';") == "t", "rollback copy is not fenced")
        observed = self.db_oids()
        return {db: [originals[db], observed[self.names[db][0]]] for db in self.owners}

    def container_network(self):
        pod, pid, namespace = readback(["podman", "inspect", "--format",
                                        "{{.Pod}}|{{.State.Pid}}|{{.NetworkSettings.SandboxKey}}", self.postgres]).split("|")
        if not pod:
            return f"container:{self.postgres}"
        require(re.fullmatch(r"[0-9a-f]{64}", pod) and re.fullmatch(r"[1-9][0-9]*", pid)
                and re.fullmatch(r"/run/netns/netns-[0-9a-f-]+", namespace),
                "invalid PostgreSQL pod network namespace")
        require(os.path.samestat(os.stat(namespace), os.stat(f"/proc/{pid}/ns/net")),
                "PostgreSQL network namespace does not match its running process")
        # Podman rejects container:<db> for dependencies inside a pod. Join its exact network namespace.
        return f"ns:{namespace}"

    def container_args(self, envfile):
        return ["podman", "run", "--rm", "--pull=never", "--read-only", "--cap-drop=ALL",
                "--security-opt=no-new-privileges", "--user", "10001:10001", "--cpu-shares=128",
                "--network", self.container_network(), "--env-file", str(RUNTIME / envfile)]

    def migrate(self):
        for db, (_, role) in self.owners.items():
            require(matches_ledger(self.ledger(db), self.before[db], self.after[db]), f"{db} diverged during migration")
            image = self.spec["images"]["web" if role == "app" else role]
            # The drained App database in service opens its restore fence once (#691 AC-06).
            live = ["--open-live", f"maintenance {self.new}"] if role == "app" else []
            subprocess.run([*self.container_args(role + "-migrator.env"), image, "migrate", *live],
                           stdin=subprocess.DEVNULL, check=True)
        self.check_ledgers(self.after)

    def private_ready(self, images):
        probe = f"vink-release-probe-{self.new[:16]}"
        with tempfile.TemporaryDirectory(dir=self.work) as socket_dir:
            os.chown(socket_dir, 10001, 10001)
            modes = [
                ("web", "app-runtime.env", ["-e", "VINK_PROFILE=production", "-e", "VINK_PUBLIC_ORIGIN=https://vink.forum",
                                           "-e", "VINK_AUTH_SIGN_IN=disabled", "-e", "VINK_BIND=127.0.0.1:13000"],
                 ["http://127.0.0.1:13000/health/ready"]),
                ("identity", "identity-runtime.env",
                 ["-v", f"{socket_dir}:/probe", "-e", "VINK_IDENTITY_AUTHORITY=password",
                  "-e", "VINK_IDENTITY_SOCKET=/probe/identity.sock", "-e", "VINK_IDENTITY_CALLER_UID=10001"],
                 ["--unix-socket", "/probe/identity.sock", "http://identity/health/ready"]),
            ]
            if "notifications" in images:
                modes.append(("notifications", "notifications-runtime.env",
                              ["-v", f"{socket_dir}:/probe", "-e", "VINK_NOTIFICATIONS_INBOX_SOCKET=/probe/inbox.sock",
                               "-e", "VINK_NOTIFICATIONS_INGEST_SOCKET=/probe/ingest.sock",
                               "-e", "VINK_NOTIFICATIONS_GATEWAY_UID=10001", "-e", "VINK_NOTIFICATIONS_RELAY_UID=10001"],
                              ["--unix-socket", "/probe/inbox.sock", "http://notifications/health/ready"]))
            for image, envfile, args, url in modes:
                # Never remove an unknown container left by an earlier interrupted command.
                cid = readback([*self.container_args(envfile), "--detach", "--name", probe, *args, images[image]],
                               stdin=subprocess.DEVNULL)
                try:
                    for _ in range(30):
                        output = subprocess.run(["podman", "exec", cid, "curl", "-fsS", "--max-time", "2", *url],
                                                capture_output=True, text=True)
                        if output.returncode == 0:
                            health = json.loads(output.stdout)
                            expected = {"database": "ok", "schema": "current", "role": "restricted"}
                            if image == "notifications":
                                expected["role"] = "least_privileged"
                            require(health["status"] == "ready" and all(
                                health["checks"].get(key) == value for key, value in expected.items()),
                                f"private {image} readiness differs")
                            break
                        time.sleep(1)
                    else:
                        raise ValueError(f"private {image} did not become ready")
                finally:
                    subprocess.run(["podman", "stop", "-t", "10", cid], check=True)
        self.require_drained()

    def prepare(self, state, evidence):
        if state["phase"] == "draining":
            self.drain()
            self.check_ledgers(self.before)
            require(checked_backup(self.owners) == evidence["backup_sha256"], "backup differs from restore rehearsal")
            backup_digest = self.backup()
            oids = self.db_oids()
            require(set(oids) == set(self.owners), "rollback database names already exist")
            write_state(self.state_path, state, "copying", originals=oids, backup_sha256=backup_digest)
        if state["phase"] == "copying":
            metadata = self.clone_rollback(state["originals"])
            write_state(self.state_path, state, "migrating", databases=metadata)
        if state["phase"] == "migrating":
            self.require_drained()
            require(self.backup() == state["backup_sha256"], "drained backup changed")
            self.migrate()
            self.private_ready(self.spec["images"])
            write_state(self.state_path, state, "prepared")
        require(state["phase"] == "prepared", "origin preparation is not resumable at this phase")

    def compose(self, overlay):
        argv = ["podman", "compose", "--project-name", "vink-prod", "--env-file", str(ENV)]
        for path in overlay_files(overlay):
            argv.extend(["-f", str(CURRENT / path)])
        return argv

    def env(self, images, content=None):
        if content is None:
            content = (self.work / "release-before.env").read_bytes()
        old = content.decode()
        for key, image in SERVICES.values():
            name = f"VINK_PROD_{key}_IMAGE"
            old, count = re.subn(rf"(?m)^{name}=.*$", f"{name}={images[image]}", old)
            require(count == 1, "release image variable missing or duplicated")
        if "notifications" in images:
            name = "VINK_PROD_NOTIFICATIONS_IMAGE"
            if re.search(rf"(?m)^{name}=", old):
                old, count = re.subn(rf"(?m)^{name}=.*$", f"{name}={images['notifications']}", old)
                require(count == 1, "duplicated Notification image")
            else:
                old = old.rstrip("\n") + f"\n{name}={images['notifications']}\n"
        return old.encode()

    def observe(self, rev, images, files=None):
        args = [images[key] for key in ("web", "worker", "identity")]
        script = RELEASES / self.new / "infra/cloudflare/production/origin.sh"
        expected = ",".join(files) if files else ""
        return subprocess.run([script, "observe", rev, rev, *args, self.spec["platform"], "same",
                               images.get("notifications", ""), expected],
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=False).returncode == 0

    def start(self, state, rev, images, starting, complete):
        target = RELEASES / rev
        require(readback(["git", "-C", target, "rev-parse", "HEAD"]) == rev and
                not readback(["git", "-C", target, "status", "--porcelain"]), "origin start tree changed")
        require(CURRENT.resolve() in (RELEASES / self.old, target), "origin tree changed")
        new_env = self.env(images)
        require(ENV.read_bytes() in ((self.work / "release-before.env").read_bytes(), new_env),
                "release environment changed")
        # starting is durable before either path changes or any process can accept writes.
        if CURRENT.resolve() != target or ENV.read_bytes() != new_env:
            durable(ENV, new_env)
            with tempfile.TemporaryDirectory(dir=CURRENT.parent) as tmp:
                link = Path(tmp) / "current"
                link.symlink_to(target)
                os.replace(link, CURRENT)
                sync_dir(CURRENT.parent)
        files = overlay_files(state["overlay"])
        if not self.observe(rev, images, files):
            require(unit_files() == files, "maintenance Compose files changed before restart")
            subprocess.run([*self.compose(files), "up", "-d", "--no-build", "--no-deps",
                            *running_services(images)], check=True)
        require(self.observe(rev, images, files), "origin readiness not observed; resume forward only")
        if state["phase"] == starting:
            write_state(self.state_path, state, complete)
        if GUARD.exists():
            GUARD.unlink()
            sync_dir(GUARD.parent)

    def open(self, state):
        if state["phase"] == "prepared":
            self.require_drained()
            self.check_ledgers(self.after)
            require(self.backup() == state["backup_sha256"], "drained backup changed")
            oids = self.db_oids()
            require(all(oids.get(db) == state["databases"][db][0] and
                        oids.get(self.names[db][0]) == state["databases"][db][1] for db in self.owners),
                    "rollback databases are missing or changed")
            self.private_ready(self.spec["images"])
            write_state(self.state_path, state, "opening")
        require(state["phase"] in {"opening", "opened"}, "origin cannot open")
        self.start(state, self.new, self.spec["images"], "opening", "opened")

    def rollback(self, state):
        require(state["phase"] in {"draining", "copying", "migrating", "prepared", "restoring",
                                   "rollback_opening", "rolled_back"},
                "writes may have reopened; preserve both DBs and reconcile forward")
        if state["phase"] in {"draining", "copying", "migrating", "prepared"}:
            self.drain()
            if "databases" not in state:
                self.check_ledgers(self.before)
            else:
                require(self.backup() == state["backup_sha256"], "drained backup changed")
                write_state(self.state_path, state, "restoring")
        if state["phase"] == "restoring":
            self.require_drained()
            metadata = state["databases"]
            observed = self.db_oids()
            if all(observed.get(db) == metadata[db][0] and
                   observed.get(self.names[db][0]) == metadata[db][1] for db in self.owners):
                self.sql(switch_sql(metadata, self.names))
            observed = self.db_oids()
            require(all(observed.get(db) == metadata[db][1] and
                        observed.get(self.names[db][1]) == metadata[db][0] for db in self.owners),
                    "rollback database identities did not match")
            self.check_ledgers(self.before)
        if state["phase"] not in {"rollback_opening", "rolled_back"}:
            self.private_ready(self.old_images)
            write_state(self.state_path, state, "rollback_opening")
        self.start(state, self.old, self.old_images, "rollback_opening", "rolled_back")

    def preflight(self, evidence):
        boot_fence()
        require(CURRENT.resolve() == RELEASES / self.old, "wrong maintenance predecessor")
        require(self.sql("SELECT count(*) FROM pg_database WHERE datname='vink_notifications';")
                == ("1" if "vink_notifications" in self.owners else "0"), "notification database topology differs")
        require(set(self.db_oids()) == set(self.owners), "rollback database names already exist")
        self.container_network()
        require(checked_backup(self.owners) == evidence["backup_sha256"], "backup differs from restore rehearsal")
        data = int(self.sql("SELECT sum(pg_database_size(datname)) FROM pg_database "
                            "WHERE datname IN ('vink','vink_identity','vink_notifications');"))
        pg_disk = readback(["podman", "exec", self.postgres, "sh", "-c", 'df -Pk "$PGDATA"'])
        require(int(pg_disk.splitlines()[-1].split()[3]) * 1024 >= 5 * 1024**3 + data,
                "insufficient PostgreSQL disk for maintenance")
        fs = os.statvfs(STATE)
        require(fs.f_bavail * fs.f_frsize >= 5 * 1024**3 + 2 * data,
                "insufficient disk for maintenance backup")
        current_env = ENV.read_bytes()
        require({b"VINK_PROD_SECRETS_DIR=/etc/vink-prod/runtime", b"VINK_PROD_UID=10001"}
                <= set(current_env.splitlines()), "unknown runtime env directory or UID")
        files = live_files(current_env, RELEASES / self.new, running_services(self.old_images), self.container)
        self.check_ledgers(self.before)
        return current_env, files

    def state_key(self, evidence):
        return {"from": self.old, "release": self.spec, "old_images": self.old_images, "review": evidence}

    def read_state(self, key):
        state = json.loads(self.state_path.read_bytes())
        require(all(state.get(field) == value for field, value in key.items()), "maintenance inputs changed")
        files = overlay_files(state.get("overlay"))
        require(files == unit_files(), "maintenance Compose files changed")
        check_files(files, RELEASES / self.old, RELEASES / self.new)
        return state

    def rollback_started(self, evidence, *, prepared):
        """Check rollback before the caller records intent; return whether origin has started."""
        require(not self.work.is_symlink() and not self.state_path.is_symlink() and not GUARD.is_symlink(),
                "unexpected maintenance journal path")
        if self.state_path.exists():
            state = self.read_state(self.state_key(evidence))
            allowed = {"prepared"} if prepared else {"draining", "copying", "migrating", "prepared"}
            require(state["phase"] in allowed, "origin phase conflicts with rollback request")
            if GUARD.exists():
                require(GUARD.read_text() == self.new, "another origin maintenance owns the restart fence")
            else:
                require(state["phase"] == "draining", "maintenance restart fence was removed")
            return True

        require(not prepared and not GUARD.exists(), "origin journal is missing despite evidence of maintenance")
        require(not self.work.exists() or {path.name for path in self.work.iterdir()} <= {"release-before.env"},
                "origin journal is missing but maintenance artifacts remain")
        current_env = ENV.read_bytes()
        saved_env = self.work / "release-before.env"
        require(not saved_env.is_symlink() and (not saved_env.exists() or saved_env.read_bytes() == current_env)
                and self.env(self.old_images, current_env) == current_env, "predecessor image env drift")
        require(set(self.db_oids()) == set(self.owners), "unexpected database copies without an origin journal")
        self.check_ledgers(self.before)
        require(self.observe(self.old, self.old_images), "unchanged predecessor readiness not observed")
        return False

    def operate(self, mode, evidence):
        boot_fence()
        os.environ["PODMAN_COMPOSE_PROVIDER"] = "/usr/bin/podman-compose"
        with (BACKUPS / ".lock").open("a") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            key = self.state_key(evidence)
            if not self.state_path.exists():
                require(mode == "prepare" and not GUARD.exists(), "origin maintenance has not been prepared")
                current_env, overlay = self.preflight(evidence)
                self.work.mkdir(exist_ok=True)
                durable(self.work / "release-before.env", current_env)
                require(self.env(self.old_images) == current_env, "predecessor image env drift")
                state = key | {"overlay": overlay}
                write_state(self.state_path, state, "draining")
            else:
                state = self.read_state(key)
            if GUARD.exists():
                require(GUARD.read_text() == self.new, "another origin maintenance owns the restart fence")
            elif state["phase"] not in {"opened", "rolled_back"}:
                require(state["phase"] == "draining", "maintenance restart fence was removed")
                durable(GUARD, self.new.encode())
            if mode == "prepare":
                self.prepare(state, evidence)
            else:
                {"open": self.open, "rollback": self.rollback}[mode](state)


if __name__ == "__main__":
    # origin.sh consumes only topology and validated paths, never raw unit or label output.
    target, expected = sys.argv[1:]
    services = [*SERVICES]
    if has_notifications(CURRENT):
        services.append("notifications")
    files = live_files(ENV.read_bytes(), Path(target), services, Origin.container)
    require(not expected or expected == ",".join(files), "release Compose files changed")
    topology = "changed" if topology_change(CURRENT, Path(target)) else "same"
    print(topology, ",".join(str(CURRENT / path) for path in files))
