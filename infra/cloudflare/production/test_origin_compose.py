import json
import os
import subprocess
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

import maintenance as m
from test_release import A, B, spec

FILES = ["services/postgres/compose.yaml", "infra/production/compose.yaml",
         "infra/production/auth-resend.compose.yaml", "infra/production/auth-google.compose.yaml"]
ENV = b"VINK_PROD_AUTH_SIGN_IN=enabled\nVINK_PROD_AUTH_GOOGLE=enabled\n"


def unit(files):
    return "podman compose " + " ".join(f"-f {m.CURRENT / path}" for path in files)


def flags():
    return {
        "app": {"VINK_AUTH_SIGN_IN": "enabled", "VINK_AUTH_GOOGLE": "enabled"},
        "worker": {"VINK_AUTH_SIGN_IN": "disabled"},
        "identity": {"VINK_IDENTITY_AUTHORITY": "native", "VINK_IDENTITY_MAIL_TRANSPORT": "resend-api",
                     "VINK_IDENTITY_GOOGLE_REALM": "prod", "VINK_IDENTITY_GOOGLE_PROXY": "http://vink-google-egress:3128",
                     "VINK_IDENTITY_GOOGLE_CLIENT_SECRET_FILE": "/run/vink-google/client.json"},
    }


class Topology(unittest.TestCase):
    def test_exact_unit_labels_and_flags(self):
        files = m.startup_files(unit(FILES))
        label = ",".join(str(m.CURRENT / path) for path in FILES)
        labels = dict.fromkeys(flags(), label)
        self.assertEqual(m.observed_overlay(files, labels, flags(), ENV), FILES)
        disabled = flags()
        disabled["app"]["VINK_AUTH_GOOGLE"] = "disabled"
        self.assertEqual(m.observed_overlay(files, labels, disabled, ENV.splitlines()[0]), FILES)
        for paths in (FILES[:2] + FILES[3:], FILES[:2] + FILES[2:][::-1], FILES[:3] + ["other.yaml"],
                      FILES + FILES[3:], FILES[:3] + FILES[2:3]):
            with self.subTest(paths=paths), self.assertRaisesRegex(ValueError, "startup Compose"):
                m.startup_files(unit(paths))
        for extra in (" --file=/unexpected", " -f/extra", " --file /extra", " -f"):
            with self.subTest(extra=extra), self.assertRaises(ValueError):
                m.startup_files(unit(FILES) + extra)
        for service in labels:
            with self.subTest(service=service), self.assertRaisesRegex(ValueError, "Compose labels"):
                m.observed_overlay(files, labels | {service: label.rsplit(",", 1)[0]}, flags(), ENV)
        for service, key, value in (
                ("app", "VINK_AUTH_GOOGLE", "disabled"), ("worker", "VINK_AUTH_GOOGLE", "enabled"),
                ("identity", "VINK_IDENTITY_GOOGLE_REALM", "test"),
                ("identity", "VINK_IDENTITY_GOOGLE_PROXY", "http://vink-resend-egress:3128"),
                ("identity", "VINK_IDENTITY_GOOGLE_CLIENT_SECRET_FILE", "/run/vink-resend/api-key")):
            wrong = flags()
            wrong[service][key] = value
            with self.subTest(key=key), self.assertRaises(ValueError):
                m.observed_overlay(files, labels, wrong, ENV)
        for env in (b"", ENV + b"VINK_PROD_AUTH_GOOGLE=disabled\n", ENV.replace(b"enabled", b"invalid")):
            with self.assertRaises(ValueError):
                m.observed_overlay(files, labels, flags(), env)

    def test_base_and_resend_do_not_accept_google_settings(self):
        for files in (FILES[:2], FILES[:3]):
            with self.subTest(files=files):
                labels = dict.fromkeys(flags(), ",".join(str(m.CURRENT / path) for path in files))
                live = flags()
                live["app"] = {"VINK_AUTH_SIGN_IN": "disabled"}
                live["identity"] = {} if files == FILES[:2] else {
                    "VINK_IDENTITY_AUTHORITY": "native", "VINK_IDENTITY_MAIL_TRANSPORT": "resend-api"}
                self.assertEqual(m.observed_overlay(files, labels, live, b""), files)
                live["identity"]["VINK_IDENTITY_GOOGLE_REALM"] = "prod"
                with self.assertRaisesRegex(ValueError, "Google settings"):
                    m.observed_overlay(files, labels, live, b"")

    def setUp(self):
        root = Path(self.enterContext(TemporaryDirectory())).resolve()
        for key, path in (("RELEASES", root), ("CURRENT", root / "current"), ("ENV", root / "release.env"),
                          ("BACKUPS", root), ("GUARD", root / "guard")):
            self.enterContext(patch.object(m, key, path))
        for rev in (A, B):
            for path in FILES:
                manifest = root / rev / path
                manifest.parent.mkdir(exist_ok=True, parents=True)
                manifest.write_text("fixture")
        m.CURRENT.symlink_to(root / A)
        self.origin = m.Origin.__new__(m.Origin)
        self.origin.old, self.origin.new = A, B
        self.origin.owners = m.OWNERS
        self.origin.names = {db: (db + "_saved", db + "_failed") for db in m.OWNERS}
        self.origin.before = {"vink": {"1": "app"}, "vink_identity": {"1": "identity"}}
        self.origin.after = self.origin.before | {"vink_identity": {"1": "identity", "20261223000000": "bot"}}
        self.origin.old_images, self.origin.spec = spec(A)["images"], spec(B)
        self.origin.work, self.origin.state_path = root, root / "state.json"
        m.ENV.write_bytes(ENV + "".join(f"VINK_PROD_{key}_IMAGE={self.origin.old_images[image]}\n"
                                       for key, image in m.SERVICES.values()).encode())
        (root / "release-before.env").write_bytes(m.ENV.read_bytes())
        self.enterContext(patch.object(m, "boot_fence"))
        self.enterContext(patch.dict(m.os.environ))

    def test_resume_open_and_rollback_keep_google_and_fence_until_ready(self):
        for mode, phase, done, rev in (("open", "opening", "opened", B),
                                      ("rollback", "rollback_opening", "rolled_back", A)):
            with self.subTest(mode=mode):
                m.CURRENT.unlink()
                m.CURRENT.symlink_to(m.RELEASES / A)
                m.GUARD.write_text(B)
                state = self.origin.state_key({}) | {"overlay": FILES, "databases": {"vink": [1, 2], "vink_identity": [3, 4]}}
                m.write_state(self.origin.state_path, state, phase)

                def read(command, rev=rev):
                    if command[0] == "systemctl":
                        return unit(FILES)
                    return rev if "rev-parse" in command else ""

                expected = self.origin.before if mode == "rollback" else self.origin.after
                oids = ({"vink": 2, "vink_failed": 1, "vink_identity": 4, "vink_identity_failed": 3}
                        if mode == "rollback" else {"vink": 1, "vink_saved": 2, "vink_identity": 3, "vink_identity_saved": 4})
                with patch.object(self.origin, "db_oids", return_value=oids) as observed, \
                        patch.object(self.origin, "ledger", side_effect=expected.__getitem__), \
                        patch.object(m, "readback", side_effect=read), \
                        patch.object(self.origin, "observe", side_effect=[False, False, False, True]), \
                        patch.object(m.subprocess, "run") as run:
                    observed.return_value = oids | {"vink_identity": 99}
                    with self.assertRaisesRegex(ValueError, "database identities changed"):
                        self.origin.operate(mode, {})
                    run.assert_not_called()
                    self.origin.observe.assert_not_called()
                    self.assertTrue(m.GUARD.exists())
                    observed.return_value = oids
                    with self.assertRaisesRegex(ValueError, "readiness"):
                        self.origin.operate(mode, {})
                    self.assertTrue(m.GUARD.exists())
                    self.assertEqual(json.loads(self.origin.state_path.read_bytes())["phase"], phase)
                    self.origin.operate(mode, {})
                    self.assertEqual(run.call_count, 2)
                    self.assertTrue(all(call.args[-1] == FILES for call in self.origin.observe.call_args_list))
                    for call in run.call_args_list:
                        argv = call.args[0]
                        self.assertEqual([argv[i + 1] for i, arg in enumerate(argv) if arg == "-f"],
                                         [str(m.CURRENT / path) for path in FILES])
                self.assertEqual(m.CURRENT.resolve(), m.RELEASES / rev)
                self.assertFalse(m.GUARD.exists())
                self.assertEqual(json.loads(self.origin.state_path.read_bytes())["phase"], done)

    def test_resume_refuses_changed_bot_schema_before_compose(self):
        for mode, phase, rev, drift in (("rollback", "rollback_opening", A, self.origin.after),
                                        ("open", "opening", B, self.origin.before)):
            with self.subTest(mode=mode):
                m.GUARD.write_text(B)
                state = self.origin.state_key({}) | {"overlay": FILES}
                m.write_state(self.origin.state_path, state, phase)
                with patch.object(m, "readback", side_effect=[unit(FILES), unit(FILES), rev, "", unit(FILES), unit(FILES)]), \
                        patch.object(self.origin, "ledger", side_effect=drift.__getitem__), \
                        patch.object(self.origin, "observe", side_effect=[False, True]), \
                        patch.object(m.subprocess, "run") as run:
                    with self.assertRaisesRegex(ValueError, "vink_identity migration history differs"):
                        self.origin.operate(mode, {})
                    run.assert_not_called()
                    self.origin.observe.assert_not_called()
                self.assertTrue(m.GUARD.exists())
                self.assertEqual(json.loads(self.origin.state_path.read_bytes())["phase"], phase)
                self.assertEqual(m.CURRENT.resolve(), m.RELEASES / A)

    def test_reject_drift_before_restart(self):
        m.GUARD.write_text(B)
        state = self.origin.state_key({}) | {"overlay": FILES}
        m.write_state(self.origin.state_path, state, "opening")
        for start, stop in [(FILES[:3], FILES[:3]), (FILES, FILES[:3]), (FILES, FILES)]:
            if stop == FILES:
                (m.RELEASES / A / FILES[-1]).unlink()
            with patch.object(m, "readback", side_effect=[unit(start), unit(stop)]), \
                    patch.object(m.subprocess, "run") as run, self.assertRaisesRegex(ValueError, "Compose"):
                self.origin.operate("open", {})
            run.assert_not_called()
            self.assertTrue(m.GUARD.exists())
            self.assertEqual(m.CURRENT.resolve(), m.RELEASES / A)

    def test_legacy_journals_cannot_request_other_files(self):
        for legacy, count in ((False, 2), (True, 3)):
            self.assertEqual(self.origin.compose(legacy), self.origin.compose(FILES[:count]))
        for invalid in (1, None, FILES[:2] + [FILES[3]], FILES + ["unexpected"]):
            with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                self.origin.compose(invalid)

    def test_origin_entrypoint_plan_backup_and_restart(self):
        # Only remap the host paths in temporary copies. No test path override in production.
        root = m.RELEASES
        source = Path(__file__).parent
        for name in ("origin.sh", "maintenance.py", "artifacts.py"):
            code = (source / name).read_text()
            for path, local in (("/opt/vink-prod/releases", root), ("/opt/vink-prod/current", m.CURRENT),
                                ("/etc/vink-prod/release.env", m.ENV), ("/var/lib/vink-production-release", root)):
                code = code.replace(path, str(local))
            (root / name).write_text(code.replace('RELEASES.parent / "current"', 'RELEASES / "current"'))
        for rev in (A, B):
            for owner in ("vink-app", "vink-identity"):
                (root / rev / "services" / owner / "migrations").mkdir(parents=True)
        m.ENV.write_bytes(m.ENV.read_bytes() + b"VINK_PROD_PLATFORM=linux/amd64\n")

        def stub(name, body):
            path = root / name
            path.write_text("#!/bin/sh\nset -eu\n" + body)
            path.chmod(0o700)

        stub("git", 'if [ "$3" = rev-parse ]; then basename "$(realpath "$2")"; fi')
        stub("systemctl", 'echo "$UNIT"')
        stub("mv", """python3 -c 'import os,sys; os.replace(*sys.argv[1:])' "$2" "$3" """)
        stub("podman", """
case "$*" in
    ps*service=identity) echo aaaaaaaaaaaa ;;
    ps*service=app) echo bbbbbbbbbbbb ;;
    ps*service=worker) echo cccccccccccc ;;
    inspect*config_files*) echo "$LABEL" ;;
    inspect*Config.Env*aaaaaaaaaaaa) echo "$IDENTITY" ;;
    inspect*Config.Env*bbbbbbbbbbbb) echo "$APP" ;;
    inspect*Config.Env*cccccccccccc) echo "$WORKER" ;;
    inspect*Running*) echo true ;;
    inspect*revision*) basename "$(realpath current)" ;;
    inspect*Image*|image*inspect*) echo image ;;
    compose*) echo "$*" >> calls ;;
    *) exit 2 ;;
esac
""")

        def invoke(mode, expected=FILES):
            settings = {service.upper(): "\n".join(f"{key}={value}" for key, value in values.items())
                        for service, values in flags().items()}
            env = dict(settings, PATH=f"{root}:{os.environ['PATH']}", UNIT=unit(FILES),
                       LABEL=",".join(str(m.CURRENT / path) for path in FILES))
            return subprocess.run(["bash", "origin.sh", mode, A, B, *self.origin.old_images.values(),
                                   "linux/amd64", "same", "", ",".join(expected)], env=env, cwd=root,
                                  text=True, capture_output=True, check=False)

        plan = invoke("plan")
        self.assertEqual(plan.returncode, 0, plan.stderr)
        self.assertIn("release Compose files changed", invoke("plan", FILES[:3]).stderr)
        google = root / B / FILES[-1]
        google.write_text("changed overlay")
        changed = invoke("plan")
        self.assertNotEqual(changed.returncode, 0)
        self.assertIn("VINK_VERIFIED_BACKUP", changed.stderr)
        google.unlink()
        self.assertIn("missing or unsafe Compose", invoke("plan").stderr)
        self.assertFalse((root / "calls").exists())
        google.write_text("fixture")
        token_sql = root / B / "services/vink-identity/migrations/20261223000000_automation_tokens.sql"
        token_sql.write_text("bot")
        for mode in ("plan", "apply"):
            self.assertNotEqual(invoke(mode).returncode, 0)
            self.assertFalse((root / "calls").exists())
            self.assertEqual(m.CURRENT.resolve(), root / A)
        token_sql.unlink()
        applied = invoke("apply")
        self.assertEqual(applied.returncode, 0, applied.stderr)
        calls = (root / "calls").read_text().splitlines()
        self.assertIn(" up -d ", calls[0])
        self.assertEqual(len(calls), 3)
        for call in calls:
            self.assertIn(unit(FILES).removeprefix("podman compose ") + " ", call)
