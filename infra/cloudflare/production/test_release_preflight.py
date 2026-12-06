import contextlib
import io
import json
import os
from pathlib import Path
import unittest
from unittest.mock import patch
from urllib.error import HTTPError, URLError

import release


ACCOUNT = release.PRODUCTION_ACCOUNT
EDGE = "11111111-1111-4111-8111-111111111111"
TOKEN = "fixture-pages-token"
CONFIG = {"compatibility_date": "2026-10-01", "env_vars": {"ORIGIN_KEY": {"type": "secret_text"}}}
CANONICAL = {"id": EDGE, "environment": "production", "url": "https://11111111.vink-production.pages.dev",
             "latest_stage": {"status": "success"}}
PROJECT = {"name": "vink-production", "production_branch": "main", "subdomain": "vink-production.pages.dev",
           "deployment_configs": {"production": CONFIG, "preview": CONFIG}, "canonical_deployment": CANONICAL}


class PagesPreflight(unittest.TestCase):
    def setUp(self):
        self.opener = self.enterContext(patch.object(release, "build_opener")).return_value
        self.state = self.enterContext(patch.object(release, "STATE"))
        self.publish = self.enterContext(patch.object(release, "publish"))
        self.origin = self.enterContext(patch.object(release, "run"))
        self.enterContext(patch.dict(os.environ, {"CLOUDFLARE_ACCOUNT_ID": ACCOUNT, "CLOUDFLARE_API_TOKEN": TOKEN},
                                     clear=True))

    def read(self, project=PROJECT):
        self.opener.open.return_value = io.BytesIO(json.dumps({"success": True, "result": project}).encode())

    def execute(self, account=ACCOUNT, edge=EDGE):
        args = ["release.py", "preflight-pages", "--account", account, "--previous-edge", edge]
        with patch("sys.argv", args), contextlib.redirect_stdout(io.StringIO()) as stdout:
            release.main()
        return json.loads(stdout.getvalue())

    def tearDown(self):
        self.assertEqual(self.state.mock_calls, [])
        self.publish.assert_not_called()
        self.origin.assert_not_called()

    def test_reads_pinned_project_and_canonical_without_state_or_write_authority(self):
        self.read()
        result = self.execute()
        self.assertEqual(result, {"project": "vink-production", "account": ACCOUNT, "canonical_deployment": EDGE,
                                  "pages_read": "verified", "pages_edit": "requires provisioning record"})
        request = self.opener.open.call_args.args[0]
        self.assertEqual(request.get_method(), "GET")
        self.assertEqual(request.full_url, f"https://api.cloudflare.com/client/v4/accounts/{ACCOUNT}/pages/projects/vink-production")
        self.assertEqual(request.get_header("Authorization"), f"Bearer {TOKEN}")
        self.assertIsNone(release.PagesNoRedirect().redirect_request(request, None, 302, "", {}, "https://other.test"))

    def test_refuses_absent_expired_or_malformed_credentials(self):
        for token in ("", "unsafe\nheader"):
            with self.subTest(token=token), patch.dict(os.environ, {"CLOUDFLARE_API_TOKEN": token}):
                with self.assertRaisesRegex(ValueError, "Pages credential missing or malformed"):
                    self.execute()
        self.opener.open.assert_not_called()
        for code, message in ((401, "rejected the credential"), (403, "account scope"), (404, "project unavailable")):
            with self.subTest(code=code):
                self.opener.open.side_effect = HTTPError("https://api.cloudflare.com", code, TOKEN, {}, None)
                with self.assertRaisesRegex(ValueError, message) as failure:
                    self.execute()
                self.assertNotIn(TOKEN, str(failure.exception))
        self.opener.open.side_effect = URLError(TOKEN)
        with self.assertRaisesRegex(ValueError, "failed to connect or timed out") as failure:
            self.execute()
        self.assertNotIn(TOKEN, str(failure.exception))

    def test_refuses_wrong_account_project_and_canonical_deployment(self):
        wrong = "b" * 32
        with patch.dict(os.environ, {"CLOUDFLARE_ACCOUNT_ID": wrong}):
            with self.assertRaisesRegex(ValueError, "account differs"):
                self.execute(account=wrong)
        self.opener.open.assert_not_called()
        for project, message in (
            ({"name": "wrong"}, "wrong Pages project"),
            ({**PROJECT, "canonical_deployment": None}, "no canonical production Pages deployment"),
            ({**PROJECT, "canonical_deployment": {**CANONICAL, "environment": "preview"}}, "invalid canonical"),
            ({**PROJECT, "canonical_deployment": {**CANONICAL, "url": "https://11111111.other.pages.dev"}},
             "invalid canonical"),
        ):
            with self.subTest(project=project):
                self.read(project)
                with self.assertRaisesRegex(ValueError, message):
                    self.execute()
        self.read()
        with self.assertRaisesRegex(ValueError, "Pages predecessor changed"):
            self.execute(edge="22222222-2222-4222-8222-222222222222")
