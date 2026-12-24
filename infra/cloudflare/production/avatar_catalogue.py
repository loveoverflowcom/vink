"""Validate and stage avatar assets for local/Pages qualification (#760)."""
import argparse
from collections import Counter
import io
import json
from pathlib import Path
import re
import tempfile

from PIL import Image

from artifacts import MAX_FILE, encode, require, sha, write_worker

SLUG = re.compile(r"[a-z0-9]+(?:-[a-z0-9]+)*")
DIGEST = re.compile(r"[a-f0-9]{64}")
SIZES = {128, 256}


def matches(pattern, value):
    return isinstance(value, str) and pattern.fullmatch(value)


def text(value):
    return isinstance(value, str) and bool(value.strip())


def positive(value):
    return type(value) is int and value > 0


def unique_keys(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, f"duplicate JSON field {key}")
        result[key] = value
    return result


def load(manifest):
    doc = json.loads(manifest.read_bytes(), object_pairs_hook=unique_keys)
    require(isinstance(doc, dict) and set(doc) == {"release", "sources", "avatars"}, "invalid catalogue fields")
    require(positive(doc["release"]), "invalid catalogue release")
    sources = doc["sources"]
    require(isinstance(sources, dict) and sources, "missing sources")
    for key, source in sources.items():
        require(matches(SLUG, key) and isinstance(source, dict)
                and set(source) == {"kind", "reference", "author", "rights", "sha256"}
                and source["kind"] in ("fixture", "pilot-approved", "vink-generated")
                and all(text(source[field]) for field in ("reference", "author", "rights"))
                and matches(DIGEST, source["sha256"]), f"invalid source {key}")
    require(isinstance(doc["avatars"], list) and doc["avatars"], "empty avatar catalogue")
    rows, identities = {}, set()
    for row in doc["avatars"]:
        require(isinstance(row, dict) and set(row) == {
            "id", "artwork_key", "name", "accessible_name", "collection", "selectable", "retired",
            "revision", "source", "master", "variants",
        }, "invalid avatar fields")
        ident = row["id"]
        require(matches(SLUG, ident) and ident not in rows, f"invalid or duplicate ID {ident}")
        artwork = row["artwork_key"]
        require(matches(SLUG, artwork) and artwork not in identities, f"invalid or duplicate artwork for {ident}")
        require(all(text(row[field]) for field in ("name", "accessible_name", "collection")),
                f"missing name or collection for {ident}")
        require(type(row["selectable"]) is bool and type(row["retired"]) is bool
                and not (row["selectable"] and row["retired"]), f"invalid lifecycle for {ident}")
        require(positive(row["revision"]), f"invalid artwork revision for {ident}")
        master = row["master"]
        require(isinstance(row["source"], str) and row["source"] in sources
                and isinstance(master, dict) and set(master) == {"reference", "sha256"}
                and text(master["reference"]) and matches(DIGEST, master["sha256"]), f"invalid provenance for {ident}")
        require(isinstance(row["variants"], list), f"invalid variants for {ident}")
        sizes = set()
        for item in row["variants"]:
            require(isinstance(item, dict) and set(item) == {"width", "height", "file", "bytes", "sha256"},
                    f"invalid variant fields for {ident}")
            size = item["width"]
            require(type(size) is int and size in SIZES and size not in sizes
                    and type(item["height"]) is int and item["height"] == size, f"invalid or duplicate size for {ident}")
            require(item["file"] == f"{ident}.r{row['revision']}.{size}.webp"
                    and positive(item["bytes"]) and item["bytes"] <= MAX_FILE
                    and matches(DIGEST, item["sha256"]), f"invalid file metadata for {ident}/{size}")
            sizes.add(size)
        require(sizes == SIZES, f"missing variant for {ident}")
        rows[ident] = row
        identities.add(artwork)
    return doc["release"], rows


def transition(before, after):
    old_release, old = before
    release, new = after
    require(release == old_release + 1, "expected consecutive catalogue releases")
    require(old.keys() <= new.keys(), "previous IDs must stay reserved")
    for ident, prior in old.items():
        current = new[ident]
        require(current["artwork_key"] == prior["artwork_key"], f"reassigned ID {ident}")
        require(current["revision"] >= prior["revision"], f"older revision for {ident}")
        if current["revision"] == prior["revision"]:
            require(current["master"]["sha256"] == prior["master"]["sha256"]
                    and sorted(current["variants"], key=lambda item: item["width"])
                    == sorted(prior["variants"], key=lambda item: item["width"]),
                    f"changed artwork without a new revision for {ident}")


def url(ident, item):
    return f"/_h/{item['sha256']}/avatars/{ident}-{item['width']}.webp"


def asset_bytes(data, size, label):
    require(data[:4] == b"RIFF" and data[8:12] == b"WEBP"
            and int.from_bytes(data[4:8], "little") + 8 == len(data), f"invalid WebP container: {label}")
    with Image.open(io.BytesIO(data), formats=("WEBP",)) as image:
        require(image.size == (size, size) and image.n_frames == 1, f"invalid WebP dimensions or animation: {label}")
        image.load()


def assets(catalogue, files):
    _, rows = catalogue
    for ident, row in rows.items():
        for item in row["variants"]:
            file = files / item["file"]
            require(file.is_file() and not file.is_symlink(), f"missing or linked variant: {file}")
            require(file.stat().st_size == item["bytes"], f"wrong byte count: {file}")
            data = file.read_bytes()
            require(len(data) == item["bytes"] and sha(data) == item["sha256"], f"digest mismatch: {file}")
            asset_bytes(data, item["width"], file)
            yield url(ident, item), data


def stage(catalogue, files, output, retained=None):
    """Build a dedicated asset-only Pages package and keep both URL sets if requested."""
    editions = [catalogue]
    if retained is not None:
        editions.append(retained)
        transition(*sorted(editions, key=lambda edition: edition[0]))
    else:
        require(catalogue[0] == 1, "a consecutive retained release is required after release 1")
    require(not output.exists() and not output.is_symlink(), "staging directory exists")
    index = {}
    with tempfile.TemporaryDirectory(dir=output.parent) as temp:
        build = Path(temp) / "stage"
        build.mkdir()
        for edition in editions:
            for path, data in assets(edition, files):
                if path in index:
                    continue
                dest = build / path.lstrip("/")
                dest.parent.mkdir(parents=True, exist_ok=True)
                dest.write_bytes(data)
                index[path] = {"bytes": len(data), "sha256": sha(data), "type": "image/webp"}
        write_worker(build, index)
        build.rename(output)
    return index


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("manifest", type=Path)
    actions = parser.add_subparsers(dest="action", required=True)
    actions.add_parser("lookup").add_argument("id")
    for action in ("validate", "stage"):
        command = actions.add_parser(action)
        command.add_argument("files", type=Path)
        command.add_argument("--retain", type=Path)
        if action == "stage":
            command.add_argument("output", type=Path)
    args = parser.parse_args()
    try:
        current = load(args.manifest)
        if args.action == "lookup":
            row = current[1].get(args.id)
            require(row is not None, f"unknown avatar ID {args.id}")
            print(encode({**row, "variants": [{**v, "url": url(args.id, v)} for v in row["variants"]]}).decode(), end="")
        else:
            retained = load(args.retain) if args.retain else None
            if args.action == "stage":
                index = stage(current, args.files, args.output, retained)
                print(f"{len(index)} unique WebP files in {args.output}")
            else:
                if retained is not None:
                    transition(retained, current)
                else:
                    require(current[0] == 1, "a previous release is required after release 1")
                totals = Counter()
                for path, data in assets(current, args.files):
                    totals[path.rsplit("-", 1)[1]] += len(data)
                figures = ", ".join(f"{size}: {size_bytes} bytes" for size, size_bytes in sorted(totals.items()))
                print(f"{len(current[1])} IDs, {figures}, total {totals.total()} bytes")
    except (ValueError, OSError) as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
