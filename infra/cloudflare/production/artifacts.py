"""Validate public asset inventories and package Pages deployments for SSR or standalone CSR."""
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

SHA = re.compile(r"[0-9a-f]{40}")
PROJECT = "vink-production"
MAX_FILE = 25 * 1024 * 1024
TYPES = {".js": "text/javascript", ".css": "text/css", ".wasm": "application/wasm",
         ".woff2": "font/woff2", ".webp": "image/webp", ".png": "image/png",
         ".svg": "image/svg+xml", ".webmanifest": "application/manifest+json",
         ".json": "application/json", ".txt": "text/plain", ".md": "text/plain"}
SPLIT_DOMAINS = ('account', 'author', 'collection', 'collections', 'desk', 'editor', 'legal', 'moderation', 'moderator_review', 'notifications', 'profile', 'ranking', 'search', 'sketches')
SPLIT_CHUNK = r"(?:split_(?:" + "|".join(SPLIT_DOMAINS) + r")|chunk_[0-9]+)\.wasm"
AVATAR_FILE = r"avatars/(?P<id>[a-z0-9]+(?:-[a-z0-9]+)*)\.r[1-9][0-9]*\.(?P<size>128|256)\.webp"
# Only public build products. The old Handle assets remain allowlisted for retained rollback packages.
FILES = re.compile(
    SPLIT_CHUNK + r"|__wasm_split\.js|vink-split\.json|"
    r"vink(?:-editor|-image-worker)?\.js|vink\.css|vink_bg\.wasm|author-landscape\.webp|"
    r"snippets/vink-web-[a-f0-9]+/(?:(?:editor|expressions)/bridge|public-cache/indexeddb|profile/(?:navigation|handle))\.js|"
    r"snippets/vink-patterns-[a-f0-9]+/inline[0-9]+\.js|"
    r"fonts/(?:[\w-]+\.woff2|OFL-[\w-]+\.txt)|brand/(?:quote|style6|vpen-r1)-[\w-]+\.(?:svg|png|webmanifest)|"
    + AVATAR_FILE + r"|empty/vink-empty-[\w-]+\.webp|expressions/(?:build\.json|pilot\.js|NOTICE\.txt|"
    r"LICENSE-(?:STATIC|DOTLOTTIE|THIRD-PARTY)\.txt|LICENSE-ANIMATED\.md|"
    r"assets/noto-[\w-]+\.(?:svg|json)|runtime/dotlottie-[\w-]+\.(?:wasm|js))", re.ASCII)
# Static groups served at /_h/<group digest>/<group>/<file> (#491). Same groups and digest as
# xtask/src/build.rs STATIC_GROUPS: SHA-256 over sorted "<sha256>  <name>\n" lines of the group.
CONTENT_GROUPS = ("brand", "empty", "fonts")
CONTENT_REF = re.compile(rb"/_h/[0-9a-f]{64}/[A-Za-z0-9._/-]+")
SERVICE_WORKER = "vink-service-worker.js"
# Same set as worker.mjs `encodable`; smaller files are left to zone compression.
PRECOMPRESS = {"text/javascript", "text/css", "application/wasm", "image/svg+xml",
               "application/manifest+json", "application/json", "text/plain"}
PRECOMPRESS_MIN = 1024
BRAND_SVG = "brand/quote-mark-light.svg"
SEARCH_ICON = "brand/quote-badge-96.png"
PREVIOUS_SVG = "brand/style6-favicon.svg"
PREVIOUS_ICON = "brand/style6-mark-light-96.png"
LEGACY_SVG = "brand/vpen-r1-favicon.svg"
LEGACY_ICON = "brand/vpen-r1-mark-light-96.png"
IMAGE_WORKER = "vink-image-worker.js"  # The editor starts it by this name from its own folder (#1219).
REQUIRED = {"vink.js", "vink.css", "vink_bg.wasm", "vink-editor.js", IMAGE_WORKER,
            "fonts/be-vietnam-pro-400.woff2", "fonts/literata-variable.woff2",
            BRAND_SVG, SEARCH_ICON, "empty/vink-empty-first-draft.webp"}


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def encode(value):
    return (json.dumps(value, sort_keys=True, separators=(",", ":")) + "\n").encode()


def sha(data):
    return hashlib.sha256(data).hexdigest()


# The host receiver and the release checkout must agree even when the destination
# predates automation. A pre-bot Identity can serve RPCs while reporting diverged.
BOT_MIGRATIONS = {
    "vink-identity": {"20261223000000"},  # automation tokens
    "vink-app": {
        "20270110000000", "20270111000000", "20270112000000",  # kind, reputation, review level
        "20270113000000", "20270114000000", "20270115000000", "20270116000000",  # attribution, reason, quota, analytics
    },
}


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


def require_rolling_bot_schema(owner, before, after):
    require(all(before.get(v) == after.get(v) for v in BOT_MIGRATIONS.get(owner, ())),
            f"{owner} bot schema requires maintenance and a matching database, never a live image swap")


def validate(spec):
    require(set(spec) == {"environment", "public_origin", "source_sha", "platform", "images"},
            "unexpected release fields")
    require(spec["environment"] == "production" and spec["public_origin"] == "https://vink.forum",
            "wrong application target")
    require(SHA.fullmatch(spec["source_sha"]) and spec["platform"] in ("linux/amd64", "linux/arm64"),
            "invalid revision/platform")
    legacy = {"web", "worker", "identity"}
    require(set(spec["images"]) in (legacy, legacy | {"notifications"}), "unexpected release image set")
    for name, image in spec["images"].items():
        require(re.fullmatch(f"ghcr.io/loveoverflowcom/vink-{name}@sha256:[a-f0-9]{{64}}", image),
                f"wrong {name} image")


def is_preview_asset(name):
    # Outputs of the Preview app (apps/vink-preview, #552) and of Vink Admin (apps/vink-admin-web,
    # #747, #931) never ship with the product package. The `vink-admin` prefix also refuses the
    # artifact names used before #931.
    parts = name.split("/")
    return any(part in {"expressions", "preview", "fixtures"} or part.startswith(
        ("vink-admin", "vink_admin", "vink-ui-preview-", "vink_ui_preview", "vink-preview", "expression_hydration")) for part in parts)


def inventory(pkg, *, retained=False, shell=b""):
    entries = {}
    require(pkg.is_dir() and not pkg.is_symlink(), "expected pkg directory")
    for file in sorted(pkg.rglob("*")):
        require(not file.is_symlink(), "symlink in public package")
        if file.is_dir():
            continue
        name = file.relative_to(pkg).as_posix()
        if not retained:
            require(not is_preview_asset(name), f"Preview asset in product package {name}")
        require(file.is_file() and FILES.fullmatch(name), f"unexpected public asset {name}")
        size = file.stat().st_size
        require(0 < size <= MAX_FILE, f"Pages file limit or empty asset: {name} ({size})")
        entries[name] = {"bytes": size, "sha256": sha(file.read_bytes()), "type": TYPES[file.suffix]}
    required = REQUIRED
    if BRAND_SVG not in entries:
        # Validate each rollback package against its own icon contract. Only the
        # oldest releases predate the public PNG alias.
        if PREVIOUS_SVG in entries and (retained or b"/brand/style6-" in shell):
            required = (REQUIRED - {BRAND_SVG, SEARCH_ICON}) | {PREVIOUS_SVG, PREVIOUS_ICON}
        elif LEGACY_SVG in entries and (retained or b"/brand/vpen-r1-" in shell):
            required = (REQUIRED - {BRAND_SVG, SEARCH_ICON}) | {LEGACY_SVG}
    # Releases before #1219 have no image worker, and their editor never asks for one.
    if (retained and "vink-editor.js" in entries
            and IMAGE_WORKER.encode() not in (pkg / "vink-editor.js").read_bytes()):
        required = required - {IMAGE_WORKER}
    require(required <= entries.keys(), f"missing assets: {sorted(required - entries.keys())}")
    validate_split(pkg, entries)
    return entries


def validate_split(pkg, entries):
    chunks = {name for name in entries if re.fullmatch(SPLIT_CHUNK, name)}
    manifest = "vink-split.json"
    loader = "__wasm_split.js"
    linked = b'"./__wasm_split.js"' in (pkg / "vink.js").read_bytes()
    if not (chunks or linked or manifest in entries or loader in entries):
        return
    require(linked and chunks and {manifest, loader} <= entries.keys(), "incomplete split package")
    graph = json.loads((pkg / manifest).read_bytes())
    require(isinstance(graph, dict) and set(graph) == {"schema", "files", "routes"}
            and graph["schema"] == 1, "unknown split manifest")
    routes = graph["routes"]
    require(isinstance(routes, dict) and "editor" in routes and set(routes) <= set(SPLIT_DOMAINS), "unexpected split routes")
    covered = set()
    for route, deps in routes.items():
        require(isinstance(deps, list) and all(isinstance(d, str) for d in deps)
                and len(deps) == len(set(deps)) and f"split_{route}" in deps
                and all(d == f"split_{route}" or re.fullmatch(r"chunk_[0-9]+", d) for d in deps),
                f"invalid split closure for {route}")
        covered.update(f"{dep}.wasm" for dep in deps)
    require(covered == chunks, "split closure differs from public modules")
    expected = {name: entries[name]["sha256"] for name in chunks | {"vink.js", "vink_bg.wasm", loader}}
    require(graph["files"] == expected, "split asset digest mismatch")


def record(pkg, spec, *, retained=False):
    validate(spec)
    entries = inventory(pkg, retained=retained)
    return {**spec, "assets": entries, "asset_digest": sha(encode(entries))}


def read_archive(archive):
    """Revalidate a pre-cutover, image-qualified asset archive against its receipt."""
    require(SHA.fullmatch(archive.name) and not archive.is_symlink(), "invalid archive name")
    receipt = json.loads((archive / "manifest.json").read_bytes())
    spec = {key: receipt[key] for key in ("environment", "public_origin", "source_sha", "platform", "images")}
    pkg = archive / "pkg"
    require(archive.name == spec["source_sha"] and record(pkg, spec, retained=True) == receipt, "archive drift")
    return pkg, receipt


def group_digest(files):
    """Digest of one static group from {name: sha256}."""
    return sha("".join(f"{digest}  {name}\n" for name, digest in sorted(files.items())).encode())


def content_paths(entries):
    """Map /_h/<digest>/<group>/<file> to the release asset name for every static group."""
    groups = {}
    for name, entry in entries.items():
        group, _, file = name.partition("/")
        if group in CONTENT_GROUPS and file and "/" not in file:
            groups.setdefault(group, {})[file] = entry["sha256"]
    paths = {f"/_h/{group_digest(files)}/{group}/{file}": f"{group}/{file}"
             for group, files in groups.items() for file in files}
    for name, entry in entries.items():
        avatar = re.fullmatch(AVATAR_FILE, name, re.ASCII)
        if avatar:
            paths[f"/_h/{entry['sha256']}/avatars/{avatar['id']}-{avatar['size']}.webp"] = name
    return paths


def add_release(build, index, version, pkg, entries):
    """Copy one immutable release and its content-addressed static groups into the stage."""
    prefix = f"_v/{version}/pkg"
    shutil.copytree(pkg, build / prefix)
    for name, entry in entries.items():
        index[f"/{prefix}/{name}"] = dict(entry)
    for path, name in content_paths(entries).items():
        if path in index:
            require(index[path] == entries[name], f"different bytes for content path {path}")
            continue
        (build / path[1:]).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(pkg / name, build / path[1:])
        index[path] = dict(entries[name])


def require_references(build, index, documents):
    """Every /_h/ URL in a release stylesheet or entry document must be in this inventory."""
    for document in documents:
        for ref in CONTENT_REF.findall((build / document.lstrip("/")).read_bytes()):
            require(ref.decode() in index, f"{document} references unpublished {ref.decode()}")


def precompress(build, index):
    """Attach verified Brotli q11 variants, stored once per content at /_z/<sha256>.br."""
    jobs = {}
    for path, entry in index.items():
        if entry.get("type") in PRECOMPRESS and entry.get("bytes", 0) >= PRECOMPRESS_MIN:
            jobs.setdefault(entry["sha256"], str(build / (entry.get("path") or path).lstrip("/")))
    if not jobs:
        return
    node = shutil.which("node")
    require(node, "Node 22+ is required to precompress assets")
    variants = json.loads(subprocess.run(
        [node, str(Path(__file__).with_name("precompress.mjs")), str(build / "_z")],
        input=json.dumps(jobs).encode(), stdout=subprocess.PIPE, check=True).stdout)
    for path, entry in index.items():
        variant = variants.get(entry.get("sha256"))
        if variant and entry.get("type") in PRECOMPRESS:
            data = (build / "_z" / f"{entry['sha256']}.br").read_bytes()
            require(len(data) == variant["bytes"] and sha(data) == variant["sha256"], f"Brotli drift: {path}")
            entry["br"] = variant


def stage(archives, target, output, legacy=None):
    """Rebuild the edge inventory from retained immutable packages, including on rollback."""
    index = {}
    require(not output.exists(), "staging directory exists")
    for archive in sorted(archives.iterdir()):
        pkg, receipt = read_archive(archive)
        add_release(output, index, archive.name, pkg, receipt["assets"])
        if archive.name == (legacy or target):
            for name, item in receipt["assets"].items():
                index[f"/pkg/{name}"] = {**item, "path": f"/_v/{archive.name}/pkg/{name}"}
    require(f"/_v/{target}/pkg/vink.js" in index, "release missing")
    # The legacy /pkg namespace can stay pinned to an earlier release. The public
    # favicon must resolve to the selected release even across a brand change.
    for icon in (SEARCH_ICON, PREVIOUS_ICON, LEGACY_ICON):
        path = f"/_v/{target}/pkg/{icon}"
        if path in index:
            index[f"/pkg/{icon}"] = {**index[path], "path": path}
    require_references(output, index, [p for p in index if p.startswith("/_v/") and p.endswith("/pkg/vink.css")])
    precompress(output, index)
    return write_worker(output, index)


def write_worker(output, index):
    files = len(index) - sum(1 for entry in index.values() if "path" in entry)
    files += len({entry["sha256"] for entry in index.values() if "br" in entry})
    require(files + 4 <= 20000, "Pages file limit; review retention before proceeding")
    template = Path(__file__).with_name("worker.mjs").read_text()
    require(template.count("/*VINK_ASSETS*/ {}") == 1, "worker template drift")
    worker = template.replace("/*VINK_ASSETS*/ {}", encode(index).decode().strip())
    (output / "_worker.js").write_text(worker)
    (output / "_routes.json").write_bytes(encode({"version": 1, "include": ["/*"], "exclude": []}))
    (output / "404.html").write_text("Not found")
    return sha(worker.encode())


def spa_entry(site):
    shell = (site / "index.html").read_bytes()
    namespaces = set(re.findall(rb'/_v/([0-9a-f]{40})/pkg/', shell))
    require(len(namespaces) == 1, "entry point must pin exactly one release")
    revision = namespaces.pop().decode()
    require(b'{{' not in shell and f'/_v/{revision}/pkg/vink.js'.encode() in shell,
            "entry point lacks pinned bootstrap")
    return shell, revision


def spa_service_worker(site, shell):
    worker = site / SERVICE_WORKER
    require(not worker.is_symlink(), "symlink in Service Worker artifact")
    if not worker.exists() and b'<meta name="vink-service-worker"' not in shell:
        return None  # A retained release from before the Product registration.
    require(worker.is_file(), "missing or invalid Product Service Worker artifact")
    require(0 < worker.stat().st_size <= MAX_FILE, "invalid Product Service Worker size")
    return worker.read_bytes()


def stage_spa(active, retained, output):
    """Package the selected shell and explicit rollback assets, without contacting the VPS."""
    require(not output.exists(), "staging directory exists")
    shell, active_version = spa_entry(active)
    index = {"/": {"sha256": sha(shell), "type": "text/html"}}
    packages = {}
    for site in [active, *retained]:
        if site != active and (site / "manifest.json").is_file():
            pkg, receipt = read_archive(site)
            version, entries = site.name, receipt["assets"]
            script = None
        else:
            entry, version = spa_entry(site)
            namespace = site / "_v" / version
            require(not namespace.is_symlink() and not namespace.parent.is_symlink(), "symlink in release path")
            pkg = namespace / "pkg"
            entries = inventory(pkg, shell=entry)
            script = spa_service_worker(site, entry)
        if version in packages:
            require((entries, script) == packages[version][1:], "different bytes for immutable release")
        packages[version] = (pkg, entries, script)
    with tempfile.TemporaryDirectory(dir=output.parent) as temp:
        build = Path(temp) / "stage"
        for version, (pkg, entries, _) in packages.items():
            add_release(build, index, version, pkg, entries)
        script = packages[active_version][2]
        if script is not None:
            (build / SERVICE_WORKER).write_bytes(script)
            index[f"/{SERVICE_WORKER}"] = {"sha256": sha(script), "bytes": len(script),
                                           "type": TYPES[".js"], "revision": active_version}
        for icon in (SEARCH_ICON, PREVIOUS_ICON, LEGACY_ICON):
            if f"/pkg/{icon}".encode() in shell:
                path = f"/_v/{active_version}/pkg/{icon}"
                require(path in index, "missing public favicon")
                index[f"/pkg/{icon}"] = {**index[path], "path": path}
        (build / "index.html").write_bytes(shell)
        require_references(build, index, ["/index.html"] + [f"/_v/{v}/pkg/vink.css" for v in packages])
        precompress(build, index)
        digest = write_worker(build, index)
        build.rename(output)
    return digest


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description="Stage the standalone frontend for Pages")
    parser.add_argument("--spa", type=Path, required=True)
    parser.add_argument("--retain", type=Path, action="append", default=[])
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    print(stage_spa(args.spa, args.retain, args.out))
