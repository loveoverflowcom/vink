"""Exercise the XML probe embedded in the standalone edge smoke."""
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[2] / "production/smoke-edge.sh"
PROBE = SCRIPT.read_text().split("<<'PYXML'\n", 1)[1].split("\nPYXML", 1)[0]
NS = "http://www.sitemaps.org/schemas/sitemap/0.9"
ROOT = "https://vink.forum/"
WORK = "w/33333333-3333-4333-8333-333333333333/"


class SitemapSmoke(unittest.TestCase):
    def probe(self, *urls):
        with tempfile.TemporaryDirectory() as temp:
            index, works = Path(temp) / "index", Path(temp) / "works"
            index.write_text(f'<sitemapindex xmlns="{NS}"><sitemap><loc>{ROOT}sitemap-works.xml</loc></sitemap></sitemapindex>')
            entries = "".join(f"<url><loc>{url}</loc></url>" for url in urls)
            works.write_text(f'<urlset xmlns="{NS}">{entries}</urlset>')
            return subprocess.run([sys.executable, "-", index, works], input=PROBE, text=True, capture_output=True)

    def test_empty_and_published_catalog(self):
        for urls in [(ROOT,), (ROOT, ROOT + WORK + "dem-o-hue", ROOT + WORK + "a" * 80)]:
            result = self.probe(*urls)
            self.assertEqual(result.returncode, 0, result.stderr)

    def test_invalid_locations(self):
        for url in ["https://other.example/" + WORK + "work", ROOT + "tac-pham/" + WORK[2:-1],
                    ROOT + "desk", ROOT + "w/bad/work", ROOT + WORK, ROOT + WORK + "a" * 81,
                    ROOT + WORK + "a--b", ROOT + WORK + "work/", ROOT + WORK + "work?draft"]:
            with self.subTest(url=url):
                result = self.probe(ROOT, url)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn("unexpected works sitemap", result.stderr)
        self.assertNotEqual(self.probe(ROOT + WORK + "work").returncode, 0)
