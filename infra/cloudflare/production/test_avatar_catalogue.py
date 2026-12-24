from contextlib import contextmanager
from copy import deepcopy
import hashlib
from http.client import HTTPConnection
import json
import os
from pathlib import Path
import socket
import subprocess
from tempfile import TemporaryDirectory
import time
import unittest

from PIL import Image

import artifacts
import avatar_catalogue as avatars


HERE = Path(__file__).resolve().parent
SHA = "0" * 64
CACHE = "public, max-age=31536000, immutable, no-transform"


@contextmanager
def local_edge(stage):
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        port = listener.getsockname()[1]
    with (stage.parent / "workerd.log").open("w+") as log, subprocess.Popen(
        ["node", str(HERE / "local-edge.mjs"), str(stage), "http://127.0.0.1:1/", str(port)],
        stdout=log, stderr=subprocess.STDOUT,
    ) as process:
        try:
            for _ in range(100):
                if process.poll() is not None:
                    break
                with (stage.parent / "workerd.log").open() as status:
                    if "READY local workerd" in status.read():
                        yield port
                        return
                time.sleep(0.1)
            log.seek(0)
            raise RuntimeError(log.read())
        finally:
            if process.poll() is None:
                process.terminate()
                try:
                    process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()


def request(port, path, method="GET", headers=None):
    conn = HTTPConnection("127.0.0.1", port, timeout=5)
    try:
        conn.request(method, path, headers=headers or {})
        response = conn.getresponse()
        return response.status, {key.lower(): value for key, value in response.getheaders()}, response.read()
    finally:
        conn.close()


class Catalogue(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.old = self.manifest(1, self.item("same"), self.item("changed"), self.item("retiring"))
        retiring = deepcopy(self.old["avatars"][2])
        retiring.update(selectable=False, retired=True)
        self.new = self.manifest(2, self.old["avatars"][0], self.item("changed", 2), retiring, self.item("added"))

    def manifest(self, release, *items):
        return {"release": release, "sources": {"test": {"kind": "fixture", "reference": __file__,
                "author": "Vink test", "rights": "Màu phẳng sinh trong test", "sha256": SHA}}, "avatars": list(items)}

    def item(self, ident, revision=1):
        row = {"id": ident, "artwork_key": f"fixture-{ident}", "name": "Mẫu thử", "accessible_name": "Mẫu thử",
               "collection": "test", "selectable": True, "retired": False, "revision": revision,
               "source": "test", "master": {"reference": __file__, "sha256": SHA}, "variants": []}
        for size in sorted(avatars.SIZES):
            filename = f"{ident}.r{revision}.{size}.webp"
            file = self.root / filename
            # For a bumped revision, only the larger derivative is re-encoded with different bytes.
            Image.new("RGB", (size, size), (30, revision * 25 if size == 256 else 0, 60))\
                .save(file, lossless=True)
            data = file.read_bytes()
            row["variants"].append({"width": size, "height": size, "file": filename,
                                    "bytes": len(data), "sha256": hashlib.sha256(data).hexdigest()})
        return row

    def load(self, document):
        path = self.root / "manifest.json"
        path.write_text(json.dumps(document))
        return avatars.load(path)

    def test_manifest_structure_and_reservations(self):
        old, new = self.load(self.old), self.load(self.new)
        avatars.transition(old, new)
        self.assertFalse(new[1]["retiring"]["selectable"])
        for idx, field, value, reason in (
            (1, "id", "same", "duplicate ID"),
            (1, "artwork_key", "fixture-same", "duplicate artwork"),
            (1, "artwork_key", "other-identity", "reassigned ID"),
            (1, "variants", [], "missing variant"),
            (2, "selectable", True, "invalid lifecycle"),
        ):
            document = deepcopy(self.new)
            document["avatars"][idx][field] = value
            with self.subTest(field=field, reason=reason), self.assertRaisesRegex(ValueError, reason):
                avatars.transition(old, self.load(document))
        dropped = deepcopy(self.new)
        dropped["avatars"].pop(2)
        with self.assertRaisesRegex(ValueError, "must stay reserved"):
            avatars.transition(old, self.load(dropped))
        silent = deepcopy(self.old)
        silent["release"] = 2
        silent["avatars"][1]["variants"][0]["sha256"] = "1" * 64
        with self.assertRaisesRegex(ValueError, "without a new revision"):
            avatars.transition(old, self.load(silent))

    def test_build_rejects_missing_wrong_and_undecodable_bytes(self):
        document = deepcopy(self.old)
        item = document["avatars"][0]["variants"][0]
        file = self.root / item["file"]
        file.unlink()
        staged = self.root / "bad"
        with self.assertRaisesRegex(ValueError, "missing.*variant"):
            avatars.stage(self.load(document), self.root, staged)
        file.write_bytes(b"0" * item["bytes"])
        with self.assertRaisesRegex(ValueError, "digest mismatch"):
            avatars.stage(self.load(document), self.root, staged)
        file.write_bytes(b"0")
        with self.assertRaisesRegex(ValueError, "wrong byte count"):
            avatars.stage(self.load(document), self.root, staged)
        # Valid size and digest, valid RIFF length, malformed WebP data.
        bad = b"RIFF\x10\0\0\0WEBPVP8 \x04\0\0\0bad!"
        file.write_bytes(bad)
        item.update(bytes=len(bad), sha256=hashlib.sha256(bad).hexdigest())
        with self.assertRaises(OSError):
            avatars.stage(self.load(document), self.root, staged)
        Image.new("RGB", (64, 64)).save(file, lossless=True)
        data = file.read_bytes()
        item.update(bytes=len(data), sha256=hashlib.sha256(data).hexdigest())
        with self.assertRaisesRegex(ValueError, "invalid WebP dimensions"):
            avatars.stage(self.load(document), self.root, staged)
        self.assertFalse(staged.exists())

    def assert_http(self, output, expected):
        with local_edge(output) as port:
            for path, data in expected.items():
                with self.subTest(path=path):
                    self.assertEqual((output / path[1:]).read_bytes(), data)
                    code, headers, body = request(port, path, headers={"Accept-Encoding": "br"})
                    self.assertEqual(code, 200)
                    self.assertEqual(headers["content-type"], "image/webp")
                    self.assertEqual(headers["cache-control"], CACHE)
                    digest = hashlib.sha256(body).hexdigest()
                    self.assertEqual(digest, path.split("/")[2])
                    self.assertEqual(headers["etag"], f'"{digest}"')
                    self.assertEqual(body, data)
                    self.assertNotIn("content-encoding", headers)
            path = next(iter(expected))
            code, headers, body = request(port, path, "HEAD")
            self.assertEqual((code, headers["cache-control"], body), (200, CACHE, b""))
            code, _, body = request(port, path, headers={"If-None-Match": headers["etag"]})
            self.assertEqual((code, body), (304, b""))
            code, headers, _ = request(port, f"/_h/{SHA}/avatars/missing-128.webp", headers={"Accept": "text/html"})
            self.assertEqual((code, headers["cache-control"]), (404, "no-store"))

    def test_forward_and_rollback_packages(self):
        old, new = self.load(self.old), self.load(self.new)
        # Derive each edition's URLs independently and check both per-file stability and retention.
        previous, current = (dict(avatars.assets(edition, self.root)) for edition in (old, new))
        self.assertEqual({Path(p).name for p in current.keys() - previous.keys()},
                         {"added-128.webp", "added-256.webp", "changed-256.webp"})
        self.assertEqual({Path(p).name for p in previous.keys() - current.keys()}, {"changed-256.webp"})
        self.assertEqual(len(previous.keys() & current.keys()), 5)
        first = self.root / "pages-first"
        self.assertEqual(avatars.stage(old, self.root, first).keys(), previous.keys())
        with local_edge(first) as port:
            path = next(iter(current.keys() - previous.keys()))
            self.assertEqual(request(port, path)[0], 404)
        for active, retained in ((new, old), (old, new)):
            output = self.root / f"pages-{active[0]}"
            avatars.stage(active, self.root, output, retained)
            self.assert_http(output, previous | current)

    def test_product_pages_keeps_per_file_urls_on_forward_and_rollback(self):
        sites = []
        expected = []
        for revision, rows in (("a" * 40, self.old), ("b" * 40, self.new)):
            site = self.root / revision
            package = site / "_v" / revision / "pkg"
            for name in artifacts.REQUIRED:
                path = package / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(b"fixture")
            dest = package / "avatars"
            dest.mkdir()
            edition = self.load(rows)
            for row in edition[1].values():
                for variant in row["variants"]:
                    name = variant["file"]
                    (dest / name).write_bytes((self.root / name).read_bytes())
            (site / "index.html").write_text(f'<script src="/_v/{revision}/pkg/vink.js"></script>')
            sites.append(site)
            expected.append(dict(avatars.assets(edition, self.root)))

        unchanged = set(expected[0]) & set(expected[1])
        self.assertEqual(len(unchanged), 5)
        for i, site in enumerate(sites):
            output = self.root / f"product-{i}"
            artifacts.stage_spa(site, [sites[1 - i]], output)
            self.assertEqual((output / "index.html").read_bytes(), (site / "index.html").read_bytes())
            self.assert_http(output, expected[0] | expected[1])

    def test_production_inventory_still_excludes_avatar_preview(self):
        pkg = self.root / "pkg"
        (pkg / "avatars").mkdir(parents=True)
        (pkg / "avatars" / "sample-128.webp").write_bytes(b"preview")
        with self.assertRaisesRegex(ValueError, "unexpected public asset avatars/"):
            artifacts.inventory(pkg)

    @unittest.skipUnless(os.environ.get("VINK_AVATAR_ARTWORK"), "set VINK_AVATAR_ARTWORK to the approved WebP directory")
    def test_pilot_b_r1_approved_artwork(self):
        manifest = avatars.load(HERE / "avatar-catalogue/pilot-b-r1.json")
        files = Path(os.environ["VINK_AVATAR_ARTWORK"])
        output = self.root / "pilot"
        self.assertEqual(len(avatars.stage(manifest, files, output)), 32)
        self.assert_http(output, dict(avatars.assets(manifest, files)))

    def test_r2_adds_selectable_robots_and_retains_pilot_urls(self):
        pilot = avatars.load(HERE / "avatar-catalogue/pilot-b-r1.json")
        current = avatars.load(HERE / "avatar-catalogue/catalogue-r2.json")
        files = Path(__file__).resolve().parents[3] / "apps/vink-web/assets/avatars"
        robots = [row for row in current[1].values() if row["collection"] == "robot"]
        self.assertEqual(list(current[1].values())[:16], list(pilot[1].values()))
        self.assertEqual(len(robots), 13)
        self.assertEqual(len({row["accessible_name"] for row in robots}), 13)
        self.assertTrue(all(row["selectable"] and not row["retired"] for row in robots))
        self.assertEqual({row["id"] for row in robots}, current[1].keys() - pilot[1].keys())
        previous = dict(avatars.assets(pilot, files))
        expected = dict(avatars.assets(current, files))
        self.assertEqual(len(expected), 58)
        self.assertLessEqual(previous.keys(), expected.keys())
        for active, retained in ((current, pilot), (pilot, current)):
            with self.subTest(active_release=active[0]):
                output = self.root / f"catalogue-r{active[0]}"
                self.assertEqual(avatars.stage(active, files, output, retained).keys(), expected.keys())
                self.assert_http(output, expected)


if __name__ == "__main__":
    unittest.main()
