"""Headless #1468 and #1470 scenario. Only the xtask scratch harness provides input.

The client uses curl through stdin (never credentials in argv), does not follow
redirects and keeps separate in-memory Product and Staff cookie jars.
"""
import base64
import contextlib
import hmac
from http.client import HTTPConnection
import json
import os
import re
from pathlib import Path
import secrets
import socket
import subprocess as sp
import sys
import tempfile
import time
import urllib.parse as url
import uuid

BIN = Path("target/debug")
OLD = Path("target/v2304/target/debug")
AUTH = "/api/v1/auth"
FACTOR = AUTH + "/two-factor"
STAFF = "/api/v1/staff"
SESSION = "__Host-vink_session"
PENDING = "__Host-vink_second_factor"
STAFF_SESSION = "__Host-vink_staff_session"
METHODS = ["totp", "recovery_code"]
EMAIL = "hai.buoc@vi-du.vn"
PASSWORD = secrets.token_urlsafe(20)
REPLACEMENT = secrets.token_urlsafe(20)
MARKERS = {PASSWORD, REPLACEMENT}
# On a domain-joined Mac, libpq tries Kerberos for about two seconds per connection. That outlasts
# the App's 4.5 s Identity call in grant_race. The scratch cluster only takes a password.
ENV = {"PATH": os.environ["PATH"], "PGGSSENCMODE": "disable"}
LOGS = []
PROXY_PEER = None


def require(ok, reason):
    if not ok:
        raise RuntimeError(reason)


def remember(value):
    MARKERS.add(value)
    return value


def totp(key, offset=0):
    counter = int(time.time() // 30) + offset
    digest = hmac.digest(base64.b32decode(key), counter.to_bytes(8, "big"), "sha1")
    index = digest[-1] & 15
    value = int.from_bytes(digest[index:index + 4], "big") & 0x7fffffff
    return remember(f"{value % 1000000:06d}")


def backup(code):
    return {"method": "recovery_code", "code": code}


def pg(database, *args, data=None, fail=False):
    db = url.urlsplit(database)
    require(db.hostname in ("localhost", "127.0.0.1", "::1") and
            db.path.startswith("/vink_verify_api_"), "scratch DB required")
    env = dict(ENV, PGHOST=db.hostname, PGPORT=str(db.port or 5432),
               PGUSER=url.unquote(db.username), PGPASSWORD=url.unquote(db.password or ""),
               PGDATABASE=db.path[1:])
    result = sp.run(args, env=env, input=data, capture_output=True, timeout=60)
    if fail:
        require(result.returncode and b"rollback blocked by active second factors" in result.stderr,
                "rollback guard did not reject active account")
    else:
        require(result.returncode == 0, "scratch " + args[0])
    return result.stdout


def sql(statement, database=None, fail=False):
    return pg(database or cfg["admin"], "psql", "-XAtq", "-v", "ON_ERROR_STOP=1",
              data=statement.encode(), fail=fail).decode().strip()


def operator(*args, legacy=False):
    # Exercise the same real CLI and stripped environment as evaluator-message.
    binary = OLD / "vink-app" if legacy else cfg["operator"]
    result = sp.run([binary, *args],
                    env=dict(ENV, DATABASE_URL=cfg["app"], VINK_PUBLIC_ORIGIN=origin),
                    capture_output=True, timeout=20)
    require(result.returncode == 0, "operator " + " ".join(args[:2]))
    return result.stdout


def ready(child, probe):
    for _ in range(400):
        require(child.poll() is None, "server startup")
        try:
            if probe():
                return
        except OSError:
            pass
        time.sleep(0.05)
    raise RuntimeError("server deadline")


@contextlib.contextmanager
def process(binary, env, *args, issuer=False):
    path = Path(cfg["dir"]) / f"{len(LOGS)}-{binary.name}.log"
    LOGS.append(path)
    with path.open("wb") as log:
        child = sp.Popen([binary, *args], env={**ENV, **env}, stdin=sp.DEVNULL,
                         stderr=log, stdout=sp.PIPE if issuer else log)
        try:
            yield child
        finally:
            child.terminate()
            try:
                child.wait(12)
            except sp.TimeoutExpired:
                child.kill()
                child.wait()
                raise RuntimeError("server shutdown")


@contextlib.contextmanager
def identity(google=None, old=False, reset=False, database=None, keys=True, previous=False):
    sock = Path(cfg["socket"])
    env = dict(VINK_IDENTITY_SOCKET=str(sock), VINK_IDENTITY_CALLER_UID=str(os.getuid()),
               VINK_IDENTITY_DATABASE_URL=database or cfg["identity"],
               VINK_IDENTITY_LOCAL_OUTBOX=str(outbox), VINK_IDENTITY_AUTHORITY="native")
    if keys and not old:
        env["VINK_IDENTITY_TOTP_KEYS_FILE"] = str(ring)
    binary = (OLD if old else BIN) / "vink-identity"
    if previous:
        binary = Path("target/base/target/debug/vink-identity")
    if google:
        env.update(google)
        binary = BIN / "vink-identity-google-fixture"
    if reset:
        binary = BIN / "examples/identity-reset-fixture"
    with process(binary, env, "serve") as child:
        def probe():
            with socket.socket(socket.AF_UNIX) as conn:
                conn.settimeout(2)
                conn.connect(str(sock))
                conn.sendall(b"GET /health/live HTTP/1.1\r\nHost: identity\r\nConnection: close\r\n\r\n")
                return b"200 OK" in conn.recv(128)
        ready(child, probe)
        yield


@contextlib.contextmanager
def app(enabled=False, old=False, reset=False, json_rpc=False):
    global origin
    with socket.socket() as conn:
        conn.bind(("127.0.0.1", 0))
        port = conn.getsockname()[1]
    origin = f"http://127.0.0.1:{port}"
    env = dict(DATABASE_URL=cfg["app"], VINK_PROFILE="production",
               VINK_BIND=f"127.0.0.1:{port}", VINK_PUBLIC_ORIGIN=origin,
               VINK_SITE_ROOT=str(Path("target/site").absolute()),
               VINK_IDENTITY_SOCKET=cfg["socket"], VINK_IDENTITY_SERVER_UID=str(os.getuid()),
               VINK_AUTH_SIGN_IN="enabled", VINK_AUTH_GOOGLE="enabled",
               VINK_STAFF_ORIGIN="http://staff.localhost", VINK_STAFF_SIGN_IN="enabled")
    # Each independent drill has one stable test network. Sharing a network
    # across drills exhausts password.login (15 per window) before the race.
    if PROXY_PEER:
        env["VINK_TRUSTED_PROXIES"] = "127.0.0.1"
    if json_rpc:
        env["VINK_IDENTITY_RPC_CODEC"] = "json"
    if enabled:
        env["VINK_AUTH_TWO_FACTOR"] = "enabled"
    binary = (OLD if old else BIN) / "vink-app"
    if reset:
        binary = BIN / "examples/app-reset-fixture"
    with process(binary, env, "serve-api") as child:
        def probe():
            conn = HTTPConnection("127.0.0.1", port, timeout=2)
            conn.request("GET", "/health/live")
            return conn.getresponse().status == 200
        ready(child, probe)
        yield


def http(jar, path, expect, body=None, method="POST", error=None, compare=None):
    staff = path.startswith(STAFF + "/")
    site = "http://staff.localhost" if staff else origin
    lines = [f'url = "{origin}{path}"', f'request = "{method}"']
    # Browsers send no Origin on a same-origin GET. Sending one here would hide a route that needs it.
    if method != "GET":
        lines.append(f'header = "Origin: {site}"')
    if PROXY_PEER:
        lines.append(f'header = "X-Forwarded-For: {PROXY_PEER}"')
    if jar:
        lines.append('header = "Cookie: ' + "; ".join(k+"="+v for k, v in jar.items()) + '"')
    if body is not None:
        lines.extend(['header = "Content-Type: application/json"',
                      "data-binary = " + json.dumps(json.dumps(body, ensure_ascii=False), ensure_ascii=False)])
    result = sp.run(["curl", "-q", "--noproxy", "*", "-si", "--max-time", "12", "-K", "-"],
                    input="\n".join(lines).encode(), capture_output=True, env=ENV, timeout=15)
    route = method + " " + path.split("?")[0]
    require(result.returncode == 0, "curl " + route)
    head, _, raw = result.stdout.partition(b"\r\n\r\n")
    headers = head.decode().split("\r\n")
    status = int(headers[0].split()[1])
    require(status == expect, f"{route}: expected {expect}, received {status}")
    require("cache-control: no-store" in head.decode().lower(), route + " cache")
    if compare is not None:
        compare.append((sorted(h for h in headers if not h.lower().startswith("date:")), raw))
    payload = json.loads(raw) if raw else {}
    if error:
        require(payload["error"]["code"] == error, route + " error")
    for line in headers[1:]:
        name, _, value = line.partition(": ")
        if name.lower() == "location":
            payload["location"] = value
        if name.lower() != "set-cookie":
            continue
        key, val = value.split(";")[0].split("=", 1)
        if key in (PENDING, REC_MAIL) and val:
            require(all(attr in value for attr in ["HttpOnly", "Secure", "SameSite=Strict", "Path=/"])
                    and "Domain=" not in value and val not in raw.decode(), "pending cookie")
        if key in (SESSION, STAFF_SESSION) and val:
            require(status == 200, "session published before completion")
        if val:
            jar[key] = remember(val)
        else:
            jar.pop(key, None)
    return payload


def mail(handle):
    path = outbox / (handle.split(".")[1] + ".txt")
    for _ in range(300):
        if path.is_file():
            for line in path.read_text().splitlines():
                if line.startswith("X-Vink-Code: "):
                    return remember(line.split(": ")[1])
        time.sleep(0.05)
    raise RuntimeError("local outbox deadline")


def register(email, username):
    jar = {}
    http(jar, AUTH + "/password/register/challenges", 202, {"email": email})
    otp = mail(jar["__Host-vink_register"])
    http(jar, AUTH + "/register", 200, dict(email=email, username=username, code=otp, password=PASSWORD))
    principal = http(jar, AUTH + "/principal", 201, {"pen_name": "Tác Giả " + username})["principal_id"]
    return jar, principal


def pending(jar, body):
    require(body["outcome"] == "second_factor_required" and body["methods"] == METHODS
            and "expires_at" in body and PENDING in jar, "missing pending decision")


def password(jar, secret=PASSWORD):
    pending(jar, http(jar, AUTH + "/login", 202, dict(email=EMAIL, password=secret)))


def complete(jar, proof):
    require(http(jar, FACTOR + "/sign-in/complete", 200, proof)["state"] == "active", "Product session")
    require(PENDING not in jar and SESSION in jar, "cookie exchange")


def google_login(issuer, linked, code):
    jar = {}
    started = http(jar, AUTH + "/google/start", 200, {"next": "/desk?tab=drafts"})
    query = url.parse_qs(url.urlsplit(started["authorize_url"]).query)
    conn = HTTPConnection("127.0.0.1", issuer["port"], timeout=5)
    facts = {"email": EMAIL, "email_verified": True}
    conn.request("POST", "/approve", json.dumps(dict(nonce=remember(query["nonce"][0]),
                 code_challenge=query["code_challenge"][0], sub="Vink-Two-Factor", facts=facts)),
                 {"Content-Type": "application/json"})
    issued = remember(json.load(conn.getresponse())["code"])
    callback = AUTH + "/google/callback?" + url.urlencode(dict(state=remember(query["state"][0]), code=issued))
    reply = http(jar, callback, 303, method="GET")
    result = "second_factor_required" if linked else "confirm"
    require(reply["location"] == f"/me?google={result}&next=%2Fdesk%3Ftab%3Ddrafts", "Google next")
    if not linked:
        otp = mail(jar["__Host-vink_google_confirm"])
        pending(jar, http(jar, AUTH + "/google/link/complete", 202, {"code": otp}))
    require(SESSION not in jar and PENDING in jar, "Google pending")
    complete(jar, backup(code))
    return jar


def enroll(jar):
    setup = http(jar, FACTOR + "/setup", 200, {"password": PASSWORD})
    key = remember(setup["key"])
    # Reserve the current period for sign-in; avoid crossing a boundary in transit.
    while time.time() % 30 >= 27:
        time.sleep(0.1)
    otp = totp(key, -1)
    codes = http(jar, FACTOR + "/setup/confirm", 200, {"code": otp})["recovery_codes"]
    require(len(set(codes)) == 10, "ten recovery codes")
    MARKERS.update(codes)
    return key, codes


def staff_checks(principal, codes):
    staff = {}
    seat = STAFF + "/admin-seats/" + principal
    confirm = STAFF + "/auth/sign-in/complete"
    login = STAFF + "/auth/login"
    first = dict(email=EMAIL, password=PASSWORD)
    require(http(staff, login, 202, first)["methods"] == METHODS, "Staff login methods")
    http(staff, confirm, 200, dict(code=codes[0]))
    prior = staff[STAFF_SESSION]
    sql("UPDATE sessions SET created_at=created_at-interval '301 seconds' "
        "WHERE purpose='staff' AND revoked_at IS NULL")
    http(staff, seat, 403, dict(reason="Hết hạn"), "DELETE", "reauthentication_required")
    reply = http(staff, STAFF + "/auth/reauthentication", 202, dict(password=PASSWORD))
    require(reply["methods"] == METHODS, "Staff reauth methods")
    http(staff, confirm, 422, dict(code=codes[0]), error="code_rejected")
    http(staff, confirm, 200, dict(code=codes[1]))
    require(staff[STAFF_SESSION] != prior, "Staff reauth rotation")
    reply = http(staff, seat + "/reauth", 202, dict(password=PASSWORD))
    require(reply["methods"] == METHODS, "last-seat methods")
    body = dict(reason="Bỏ ghế cuối", confirm_last_seat_revocation=True, code=codes[2])
    http(staff, seat, 204, body, "DELETE")
    require(sql("SELECT count(*) FROM sessions WHERE purpose='staff' AND revoked_at IS NULL") == "1",
            "last-seat session leaked")
    http(staff, STAFF + "/auth/session", 200, method="GET")
    print("PASS Staff backup login, expiry, reauth, single use, last seat")


def ordinary(jar, principal, email):
    http(jar, AUTH + "/login", 200, dict(email=email, password=PASSWORD))
    operator("admin", "add", principal, "Thử tương thích", legacy=True)
    staff = {}
    challenge = http(staff, STAFF + "/auth/login", 202, dict(email=email, password=PASSWORD))
    require("methods" not in challenge, "old email response changed")
    otp = mail(staff["__Host-vink_staff_sign_in"])
    http(staff, STAFF + "/auth/sign-in/complete", 200, dict(code=otp))
    path = STAFF + "/admin-seats/" + principal
    http(staff, path, 409, dict(reason="Giữ ghế"), "DELETE", "last_seat_confirmation_required")
    operator("admin", "remove", principal, "Đã thử")


REC_DOWN = Path("services/vink-identity/migrations-rollback/20261231010000_factor_recovery.down.sql")


def down(fail):
    script = Path("services/vink-identity/migrations-rollback/20261231000000_second_factor.down.sql")
    sql("BEGIN;\n" + REC_DOWN.read_text() + "\n" + script.read_text() + "\nCOMMIT;", cfg["migrator"], fail)


def restore(dump, spent):
    # Restore into a fresh disposable DB, not over the test source.
    name = "vink_verify_api_restore_" + uuid.uuid4().hex[:12]
    sql(f"CREATE DATABASE {name} TEMPLATE template0")
    db = cfg["admin"].rsplit("/", 1)[0] + "/" + name
    try:
        pg(db, "psql", "-Xq", "-v", "ON_ERROR_STOP=1", data=dump)
        require(sql("SELECT count(*) FROM account_recovery_codes WHERE used_at IS NULL", db) == "10",
                "restore did not reconstruct snapshot")
        # Quarantine a restored set if post-snapshot uses cannot be reconstructed.
        sql("UPDATE account_recovery_codes SET used_at=clock_timestamp() WHERE used_at IS NULL;"
            "DELETE FROM second_factor_challenges;"
            "UPDATE sessions SET revoked_at=clock_timestamp(), revoked_reason='purpose_retired' "
            "WHERE revoked_at IS NULL", db)
        require(sql("SELECT count(*) FROM account_recovery_codes WHERE used_at IS NULL", db) == "0",
                "restored codes not quarantined")
        restored = cfg["identity"].rsplit("/", 1)[0] + "/" + name
        with identity(database=restored), app():
            jar = {}
            password(jar)
            http(jar, FACTOR + "/sign-in/complete", 422, backup(spent), error="code_rejected")
            require(SESSION not in jar, "restored code reactivated")
    finally:
        sql(f"DROP DATABASE {name}")
    print("PASS pg_dump/restore, observed 10 vs 9 and neutralized restored set")


def compatibility(control, principal, email):
    down(True)
    with identity(old=True), app():
        ordinary(control, principal, email)
        http(control, FACTOR, 404, method="GET")
        http({}, AUTH + "/login", 503, dict(email=EMAIL, password=PASSWORD))
    with identity(), app(old=True):
        ordinary(control, principal, email)
        http({}, AUTH + "/login", 503, dict(email=EMAIL, password=PASSWORD))
        http({}, STAFF + "/auth/login", 503, dict(email=EMAIL, password=PASSWORD))
    with identity(keys=False), app():
        jar = {}
        http(jar, AUTH + "/login", 503, dict(email=EMAIL, password=PASSWORD))
        require(not jar, "missing key granted access")
    print("PASS mixed versions, active rollback refusal, missing key fails closed")



REC = FACTOR + "/recovery"
REC_MAIL = "__Host-vink_factor_recovery"
MEMBER = "member.1470@vi-du.vn"


def first(email=MEMBER):
    jar = {}
    pending(jar, http(jar, AUTH + "/login", 202, dict(email=email, password=PASSWORD)))
    return jar


def recovery_code(jar):
    http(jar, REC + "/challenges", 202)
    return {"code": mail(jar[REC_MAIL])}


def wrong_code(jar, code, samples):
    wrong = "000001" if code["code"] == "000000" else "000000"
    http(jar, REC + "/requests", 422, {"code": wrong}, compare=samples)


def open_recovery(samples=None):
    jar = first()
    code = recovery_code(jar)
    if samples is not None:
        wrong_code(jar, code, samples)
        require(sql("SELECT count(*) FROM factor_recoveries") == "0", "wrong code opened request")
    window = http(jar, REC + "/requests", 200, code)
    require(window["outcome"] == "active" and SESSION not in jar, "request issued a session")
    require(window == http(jar, REC, 200, method="GET"), "status changed request")
    return jar


def awaited(statement, database, expected="1"):
    for _ in range(100):
        if sql(statement, database) == expected:
            return
        time.sleep(.025)
    raise RuntimeError("expected scratch transition missing")


def day_seven():
    sql("UPDATE factor_recoveries SET requested_at=clock_timestamp()-interval '168 hours';"
        "UPDATE email_challenges SET created_at=created_at-interval '7 days' WHERE purpose='factor_recovery'")


def grant_race(principal, jar, code):
    # Keep inspect free. Block the final RPC only, on the email proof it
    # consumes. Observe both locks before releasing the proof.
    from concurrent.futures import ThreadPoolExecutor
    db = url.urlsplit(cfg["admin"])
    env = dict(ENV, PGHOST=db.hostname, PGPORT=str(db.port or 5432),
               PGUSER=url.unquote(db.username), PGPASSWORD=url.unquote(db.password or ""),
               PGDATABASE=db.path[1:])
    relation = " FROM pg_locks WHERE relation='moderation_admin_seats'::regclass "
    with ThreadPoolExecutor(max_workers=2) as jobs, sp.Popen(
            ["psql", "-XAtq", "-v", "ON_ERROR_STOP=1"], env=env, stdin=sp.PIPE,
            stdout=sp.PIPE, stderr=sp.PIPE, text=True) as blocker:
        blocker.stdin.write("BEGIN; SET LOCAL idle_in_transaction_session_timeout='10s'; "
                            "SELECT 1 FROM email_challenges WHERE purpose='factor_recovery' "
                            "AND consumed_at IS NULL ORDER BY created_at DESC LIMIT 1 FOR UPDATE;\n")
        blocker.stdin.flush()
        require(blocker.stdout.readline().strip() == "1", "locked proof missing")
        finish = jobs.submit(http, jar, REC + "/complete", 204, code)
        try:
            awaited("SELECT count(*)" + relation + "AND granted AND mode='ShareLock'", cfg["admin_app"])
            start = time.monotonic()
            seat = jobs.submit(operator, "admin", "add", principal, "Kiểm tra cạnh tranh")
            awaited("SELECT count(*)" + relation + "AND NOT granted AND mode='ShareRowExclusiveLock'", cfg["admin_app"])
            time.sleep(.2)
            waited = sql("SELECT (EXTRACT(EPOCH FROM clock_timestamp()-waitstart)*1000)::bigint" +
                         relation + "AND NOT granted AND mode='ShareRowExclusiveLock'", cfg["admin_app"])
            require(waited, "App released its lock before the grant was measured")
            wait_ms = int(waited)
            require(wait_ms >= 190 and not seat.done() and not finish.done(), "grant crossed admission")
        finally:
            blocker.communicate("COMMIT;\n", timeout=5)
        finish.result()
        seat.result()
        print(f"PASS App SHARE fence and blocked grant across two DBs, waited {wait_ms} ms before release, {(time.monotonic()-start)*1000:.0f} ms total including 200 ms hold")
    require(SESSION not in jar and sql("SELECT count(*) FROM factor_recoveries") == "0", "race leaked a session")
    operator("admin", "remove", principal, "Kết thúc kiểm tra")


def admin_drill(principal, subject, email, owner, code):
    # In-memory comparison only. Never log the roster, binding or incident details.
    def check_seat():
        listed = operator("admin", "list").decode().splitlines()
        require([line.split("\t", 1)[0] for line in listed if "\t" in line] == [principal], "expected sole admin")
        binding = sql("PREPARE binding(uuid) AS SELECT b.subject_id FROM principal_bindings b "
                      "JOIN moderation_admin_seats s USING (principal_id) "
                      "WHERE b.authority='vink-identity' AND b.principal_id=$1; "
                      f"EXECUTE binding('{uuid.UUID(principal)}');", cfg["admin_app"])
        require(binding == subject, "subject mismatch")

    check_seat()
    staff = {}
    http(staff, STAFF + "/auth/login", 202, dict(email=email, password=PASSWORD))
    http(staff, STAFF + "/auth/sign-in/complete", 200, dict(code=code))
    require(http(staff, STAFF + "/auth/session", 200, method="GET")["state"] == "active", "Staff session missing")
    require(http(owner, AUTH + "/session", 200, method="GET")["state"] == "active", "Product session missing")
    if cfg["recovery_drill"]:
        control, _ = register("control.1470@vi-du.vn", "control_1470")
        _, codes = enroll(control)

    def command(target, reason="INC-1470", good=True):
        args = ["account", "remove-two-factor", target]
        if reason is not None:
            args += ["--reason", reason]
        result = sp.run([BIN / "vink-identity", *args], env=dict(ENV, VINK_IDENTITY_DATABASE_URL=cfg["identity"]),
                        capture_output=True, timeout=15)
        text = (result.stdout + result.stderr).decode()
        require((result.returncode == 0) == good and not any(s in text for s in
                (target, email, "INC-1470", "vink_c1.", "vink_s1_")), "operator response or privacy")
        return text

    for target in [str(uuid.uuid4()), "invalid-id", principal]:
        command(target, good=False)
    for reason in [None, "   ", "INC-1470\n", "x" * 101]:
        command(subject, reason=reason, good=False)
    require(sql("SELECT count(*) FROM factor_removal_audit") == "0" and
            sql(f"SELECT count(*) FROM account_totp WHERE account_id='{subject}'") == "1" and
            sql(f"SELECT count(*) FROM sessions WHERE account_id='{subject}' AND revoked_at IS NULL") == "2",
            "bad operator input mutated account")
    result = command(subject)
    audit = sql(f"SELECT id FROM factor_removal_audit WHERE account_id='{subject}' AND reason='INC-1470' "
                f"AND operator_uid={os.geteuid()} AND sessions_revoked=2")
    require(audit and f"audit {audit}; 2 session(s) revoked" in result and "nothing changed" in command(subject),
            "audit or retry")
    for table in ("account_totp", "account_recovery_codes", "second_factor_challenges", "sessions"):
        more = " AND revoked_at IS NULL" if table == "sessions" else ""
        require(sql(f"SELECT count(*) FROM {table} WHERE account_id='{subject}'{more}") == "0", "operator incomplete")
    awaited("SELECT count(*) FROM security_notices WHERE event='operator_removed' AND delivered", cfg["admin"])
    require(sql("SELECT count(*) FROM factor_removal_audit") == "1" and
            sql("SELECT count(*) FROM security_notices WHERE event='operator_removed'") == "1", "duplicate audit or mail")
    require(sum("X-Vink-Purpose: operator_removed" in f.read_text() and f.read_text().startswith("To: " + email + "\n")
                for f in outbox.glob("*.txt")) == 1, "operator notification missing")
    require(http(owner, AUTH + "/session", 200, method="GET")["state"] == "anonymous", "Product session survived")
    require(http(staff, STAFF + "/auth/session", 200, method="GET")["state"] == "anonymous", "Staff session survived")
    check_seat()
    if cfg["recovery_drill"]:
        require(http(control, FACTOR, 200, method="GET")["remaining"] == 10, "control account changed")
        http(control, FACTOR + "/disable", 204, dict(password=PASSWORD, factor=backup(codes[0])))
        print("PASS separate enrolled control retained session, factor and ten codes")
    http({}, AUTH + "/login", 200, dict(email=email, password=PASSWORD))
    staff = {}
    challenge = http(staff, STAFF + "/auth/login", 202, dict(email=email, password=PASSWORD))
    require("methods" not in challenge, "Staff email challenge missing")
    http(staff, STAFF + "/auth/sign-in/complete", 200, dict(code=mail(staff["__Host-vink_staff_sign_in"])))
    require(http(staff, STAFF + "/auth/session", 200, method="GET")["state"] == "active", "Staff re-entry")
    operator("admin", "remove", principal, "Kết thúc diễn tập")
    print("PASS sole Admin roster, subject, 7 refusals, Product + Staff revocation, UID audit, idempotent retry, one notice, re-entry")


def previous_release(jar, code):
    # Exact immediate predecessor built from the PR base, including its TOTP key ring.
    with identity(previous=True), app():
        first()
        http(jar, REC + "/complete", 503, code)
        require(sql("SELECT count(*) FROM factor_recoveries") == "1", "old binary modified recovery")
    name = "vink_verify_api_restore_" + uuid.uuid4().hex[:12]
    dump = pg(cfg["admin"], "pg_dump")
    sql(f"CREATE DATABASE {name} TEMPLATE template0")
    db = cfg["admin"].rsplit("/", 1)[0] + "/" + name
    try:
        pg(db, "psql", "-Xq", "-v", "ON_ERROR_STOP=1", data=dump)
        require(sql("SELECT count(*) FROM factor_recoveries", db) == "1", "dump did not restore request")
        before = "SELECT count(*) FROM account_totp"
        factors = sql(before, db)
        require(int(factors) > 0, "snapshot not enrolled")
        sql(REC_DOWN.read_text(), db)
        require(sql("SELECT to_regclass('factor_recoveries') IS NULL", db) == "t"
                and sql(before, db) == factors, "rollback changed enrollment")
        result = sp.run([BIN / "vink-identity", "migrate"], capture_output=True, timeout=60,
                        env=dict(ENV, VINK_IDENTITY_MIGRATE_DATABASE_URL=cfg["migrator"].rsplit("/", 1)[0] + "/" + name))
        require(result.returncode == 0 and sql("SELECT count(*) FROM factor_recoveries", db) == "0"
                and sql(before, db) == factors, "upgrade revived request")
        with identity(database=cfg["identity"].rsplit("/", 1)[0] + "/" + name), app():
            first()
    finally:
        sql(f"DROP DATABASE {name}")
    print("PASS previous Identity enforces pending, no recovery, snapshot restore, rollback and re-upgrade")


def recovery_check():
    global PROXY_PEER
    PROXY_PEER = "203.0.113.147"
    with identity(), app(enabled=True):
        owner, member = register(MEMBER, "recovery_1470")
        missing, wrong = [], []
        http({}, REC + "/requests", 409, {"code": "000000"}, compare=missing)
        _, admin_codes = enroll(owner)
        http({}, REC + "/requests", 409, {"code": "000000"}, compare=missing)
        subject = sql(f"SELECT account_id FROM account_emails WHERE address='{MEMBER}'")
        jar = open_recovery(wrong)
        http({}, REC + "/requests", 409, {"code": "000000"}, compare=missing)
        require(missing[0] == missing[1] == missing[2], "pending proof disclosed enrollment or request")
        awaited("SELECT count(*) FROM security_notices WHERE event='recovery_requested' AND delivered", cfg["admin"])
        text = next(f.read_text() for f in outbox.glob("*.txt") if "X-Vink-Purpose: recovery_requested" in f.read_text())
        link = next(line for line in text.splitlines() if line.startswith(origin + "/"))
        require("?" not in link and link.count("#") == 1, "cancel link is not fragment-only")
        key = remember(link.split("#")[1])
        http({}, REC + "/cancel", 405, method="GET")
        require(http(jar, REC, 200, method="GET")["outcome"] == "active", "GET cancelled recovery")
        http({}, REC + "/cancel", 204, {"cancel_key": key})
        require(http(owner, REC, 200, method="GET")["outcome"] == "absent", "cancel did not close request")
        open_recovery()
        dispatch_started = time.monotonic()
        sql("UPDATE factor_recoveries SET requested_at=clock_timestamp()-interval '144 hours';"
            "UPDATE security_notices SET created_at=created_at-interval '144 hours',due_at=clock_timestamp() "
            "WHERE event='recovery_reminder' AND finished_at IS NULL")
        awaited("SELECT count(*) FROM security_notices WHERE event='recovery_reminder' AND delivered "
                "AND first_attempt_at+interval '23 hours'>clock_timestamp()", cfg["admin"])
        print(f"PASS scheduled dispatch observed in {(time.monotonic()-dispatch_started)*1000:.0f} ms including scratch SQL and polling")
        day_seven()
        jar = first()
        code = recovery_code(jar)
        wrong_code(jar, code, wrong)
        require(wrong[0] == wrong[1], "wrong email code disclosed active request")
        print("PASS same no-proof and wrong-code responses, day-six reminder after delayed first claim")
        operator("admin", "add", member, "Cấp ghế trước khi hoàn tất")
        require(sql("SELECT count(*) FROM factor_recoveries") == "0", "grant left recovery active")
        http(jar, REC + "/complete", 409, code)
        http(first(), REC + "/challenges", 409)
        admin_drill(member, subject, MEMBER, owner, admin_codes[0])
        print("PASS request, scanner GET, fragment cancel, re-request, grant first, denial for Admin")
    with identity(), app(enabled=True, json_rpc=True):
        owner = {}
        http(owner, AUTH + "/login", 200, dict(email=MEMBER, password=PASSWORD))
        enroll(owner)
        operator("principal", "suspend", member, "Thử khôi phục")
        open_recovery()
        day_seven()
        jar = first()
        code = recovery_code(jar)
    if cfg["recovery_drill"]:
        previous_release(jar.copy(), code)
    with identity(), app(enabled=True):
        before = time.monotonic()
        http(jar, REC + "/complete", 204, code)
        print(f"PASS unblocked recovery completion HTTP + RPC + commits in {(time.monotonic()-before)*1000:.0f} ms")
        require(not jar, "completion returned credentials")
        http({}, AUTH + "/login", 403, dict(email=MEMBER, password=PASSWORD))
        operator("principal", "reinstate", member)
        http(owner, AUTH + "/login", 200, dict(email=MEMBER, password=PASSWORD))
        print("PASS suspended member, no rights restored, fresh login after explicit reinstatement")
        enroll(owner)
        open_recovery()
        day_seven()
        jar = first()
        grant_race(member, jar, recovery_code(jar))
        http({}, AUTH + "/login", 200, dict(email=MEMBER, password=PASSWORD))
        print("PASS member request, fresh proof, complete, password-only login")
        awaited("SELECT count(*) FROM security_notices WHERE finished_at IS NULL", cfg["admin"], "0")
    PROXY_PEER = None


def run(issuer):
    global PROXY_PEER
    client_secret = ring.parent / "google"
    client_secret.write_text(remember(issuer["client_secret"]))
    endpoint = f"http://127.0.0.1:{issuer['port']}"
    google = dict(VINK_IDENTITY_GOOGLE_CLIENT_ID=issuer["client_id"],
                  VINK_IDENTITY_GOOGLE_CLIENT_SECRET_FILE=str(client_secret),
                  VINK_IDENTITY_GOOGLE_REDIRECT_URI=issuer["redirect_uri"],
                  VINK_IDENTITY_GOOGLE_FIXTURE_TOKEN_URL=endpoint + "/token",
                  VINK_IDENTITY_GOOGLE_FIXTURE_JWKS_URL=endpoint + "/jwks")
    ring.write_text("1:" + remember(base64.b64encode(os.urandom(32)).decode()) + "\n")
    with identity(google), app(enabled=True):
        jar, principal = register(EMAIL, "hai_buoc_1468")
        operator("admin", "add", principal, "Thử hai bước")
        remember(http(jar, FACTOR + "/setup", 200, dict(password=PASSWORD))["key"])
        http(jar, FACTOR + "/setup", 204, method="DELETE")
        key, codes = enroll(jar)
        http(jar, AUTH + "/session", 204, method="DELETE")
        password(jar)
        skew = dict(method="totp", code=totp(key, 3))
        http(jar, FACTOR + "/sign-in/complete", 422, skew, error="code_rejected")
        complete(jar, dict(method="totp", code=totp(key, 1)))
        prior = jar.copy()
        if cfg["drill"]:
            dump = pg(cfg["admin"], "pg_dump")
        http(jar, AUTH + "/sign-in/challenges", 202, dict(email=EMAIL))
        otp = mail(jar["__Host-vink_sign_in"])
        pending(jar, http(jar, AUTH + "/sign-in/complete", 202, {"code": otp}))
        require(http(prior, AUTH + "/session", 200, method="GET")["state"] == "active", "prior session lost")
        complete(jar, backup(codes[0].upper()))
        require(http(prior, AUTH + "/session", 200, method="GET")["state"] == "anonymous", "prior session active")
        if cfg["drill"]:
            require(sql("SELECT count(*) FROM account_recovery_codes WHERE used_at IS NULL") == "9",
                    "missing post-backup use")
        google_login(issuer, False, codes[1])
        jar = google_login(issuer, True, codes[2])
        print("PASS enrollment, logout, clock skew, password, email, Google link and callback, next, session replacement")
        operator("principal", "suspend", principal, "Thử đình chỉ")
        denied = {}
        password(denied)
        before = sql("SELECT count(*) FROM sessions WHERE revoked_at IS NULL")
        http(denied, FACTOR + "/sign-in/complete", 403, backup(codes[3]))
        require(SESSION not in denied and before == sql("SELECT count(*) FROM sessions WHERE revoked_at IS NULL"),
                "suspended account kept a new session")
        operator("principal", "reinstate", principal)
        new = http(jar, FACTOR + "/recovery-codes/regenerate", 200,
                   dict(password=PASSWORD, factor=backup(codes[4])))["recovery_codes"]
        require(len(set(new)) == 10 and set(new).isdisjoint(codes), "regeneration")
        MARKERS.update(new)
        staff_checks(principal, new)
        if cfg["drill"]:
            control_email = "control.1468@vi-du.vn"
            control, control_id = register(control_email, "mau_1468")
    if cfg["drill"]:
        restore(dump, codes[0])
        PROXY_PEER = "198.51.100.146"
        compatibility(control, control_id, control_email)
        PROXY_PEER = None
    with ring.open("a") as keys:
        keys.write("2:" + remember(base64.b64encode(os.urandom(32)).decode()) + "\n")
    with identity(), app(enabled=True):
        rotated = http(jar, FACTOR + "/setup", 200, dict(password=PASSWORD, factor=backup(new[3])))
        new_key = remember(rotated["key"])
        http(jar, FACTOR + "/setup/confirm", 204, dict(code=totp(new_key)))
        require(http(jar, FACTOR, 200, method="GET")["remaining"] == 6, "rotation changed codes")
        require(sql("SELECT key_version FROM account_totp") == "2", "key rollover")
        # Exercise an enrolled Staff account with an authenticator as well as a backup.
        extra = "xoa.1468@vi-du.vn"
        owner, extra_id = register(extra, "xoa_1468")
        operator("admin", "add", extra_id, "Thử ứng dụng")
        responses = []
        for email in [EMAIL, extra, "khong.co.1468@vi-du.vn"]:
            http({}, AUTH + "/login", 401, dict(email=email, password=REPLACEMENT),
                 error="invalid_credentials", compare=responses)
        require(responses[0] == responses[1] == responses[2], "password rejection disclosed account state")
        print("PASS equal wrong password headers and body for enrolled, ordinary and unknown")
        other_key, other_codes = enroll(owner)
        staff = {}
        result = http(staff, STAFF + "/auth/login", 202, dict(email=extra, password=PASSWORD))
        require(result["methods"] == METHODS, "Staff TOTP methods")
        http(staff, STAFF + "/auth/sign-in/complete", 200, dict(code=totp(other_key)))
        operator("admin", "remove", extra_id, "Đã thử")
        deletion = dict(method="password", operation_id=str(uuid.uuid4()), password=PASSWORD)
        http(owner, AUTH + "/account-deletion/confirm", 422, deletion, error="code_rejected")
        http(owner, AUTH + "/account-deletion/confirm", 200, dict(deletion, factor=backup(other_codes[0])))
        print("PASS Staff TOTP and deletion requires second factor")
    # Kill neither the App nor the caller's cookie on an unavailable socket.
    with app():
        retry = {}
        with identity():
            password(retry)
        first = retry.copy()
        http(retry, FACTOR + "/sign-in/complete", 503, backup(new[6]), error="dependency_unavailable")
        require(retry == first and SESSION not in retry, "transport failure dropped or granted credentials")
        with identity():
            complete(retry, backup(new[6]))
            password(retry)
            waiting = {PENDING: retry[PENDING]}
            http(retry, AUTH + "/session", 204, method="DELETE")
            require(not retry, "logout kept pending or active session")
            http(waiting, FACTOR + "/sign-in/complete", 409, backup(new[7]), error="challenge_closed")
            print("PASS real socket outage, retry and logout cancellation")
    # Advance only the scratch mailbox's rate window. No service clock changes.
    sql(f"UPDATE email_challenges SET created_at=created_at-interval '16 minutes' WHERE address='{EMAIL}'")
    with identity(reset=True), app(reset=True):
        guest = {}
        reset = http(guest, AUTH + "/password/reset/challenges", 202, dict(email=EMAIL))
        otp = mail(guest["__Host-vink_reset"])
        http(guest, AUTH + "/password/reset/complete", 204,
             dict(request_id=reset["request_id"], operation_id=str(uuid.uuid4()), code=otp, password=REPLACEMENT))
    with identity(), app(json_rpc=True):
        jar = {}
        password(jar, REPLACEMENT)
        complete(jar, backup(new[4]))
        require(not http(jar, FACTOR, 200, method="GET")["setup_available"], "flag default")
        http(jar, FACTOR + "/setup", 404, dict(password=REPLACEMENT))
        http(jar, FACTOR + "/disable", 204, dict(password=REPLACEMENT, factor=backup(new[5])))
        require(http(jar, FACTOR, 200, method="GET")["enabled_at"] is None, "disable")
        http(jar, AUTH + "/account-deletion/confirm", 200,
             dict(method="password", operation_id=str(uuid.uuid4()), password=REPLACEMENT))
        print("PASS rotation, reset fixture, JSON RPC enforced with setup off, disable, deletion")
        for _ in range(100):
            if sql("SELECT count(*) FROM security_notices WHERE finished_at IS NULL") == "0":
                break
            time.sleep(.1)
    recovery_check()
    if cfg["drill"]:
        down(False)
        require(sql("SELECT to_regclass('account_totp') IS NULL") == "t", "down migration")
        with identity(old=True), app():
            ordinary(control, control_id, control_email)
        result = sp.run([BIN / "vink-identity", "migrate"], capture_output=True, timeout=60,
                        env=dict(ENV, VINK_IDENTITY_MIGRATE_DATABASE_URL=cfg["migrator"]))
        require(result.returncode == 0 and sql("SELECT to_regclass('account_totp') IS NOT NULL") == "t",
                "up migration")
        print("PASS offline downgrade, legacy auth, upgrade")


if __name__ == "__main__":
    os.umask(0o077)
    cfg = json.load(sys.stdin)
    for field in ("app", "identity", "admin", "admin_app", "migrator"):
        parsed = url.urlsplit(cfg[field])
        require(parsed.hostname in ("127.0.0.1", "localhost", "::1")
                and parsed.path in ("/vink_verify_api_app", "/vink_verify_api_identity"), "scratch only")
    try:
        with tempfile.TemporaryDirectory(dir=cfg["dir"]) as private:
            ring = Path(private) / "keys"
            outbox = Path(private) / "outbox"
            outbox.mkdir()
            with process(BIN / "examples/google-fixture-issuer", {}, issuer=True) as fixture:
                run(json.loads(fixture.stdout.readline()))
        for log in LOGS:
            content = log.read_text()
            for marker in MARKERS:
                # Numeric timestamps may contain a short code as a substring.
                if marker.isdigit() and len(marker) == 6:
                    require(not re.search(r"(?<!\d)" + marker + r"(?!\d)", content), "code in service logs")
                else:
                    require(marker not in content, "secret in service logs")
        print("PASS curl lifecycle and secret scan")
    except Exception as exc:
        # Never print transport exceptions, cookies, mail, payloads, DSNs or command output.
        frame = exc.__traceback__
        while frame.tb_next and frame.tb_next.tb_next:
            frame = frame.tb_next
        reason = str(exc) if type(exc) is RuntimeError else type(exc).__name__
        print(f"FAIL two-factor at line {frame.tb_lineno}: {reason}", file=sys.stderr)
        sys.exit(1)
