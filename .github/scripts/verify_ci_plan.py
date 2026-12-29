"""Check scoped planner outputs on a GitHub runner using commits with one changed path."""
import json
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory


def git(*args, env=None):
    return subprocess.check_output(["git", *args], env=env, text=True).strip()


def commit(tree, *parents):
    args = [arg for parent in parents for arg in ("-p", parent)]
    return git(
        "-c", "user.name=CI planner fixture", "-c", "user.email=ci@example.invalid",
        "-c", "commit.gpgsign=false", "commit-tree", tree, *args, "-m", "CI planner fixture",
    )


def check_web_groups(plan):
    """An input every lane depends on selects each Web command; ci.py must know the same ones."""
    from ci import WEB_GROUPS

    planned = [
        check["args"] for check in plan["checks"]
        if check["args"][:2] in (["verify", "web"], ["verify", "admin"])
    ]
    if not plan["fallback"] or sorted(planned) != sorted(WEB_GROUPS):
        raise SystemExit(f"ci.py WEB_GROUPS differs from the planner: {planned}")


def verify():
    head = git("rev-parse", "HEAD")
    tree = git("rev-parse", "HEAD^{tree}")
    if git("status", "--porcelain") or head != os.environ.get("GITHUB_SHA"):
        raise SystemExit("expected a clean checkout of the pinned CI commit")
    if subprocess.run(["git", "symbolic-ref", "-q", "HEAD"], capture_output=True).returncode != 1:
        raise SystemExit("expected a detached PR merge checkout")

    cases = [
        ("docs/engineering/README.md", "quick", ["verify", "static", "docs"]),
        ("xtask/src/doctor.rs", "quick", ["verify", "unit", "xtask"]),
        ("apps/vink-web/e2e/draft-pagination-smoke.mjs", "web", ["verify", "web", "--scenario", "desk"]),
    ]
    with TemporaryDirectory(dir=os.environ["RUNNER_TEMP"]) as scratch:
        temp = Path(scratch)
        index = dict(os.environ, GIT_INDEX_FILE=str(temp / "index"))
        event_file = temp / "event.json"
        try:
            for path, lane, command in cases:
                git("read-tree", tree, env=index)
                git("update-index", "--force-remove", "--", path, env=index)
                base = commit(git("write-tree", env=index))
                feature = commit(tree, base)
                merge = commit(tree, base, feature)
                git("switch", "--quiet", "--detach", merge)
                event_file.write_text(json.dumps({
                    "action": "opened",
                    "pull_request": {"base": {"sha": base}, "head": {"sha": feature}},
                }))
                env = dict(
                    os.environ,
                    GITHUB_EVENT_NAME="pull_request",
                    GITHUB_EVENT_PATH=str(event_file),
                    GITHUB_OUTPUT=str(temp / "outputs"),
                    GITHUB_SHA=merge,
                    RUNNER_TEMP=scratch,
                )
                print(f"Testing planner fixture for {path}", flush=True)
                subprocess.run([sys.executable, "-B", ".github/scripts/ci.py", "plan"], env=env, check=True)
                result = json.loads((temp / "vink-ci-plan.json").read_text())
                planned = result["changed_plan"]
                if planned is None or (planned["base"], planned["head"]) != (base, merge):
                    raise SystemExit(f"unexpected event refs in plan for {path}")
                selected = {k: v for k, v in result["commands"].items() if v}
                if result["mode"] != "scoped" or set(selected) != {lane} or command not in selected[lane]:
                    raise SystemExit(f"unexpected plan for {path}: {result['mode']} {selected}")
            git("read-tree", tree, env=index)
            git("update-index", "--force-remove", "--", "Cargo.lock", env=index)
            base = commit(git("write-tree", env=index))
            wide = commit(tree, base)
            git("switch", "--quiet", "--detach", wide)
            print("Testing Web groups of a workspace-wide change", flush=True)
            check_web_groups(json.loads(subprocess.check_output(
                ["cargo", "xtask", "verify", "changed", "--base", base,
                 "--head", wide, "--plan", "--json"],
                text=True,
            )))
        finally:
            git("switch", "--quiet", "--detach", head)


if __name__ == "__main__":
    verify()
