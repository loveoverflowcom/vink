"""Project changed-verification selectors onto the existing GitHub Actions runners."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time
import urllib.request


# Every Web command of `verify changed`, in run order. A pull request runs the part its
# diff selects; `develop` runs them all. verify_ci_plan.py compares this list with the planner.
WEB_GROUPS = [command.split() for command in (
    "verify admin",
    "verify web",
    "verify web --scenario account-deletion --scenario admin-analytics --scenario collections "
    "--scenario evaluator-message --scenario moderator-review --scenario reputation "
    "--scenario taxonomy-playground",
    "verify web --scenario standalone",
    "verify web --scenario perf-baseline --scenario return-position --release",
)]
FULL = {
    "quick": [["verify", "quick"]],
    "discussion": [["verify", "discussion"]],
    "expressions": [["verify", "expressions"]],
    "postgres": [["verify", "postgres"]],
    "web": [["verify", "web"]],
    "ui_preview": [["ui-preview", "leptos", "verify"]],
    "ui_cmp": [["ui-preview", "cmp", "verify"]],
}


COMPLETE = {**FULL, "web": WEB_GROUPS}


class FullVerification(Exception):
    """The event or plan requires the full CI baseline."""


def ancestor(base, head):
    return (
        isinstance(base, str)
        and isinstance(head, str)
        and re.fullmatch(r"[0-9a-f]{40}", base)
        and re.fullmatch(r"[0-9a-f]{40}", head)
        and subprocess.run(["git", "merge-base", "--is-ancestor", base, head]).returncode == 0
    )


def last_green_push(branch):
    """Head of the newest push run of this workflow that passed on the branch.

    A run that failed or was replaced in the queue proves nothing about its own commits, so the
    next run starts from the last commit whose selected lanes all passed.
    """
    url = (
        f"{os.environ['GITHUB_API_URL']}/repos/{os.environ['GITHUB_REPOSITORY']}"
        f"/actions/workflows/ci.yml/runs?branch={branch}&event=push&status=success&per_page=1"
    )
    request = urllib.request.Request(url, headers={
        "Accept": "application/vnd.github+json",
        "Authorization": f"Bearer {os.environ['GITHUB_TOKEN']}",
    })
    try:
        with urllib.request.urlopen(request, timeout=30) as response:
            return json.load(response)["workflow_runs"][0]["head_sha"]
    except (OSError, ValueError, LookupError, TypeError) as error:
        raise FullVerification("last green push run is unavailable") from error


def diff_base(event_name, event, head):
    if event_name in ("schedule", "workflow_dispatch"):
        raise FullVerification(event_name)
    if event_name == "push":
        base = last_green_push(event["ref"].removeprefix("refs/heads/"))
    elif event_name == "pull_request":
        pr = event["pull_request"]
        base = pr["base"]["sha"]
    else:
        raise FullVerification("unrecognized event")

    if (
        not isinstance(base, str)
        or not re.fullmatch(r"[0-9a-f]{40}", base)
        or base == head
        or subprocess.run(["git", "cat-file", "-e", f"{base}^{{commit}}"]).returncode != 0
    ):
        raise FullVerification("event base is unavailable or equals the checked-out head")
    if event_name == "pull_request":
        # Jobs test GitHub's merge commit. The diff starts at the exact base used to make it.
        parents = subprocess.check_output(["git", "show", "-s", "--format=%P", head], text=True).split()
        if parents != [base, pr["head"]["sha"]]:
            raise FullVerification("pull request merge commit differs from the event")
    return base


def validate_planner_range(event_name, event, base, head):
    if event_name == "push" and event.get("forced") is not False:
        raise FullVerification("forced push or missing push metadata")
    if event_name == "pull_request" and event["action"] == "synchronize" and not ancestor(
        event.get("before"), event.get("after")
    ):
        raise FullVerification("non-fast-forward PR update or missing update range")
    if not ancestor(base, head):
        raise FullVerification("event base is not an ancestor of the checked-out head")


def lane_commands(plan, base, head):
    if (
        plan["schema_version"] != 1
        or plan["scope"] != "committed"
        or (plan["base"], plan["merge_base"], plan["head"]) != (base, base, head)
        or not re.fullmatch(r"[0-9a-f]{16}", plan["plan_id"])
    ):
        raise FullVerification("unexpected plan schema or scope")
    if plan["unknown"] or plan["fallback"]:
        raise FullVerification("changed-verification planner requested fallback")
    if any(
        path in ("xtask/src/changed.rs", "xtask/src/cli.rs", "xtask/src/main.rs", "xtask/src/plan.rs")
        or path.startswith((".github/workflows/", ".github/actions/", ".github/scripts/", "xtask/src/changed/"))
        for path in plan["paths"]
    ):
        raise FullVerification("CI or planner implementation changed")
    if not plan["checks"] and (plan["status"] != "NO_WORK" or plan["paths"]):
        raise FullVerification("nonempty diff has no automated selector")

    lanes = {lane: [] for lane in FULL}
    for check in plan["checks"]:
        args = check["args"]
        if args == ["ui-preview", "cmp", "verify"]:
            lanes["ui_cmp"].append(args)
        elif args == ["verify", "kani"]:
            # Kani runs locally; CI skips it without falling back to full.
            continue
        elif args == ["verify", "preview"]:
            # Keep the same preview command and capture as the former CI Web step.
            lanes["ui_preview"].extend(FULL["ui_preview"])
        elif args == ["verify", "admin"]:
            lanes["web"].append(args)
        elif args[0] == "verify" and args[1] == "api":
            if len(args) >= 3 and args[2] == "contract":
                lanes["quick"].append(args)
            elif len(args) >= 3 and args[2] in ("pg", "live"):
                lanes["postgres"].append(args)
            else:
                raise FullVerification("verify api overview spans multiple CI lanes")
        elif args[0] == "verify" and args[1] in ("static", "check", "unit", "quick"):
            lanes["quick"].append(args)
        elif args[0] == "verify" and args[1] in ("discussion", "expressions", "postgres", "web"):
            lanes[args[1]].append(args)
        else:
            raise FullVerification("selector has no CI lane")
    return lanes


def with_full_baseline(scoped, full=COMPLETE):
    return {
        lane: baseline + [args for args in scoped[lane] if args not in baseline]
        for lane, baseline in full.items()
    }


def complete_web(scoped):
    """On develop a diff that reaches every Web route also runs the opt-in and release groups."""
    if ["verify", "web"] not in scoped["web"]:
        return scoped
    return {**scoped, "web": with_full_baseline(scoped)["web"]}


def plan_workflow():
    plan = None
    # A pull request that needs the full baseline still leaves the extra Web groups to develop.
    full = FULL if os.environ.get("GITHUB_EVENT_NAME") == "pull_request" else COMPLETE
    try:
        head = os.environ["GITHUB_SHA"]
        if subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip() != head:
            raise FullVerification("checkout does not match GITHUB_SHA")
        event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())
        event_name = os.environ["GITHUB_EVENT_NAME"]
        pull_request = event_name == "pull_request"
        labelled = pull_request and any(
            label["name"] == "ci:full" for label in event["pull_request"].get("labels", [])
        )
        if labelled:
            full = COMPLETE
        base = diff_base(event_name, event, head)
        validate_planner_range(event_name, event, base, head)
        plan = json.loads(subprocess.check_output(
            ["cargo", "xtask", "verify", "changed", "--base", base, "--head", head, "--plan", "--json"]
            + (["--pr"] if pull_request else []),
            text=True,
        ))
        commands = lane_commands(plan, base, head)
        mode = "scoped"
        reason = "changed verification"
        if labelled:
            commands, mode, reason = with_full_baseline(commands), "full", "ci:full label"
        elif not pull_request:
            commands = complete_web(commands)
    except FullVerification as error:
        commands, mode, reason = full, "full", str(error)
    except (OSError, ValueError, KeyError, IndexError, TypeError, subprocess.CalledProcessError) as error:
        print(f"Could not compute a scoped CI plan: {error}", file=sys.stderr)
        commands, mode, reason = full, "full", "planner or event input error"

    deferred = []
    if full is FULL:
        deferred = plan["deferred"] if mode == "scoped" else [
            " ".join(args) for args in WEB_GROUPS if args not in FULL["web"]
        ]
    report = {"mode": mode, "reason": reason, "commands": commands, "changed_plan": plan}
    Path(os.environ["RUNNER_TEMP"], "vink-ci-plan.json").write_text(json.dumps(report, indent=2) + "\n")
    with Path(os.environ["GITHUB_OUTPUT"]).open("a") as outputs:
        for lane, args in commands.items():
            print(f"{lane}={json.dumps(args, separators=(',', ':'))}", file=outputs)
        print(f"mode={mode}", f"reason={reason}", f"deferred={', '.join(deferred)}", sep="\n", file=outputs)
    print(f"Verification plan: {mode} ({reason})")
    for lane, args in commands.items():
        print(f"  {lane}: {args}")
    print(f"Web left to develop: {', '.join(deferred) or 'none'}")


def _is_maven_rate_limited(output):
    lowered = output.lower()
    return (
        "status code 429" in lowered
        or "http 429" in lowered
        or "http/1.1 429" in lowered
        or "too many requests" in lowered
    )


def _run_ui_cmp_with_rate_limit_retry(cmd):
    for attempt in (1, 2):
        with subprocess.Popen(
            cmd,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            errors="replace",
        ) as proc:
            lines = []
            assert proc.stdout is not None
            for line in proc.stdout:
                sys.stdout.write(line)
                sys.stdout.flush()
                lines.append(line)
            returncode = proc.wait()
        if returncode == 0:
            return
        output = "".join(lines)
        if attempt == 1 and _is_maven_rate_limited(output):
            print("Maven Central returned HTTP 429; waiting 20s before retrying once...", flush=True)
            time.sleep(20)
            continue
        raise subprocess.CalledProcessError(returncode, cmd)


def run_lane(lane):
    # Missing outputs after plan job failure require the full baseline, never an empty run.
    value = os.environ.get("CI_CHECKS")
    commands = json.loads(value) if value else FULL[lane]
    if not commands:
        raise SystemExit(f"CI scheduled lane {lane} without a selector")
    # A pull request wants the first failure early. On develop one failure must not hide the
    # result of the other commands.
    keep_going = os.environ.get("GITHUB_EVENT_NAME") in ("push", "workflow_dispatch")
    failed = []
    for args in commands:
        cmd = ["cargo", "xtask", *args]
        print(f"+ {' '.join(cmd)}", flush=True)
        try:
            if lane == "ui_cmp":
                _run_ui_cmp_with_rate_limit_retry(cmd)
            else:
                subprocess.run(cmd, check=True)
        except subprocess.CalledProcessError:
            if not keep_going:
                raise
            failed.append(" ".join(cmd))
            print(f"FAILED {failed[-1]}", flush=True)
    if failed:
        raise SystemExit(f"{len(failed)} of {len(commands)} commands failed: {'; '.join(failed)}")


if __name__ == "__main__":
    match sys.argv[1:]:
        case ["plan"]:
            plan_workflow()
        case ["run", lane] if lane in FULL:
            run_lane(lane)
        case _:
            raise SystemExit("usage: ci.py plan | run LANE")
