"""Run a balanced Reputation HTTP comparison, one fresh scratch database per cell."""
import argparse
import json
import math
import os
from pathlib import Path
import subprocess
import sys
from urllib.parse import unquote, urlsplit


ARMS = ("off", "producer", "worker", "reads", "all")
ROOT = Path(__file__).resolve().parents[4]


def quantile(values, fraction):
    ordered = sorted(values)
    return ordered[math.ceil(fraction * len(ordered)) - 1]


def window(args, url, arm, label, arrivals):
    env = dict(os.environ, DATABASE_URL=url, VINK_TEST_DATABASE_URL=url,
               VINK_BENCH_ARM=arm, VINK_BENCH_AUTHORS=str(args.authors),
               VINK_BENCH_RUNTIME=args.runtime)
    env.pop("VINK_BENCH_ARRIVALS", None)
    if arrivals is not None:
        env["VINK_BENCH_ARRIVALS"] = json.dumps(arrivals, separators=(",", ":"))
    cmd = [sys.executable, "tools/local-budget", "run", "--low-disk", "--samples", "--",
           "cargo", "test", "-p", "vink-app", "--test", "postgres", "mixed_factorial",
           "--", "--ignored", "--nocapture"]
    logfile = args.output / f"{label}-{arm}.log"
    found = []
    with logfile.open("x") as log, subprocess.Popen(
        cmd, cwd=ROOT, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True
    ) as proc:
        for line in proc.stdout:
            safe = line.replace(url, "[scratch URL]")
            password = urlsplit(url).password
            if password:
                safe = safe.replace(password, "[redacted]").replace(unquote(password), "[redacted]")
            log.write(safe)
            if "WINDOW {" in line:
                found.append(json.loads(line.split("WINDOW ", 1)[1]))
        if proc.wait() or len(found) != 1:
            raise RuntimeError(f"cell failed, inspect {logfile}")
    return found[0]


def write_times(result):
    return [latency for stream in result["streams"][:2] for latency in stream["service_us"]]


def replay_writers(result, arrivals):
    starts, lag, completion = [], [], []
    for stream, goals in zip(result["streams"][:2], arrivals[:2], strict=True):
        for sent, service, goal in zip(stream["start_us"], stream["service_us"], goals, strict=True):
            starts.append(sent)
            lag.append(sent - goal)
            completion.append(sent + service - goal)
    issued = 1_000_000 * (len(starts) - 1) / (max(starts) - min(starts))
    return {
        "issued_per_s": round(issued, 1),
        "dispatch_lag_p50_p95_us": [quantile(lag, .5), quantile(lag, .95)],
        "scheduled_completion_p50_p95_us": [quantile(completion, .5), quantile(completion, .95)],
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--authors", type=int, choices=(10_000, 100_000), required=True)
    parser.add_argument("--runtime", choices=("single", "multi"), required=True)
    parser.add_argument("--schedule", choices=("closed", "replay"), required=True)
    parser.add_argument("--arrivals", type=Path, help="reuse a saved five-stream replay trace")
    parser.add_argument("--rounds", type=int, default=5)
    parser.add_argument("--output", type=Path, required=True, help="new evidence directory outside the checkout")
    args = parser.parse_args()
    url = os.environ.get("VINK_TEST_DATABASE_URL", "")
    if urlsplit(url).hostname not in {"localhost", "127.0.0.1", "::1"}:
        parser.error("set VINK_TEST_DATABASE_URL to the loopback PostgreSQL scratch instance")
    if args.rounds < 1 or (args.arrivals and args.schedule != "replay"):
        parser.error("use positive rounds and supply a trace only with replay")
    args.output = args.output.resolve()
    if args.output.is_relative_to(ROOT):
        parser.error("--output must be outside the checkout")
    args.output.mkdir(mode=0o700)
    head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    trace = None
    if args.schedule == "replay":
        if args.arrivals:
            trace = json.loads(args.arrivals.read_text())
        else:
            reference = window(args, url, "off", "reference", None)
            trace = [stream["start_us"] for stream in reference["streams"]]
        if len(trace) != 5 or any(len(stream) != 200 for stream in trace):
            parser.error("expected five streams of 200 dispatch offsets in microseconds")
        (args.output / "arrivals.json").write_text(json.dumps(trace))
    samples = {arm: [] for arm in ARMS}
    with (args.output / "summary.log").open("x", buffering=1) as summary:
        print("head", head, "authors", args.authors, "runtime", args.runtime,
              "schedule", args.schedule, "rounds", args.rounds, file=summary)
        for block in range(args.rounds):
            order = [0, 1, 4, 2, 3]
            if (block // len(ARMS)) % 2:
                order.reverse()
            for position in order:
                arm = ARMS[(block + position) % len(ARMS)]
                result = window(args, url, arm, block, trace)
                latency = write_times(result)
                samples[arm].append(latency)
                print(block, arm, "write_p95_us", quantile(latency, .95),
                      "wal_bytes", result["wal_bytes"], "applied", result["applied"],
                      "drain_us", result["drain_us"], file=summary)
                if trace is not None:
                    print(block, arm, "replay_writers", json.dumps(replay_writers(result, trace)), file=summary)
        for arm in ARMS:
            pooled = [v for block in samples[arm] for v in block]
            print(arm, "p50/p95/p99_us", *(quantile(pooled, f) for f in (.5, .95, .99)),
                  "paired_p95_delta_pct",
                  [round(100 * (quantile(a, .95) / quantile(b, .95) - 1), 2)
                   for a, b in zip(samples[arm], samples["off"])], file=summary)


if __name__ == "__main__":
    main()
