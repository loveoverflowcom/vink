"""Project changed-verification selectors onto the existing GitHub Actions runners."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time


FULL = {
    "quick": [["verify", "quick"]],
    "discussion": [["verify", "discussion"]],
    "expressions": [["verify", "expressions"]],
    "postgres": [["verify", "postgres"]],
    "web": [["verify", "web"]],
    "ui_preview": [["ui-preview", "leptos", "verify"]],
    "ui_cmp": [["ui-preview", "cmp", "verify"]],
}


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


def diff_base(event_name, event, head):
    if event_name in ("schedule", "workflow_dispatch"):
        raise FullVerification(event_name)
    if event_name == "push":
        base = event["before"]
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


def with_full_baseline(scoped):
    return {
        lane: baseline + [args for args in scoped[lane] if args not in baseline]
        for lane, baseline in FULL.items()
    }


def plan_workflow():
    plan = None
    try:
        head = os.environ["GITHUB_SHA"]
        if subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip() != head:
            raise FullVerification("checkout does not match GITHUB_SHA")
        event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())
        event_name = os.environ["GITHUB_EVENT_NAME"]
        base = diff_base(event_name, event, head)
        validate_planner_range(event_name, event, base, head)
        plan = json.loads(subprocess.check_output(
            ["cargo", "xtask", "verify", "changed", "--base", base, "--head", head, "--plan", "--json"],
            text=True,
        ))
        commands = lane_commands(plan, base, head)
        mode = "scoped"
        reason = "changed verification"
        if event_name == "pull_request" and any(
            label["name"] == "ci:full" for label in event["pull_request"].get("labels", [])
        ):
            commands, mode, reason = with_full_baseline(commands), "full", "ci:full label"
    except FullVerification as error:
        commands, mode, reason = FULL, "full", str(error)
    except (OSError, ValueError, KeyError, IndexError, TypeError, subprocess.CalledProcessError) as error:
        print(f"Could not compute a scoped CI plan: {error}", file=sys.stderr)
        commands, mode, reason = FULL, "full", "planner or event input error"

    report = {"mode": mode, "reason": reason, "commands": commands, "changed_plan": plan}
    Path(os.environ["RUNNER_TEMP"], "vink-ci-plan.json").write_text(json.dumps(report, indent=2) + "\n")
    with Path(os.environ["GITHUB_OUTPUT"]).open("a") as outputs:
        for lane, args in commands.items():
            print(f"{lane}={json.dumps(args, separators=(',', ':'))}", file=outputs)
        print(f"mode={mode}", f"reason={reason}", sep="\n", file=outputs)
    print(f"Verification plan: {mode} ({reason})")
    for lane, args in commands.items():
        print(f"  {lane}: {args}")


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
    for args in commands:
        cmd = ["cargo", "xtask", *args]
        print(f"+ {' '.join(cmd)}", flush=True)
        if lane == "ui_cmp":
            _run_ui_cmp_with_rate_limit_retry(cmd)
        else:
            subprocess.run(cmd, check=True)


if __name__ == "__main__":
    match sys.argv[1:]:
        case ["plan"]:
            plan_workflow()
        case ["run", lane] if lane in FULL:
            run_lane(lane)
        case _:
            raise SystemExit("usage: ci.py plan | run LANE")
