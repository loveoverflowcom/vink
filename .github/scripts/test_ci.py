import io
import json
import os
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from ci import (
    COMPLETE, FULL, WEB_GROUPS, FullVerification, diff_base, lane_commands, last_green_push,
    plan_workflow, run_lane, with_full_baseline,
)


BASE = "a" * 40
HEAD = "b" * 40


def plan(path, *selectors):
    return {
        "schema_version": 1,
        "scope": "committed",
        "base": BASE,
        "merge_base": BASE,
        "head": HEAD,
        "plan_id": "3" * 16,
        "unknown": [],
        "fallback": {},
        "paths": [path],
        "status": "NOT_RUN",
        "checks": [{"args": selector.split()} for selector in selectors],
    }


class LaneSelection(unittest.TestCase):
    def selected(self, value):
        commands = lane_commands(value, BASE, HEAD)
        self.assertEqual(set(commands), set(FULL))
        return {lane: args for lane, args in commands.items() if args}

    def test_docs_only(self):
        self.assertEqual(
            self.selected(plan("docs/README.md", "verify static docs")),
            {"quick": [["verify", "static", "docs"]]},
        )

    def test_rust_selectors_preserve_flags_and_test_target_and_skip_kani(self):
        self.assertEqual(
            self.selected(plan(
                "services/vink-app/src/domain/discussion/reaction.rs",
                "verify check app --target api",
                "verify unit app --test document_budget",
                "verify kani",
            )),
            {
                "quick": [
                    ["verify", "check", "app", "--target", "api"],
                    ["verify", "unit", "app", "--test", "document_budget"],
                ],
            },
        )

    def test_web_and_preview_use_independent_jobs(self):
        self.assertEqual(
            self.selected(plan(
                "packages/ui-system/patterns/leptos/patterns.css",
                "verify web --scenario standalone",
                "verify preview",
            )),
            {
                "web": [["verify", "web", "--scenario", "standalone"]],
                "ui_preview": [["ui-preview", "leptos", "verify"]],
            },
        )

    def test_web_batch_preserves_every_selector_and_profile_with_full_baseline(self):
        commands = [
            "verify web",
            "verify web --scenario account-deletion --scenario admin-analytics "
            "--scenario collections --scenario evaluator-message --scenario moderator-review "
            "--scenario reputation --scenario taxonomy-playground",
            "verify web --scenario standalone",
            "verify web --scenario perf-baseline --scenario return-position --release",
        ]
        scoped = lane_commands(plan("apps/vink-web/e2e/browser-smoke.mjs", *commands), BASE, HEAD)
        expected = [command.split() for command in commands]
        self.assertEqual(scoped["web"], expected)
        self.assertEqual(with_full_baseline(scoped)["web"], [["verify", "admin"], *expected])

    def test_admin_verify_runs_on_web_lane(self):
        self.assertEqual(
            self.selected(plan(
                "apps/vink-admin-web/src/lib.rs",
                "verify unit admin",
                "verify admin",
            )),
            {
                "quick": [["verify", "unit", "admin"]],
                "web": [["verify", "admin"]],
            },
        )

    def test_api_verify_selectors_route_to_quick_and_postgres(self):
        self.assertEqual(
            self.selected(plan(
                "services/vink-app/contracts/http/v1/fixtures/auth.login.request.json",
                "verify static api",
                "verify api contract",
                "verify api pg --domain auth",
                "verify api live --scenario staff-session",
            )),
            {
                "quick": [
                    ["verify", "static", "api"],
                    ["verify", "api", "contract"],
                ],
                "postgres": [
                    ["verify", "api", "pg", "--domain", "auth"],
                    ["verify", "api", "live", "--scenario", "staff-session"],
                ],
            },
        )

    def test_risky_or_missing_input_chooses_full(self):
        for value in (
            plan(".github/workflows/ci.yml", "verify static repo"),
            plan("xtask/src/changed/graph.rs", "verify unit xtask"),
            plan("docs/README.md"),
            plan("docs/README.md", "verify unmapped"),
            {**plan("Cargo.lock"), "fallback": {"workspace": ["Cargo.lock"]}},
            {**plan("unknown"), "unknown": ["unknown"]},
            {**plan("docs/README.md", "verify static docs"), "head": BASE},
        ):
            with self.subTest(value=value), self.assertRaises(FullVerification):
                self.selected(value)

    def test_full_event_requests(self):
        for event_name in ("schedule", "workflow_dispatch"):
            with self.subTest(event_name=event_name), self.assertRaises(FullVerification):
                diff_base(event_name, {}, HEAD)

    def test_full_baseline_never_drops_scoped_opt_ins(self):
        scoped = lane_commands(plan(
            "apps/vink-web/e2e/fixtures/web-perf-journey.sql",
            "verify web --scenario perf-baseline --release",
            "verify preview",
        ), BASE, HEAD)
        full = with_full_baseline(scoped)
        self.assertTrue(all(full.values()))
        self.assertEqual(full["web"], WEB_GROUPS + scoped["web"])
        self.assertEqual(full["ui_preview"], FULL["ui_preview"])


class LastGreenPush(unittest.TestCase):
    ENV = {
        "GITHUB_API_URL": "https://api.example.invalid",
        "GITHUB_REPOSITORY": "owner/repo",
        "GITHUB_TOKEN": "token",
    }

    def answer(self, body):
        with (
            patch.dict(os.environ, self.ENV),
            patch("ci.urllib.request.urlopen", return_value=io.BytesIO(body)) as urlopen,
        ):
            return last_green_push("develop"), urlopen.call_args.args[0].full_url

    def test_reads_the_newest_successful_push_run(self):
        sha, url = self.answer(json.dumps({"workflow_runs": [{"head_sha": BASE}]}).encode())
        self.assertEqual(sha, BASE)
        self.assertIn("/repos/owner/repo/actions/workflows/ci.yml/runs?", url)
        for part in ("branch=develop", "event=push", "status=success"):
            self.assertIn(part, url)

    def test_no_green_run_or_a_broken_answer_requires_full(self):
        for body in (b'{"workflow_runs": []}', b"{}", b"not json", b"[]"):
            with self.subTest(body=body), self.assertRaises(FullVerification):
                self.answer(body)
        with (
            patch.dict(os.environ, self.ENV),
            patch("ci.urllib.request.urlopen", side_effect=OSError("offline")),
            self.assertRaises(FullVerification),
        ):
            last_green_push("develop")


class PlanWorkflow(unittest.TestCase):
    """The event decides how much of the Web lane runs; Git and the planner are faked."""

    def planned(self, event_name, value, labels=()):
        event = {"ref": "refs/heads/develop", "before": "c" * 40, "forced": False}
        if event_name == "pull_request":
            event = {"action": "opened", "pull_request": {
                "base": {"sha": BASE}, "head": {"sha": "d" * 40},
                "labels": [{"name": name} for name in labels],
            }}
        calls = []

        def check_output(args, **_):
            calls.append(args)
            if args[:2] == ["git", "rev-parse"]:
                return HEAD
            if args[:2] == ["git", "show"]:
                return f"{BASE} {'d' * 40}"
            return json.dumps(value)

        with TemporaryDirectory() as temp, patch("builtins.print"):
            root = Path(temp)
            (root / "event.json").write_text(json.dumps(event))
            with (
                patch.dict(os.environ, {
                    "GITHUB_SHA": HEAD, "GITHUB_EVENT_NAME": event_name, "RUNNER_TEMP": temp,
                    "GITHUB_EVENT_PATH": str(root / "event.json"),
                    "GITHUB_OUTPUT": str(root / "outputs"),
                }),
                patch("ci.last_green_push", return_value=BASE),
                patch("ci.subprocess.check_output", side_effect=check_output),
                patch("ci.subprocess.run", return_value=subprocess.CompletedProcess([], 0)),
            ):
                plan_workflow()
            report = json.loads((root / "vink-ci-plan.json").read_text())
        planner = next((args for args in calls if args[0] == "cargo"), None)
        return report, planner

    def web(self, *selectors, **extra):
        return {**plan("apps/vink-web/src/lib.rs", *selectors), "deferred": ["standalone"], **extra}

    def test_pull_request_asks_for_the_reduced_plan_and_keeps_it(self):
        report, planner = self.planned("pull_request", self.web("verify web --scenario reader"))
        self.assertIn("--pr", planner)
        self.assertEqual(report["mode"], "scoped")
        self.assertEqual(report["commands"]["web"], [["verify", "web", "--scenario", "reader"]])

    def test_push_runs_every_web_group_from_the_last_green_run(self):
        report, planner = self.planned("push", self.web("verify web", "verify quick"))
        self.assertNotIn("--pr", planner)
        self.assertEqual(planner[planner.index("--base") + 1], BASE)
        self.assertEqual(report["mode"], "scoped")
        self.assertEqual(report["commands"]["web"], WEB_GROUPS)
        self.assertEqual(report["commands"]["quick"], [["verify", "quick"]])
        self.assertEqual(report["commands"]["postgres"], [])

    def test_push_keeps_a_narrow_plan_narrow(self):
        report, _ = self.planned("push", self.web("verify web --scenario desk"))
        self.assertEqual(report["commands"]["web"], [["verify", "web", "--scenario", "desk"]])

    def test_label_and_fallback_choose_the_baseline_of_the_event(self):
        fallback = self.web(fallback={"workspace": ["Cargo.lock"]})
        for event_name, value, labels, commands in (
            ("pull_request", self.web("verify web --scenario reader"), ["ci:full"], COMPLETE),
            ("pull_request", fallback, ["ci:full"], COMPLETE),
            ("pull_request", fallback, [], FULL),
            ("push", fallback, [], COMPLETE),
            ("workflow_dispatch", fallback, [], COMPLETE),
            ("push", None, [], COMPLETE),
        ):
            with self.subTest(event_name=event_name, labels=labels):
                report, _ = self.planned(event_name, value, labels)
                self.assertEqual(report["mode"], "full")
                for lane, args in commands.items():
                    for command in args:
                        self.assertIn(command, report["commands"][lane])
                if commands is FULL:
                    self.assertEqual(report["commands"], FULL)


class RunLane(unittest.TestCase):
    def executed(self, event_name):
        calls = []

        def run(cmd, check):
            calls.append(cmd[2:])
            if len(calls) == 1:
                raise subprocess.CalledProcessError(1, cmd)

        with (
            patch.dict(os.environ, {
                "GITHUB_EVENT_NAME": event_name,
                "CI_CHECKS": '[["verify","web"],["verify","admin"]]',
            }),
            patch("ci.subprocess.run", side_effect=run),
            patch("builtins.print"),
            self.assertRaises((subprocess.CalledProcessError, SystemExit)) as failure,
        ):
            run_lane("web")
        return calls, failure.exception

    def test_pull_request_stops_at_the_first_failure(self):
        calls, _ = self.executed("pull_request")
        self.assertEqual(calls, [["verify", "web"]])

    def test_develop_runs_the_rest_and_still_fails(self):
        calls, error = self.executed("push")
        self.assertEqual(calls, [["verify", "web"], ["verify", "admin"]])
        self.assertIn("1 of 2 commands failed: cargo xtask verify web", str(error))


@patch.dict(os.environ, {"GITHUB_EVENT_NAME": "pull_request"})
class UiCmpRetry(unittest.TestCase):
    def test_ui_cmp_retries_once_on_maven_429(self):
        attempts = [
            (1, "Could not GET 'https://repo.maven.apache.org/maven2/...' Received status code 429 from server: Too Many Requests\n"),
            (0, "PASS ui-preview cmp verify\n"),
        ]
        calls = []

        class FakePopen:
            def __init__(self, cmd, **kwargs):
                calls.append(cmd)
                self._rc, text = attempts.pop(0)
                self.stdout = io.StringIO(text)

            def __enter__(self):
                return self

            def __exit__(self, *args):
                return False

            def wait(self):
                return self._rc

        with (
            patch.dict(os.environ, {"CI_CHECKS": '[["ui-preview","cmp","verify"]]'}),
            patch("ci.subprocess.Popen", side_effect=FakePopen),
            patch("ci.time.sleep") as mock_sleep,
            patch("builtins.print"),
            patch("sys.stdout", new_callable=io.StringIO),
        ):
            run_lane("ui_cmp")

        self.assertEqual(len(calls), 2)
        mock_sleep.assert_called_once_with(20)

    def test_ui_cmp_does_not_retry_on_normal_test_failure(self):
        calls = []

        class FakePopen:
            def __init__(self, cmd, **kwargs):
                calls.append(cmd)
                self.stdout = io.StringIO("FAIL assertion failed in ReaderScreenTest\n")

            def __enter__(self):
                return self

            def __exit__(self, *args):
                return False

            def wait(self):
                return 1

        with (
            patch.dict(os.environ, {"CI_CHECKS": '[["ui-preview","cmp","verify"]]'}),
            patch("ci.subprocess.Popen", side_effect=FakePopen),
            patch("ci.time.sleep") as mock_sleep,
            patch("builtins.print"),
            patch("sys.stdout", new_callable=io.StringIO),
        ):
            with self.assertRaises(subprocess.CalledProcessError):
                run_lane("ui_cmp")

        self.assertEqual(len(calls), 1)
        mock_sleep.assert_not_called()
