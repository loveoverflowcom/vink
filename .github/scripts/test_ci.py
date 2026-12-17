import io
import json
import os
from pathlib import Path
import subprocess
import unittest
from unittest.mock import patch

from ci import FULL, FullVerification, diff_base, lane_commands, run_lane, with_full_baseline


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
            "--scenario collections --scenario evaluator-message --scenario reputation "
            "--scenario taxonomy-playground",
            "verify web --scenario standalone",
            "verify web --scenario perf-baseline --scenario return-position --release",
        ]
        scoped = lane_commands(plan("apps/vink-web/e2e/browser-smoke.mjs", *commands), BASE, HEAD)
        expected = [command.split() for command in commands]
        self.assertEqual(scoped["web"], expected)
        self.assertEqual(with_full_baseline(scoped)["web"], expected)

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
        self.assertEqual(full["web"], FULL["web"] + scoped["web"])
        self.assertEqual(full["ui_preview"], FULL["ui_preview"])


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
