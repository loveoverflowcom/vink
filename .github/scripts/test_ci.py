import unittest

from ci import FULL, FullVerification, event_base, lane_commands, with_full_baseline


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

    def test_rust_selectors_preserve_flags_and_test_target(self):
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
                "kani": [["verify", "kani"]],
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
        for event_name, payload in (
            ("schedule", {}),
            ("workflow_dispatch", {}),
            ("push", {"before": BASE, "forced": True}),
        ):
            with self.subTest(event_name=event_name), self.assertRaises(FullVerification):
                event_base(event_name, payload, HEAD)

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
