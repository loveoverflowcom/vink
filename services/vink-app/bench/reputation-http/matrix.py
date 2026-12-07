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
# Five streams (two writers, three readers), each dispatching every `interval` microseconds.
FIXED_PHASES = (0, 5, 1, 3, 7)
ROOT = Path(__file__).resolve().parents[4]


def quantile(values, fraction):
    ordered = sorted(values)
    return ordered[math.ceil(fraction * len(ordered)) - 1]


def window(args, url, arm, label, arrivals):
    env = dict(os.environ, DATABASE_URL=url, VINK_TEST_DATABASE_URL=url,
               VINK_BENCH_ARM=arm, VINK_BENCH_AUTHORS=str(args.authors),
               VINK_BENCH_RUNTIME=args.runtime, VINK_BENCH_WORKER=args.worker,
               VINK_BENCH_REQUESTS=str(args.requests))
    env.pop("VINK_BENCH_ARRIVALS", None)
    if arrivals is not None:
        env["VINK_BENCH_ARRIVALS"] = json.dumps(arrivals, separators=(",", ":"))
    cmd = ["cargo", "test", "-p", "vink-app", "--test", "postgres", "mixed_factorial",
           "--", "--ignored", "--nocapture"]
    if args.launcher == "local-budget":
        cmd = [sys.executable, "tools/local-budget", "run", "--low-disk", "--samples", "--", *cmd]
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
    span = max(starts) - min(starts)
    issued = round(1_000_000 * (len(starts) - 1) / span, 1) if span else None
    return {
        "issued_per_s": issued,
        "dispatch_lag_p50_p95_us": [quantile(lag, .5), quantile(lag, .95)],
        "scheduled_completion_p50_p95_us": [quantile(completion, .5), quantile(completion, .95)],
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--authors", type=int, choices=(10_000, 100_000, 1_000_000), required=True)
    parser.add_argument("--runtime", choices=("single", "multi"), required=True)
    parser.add_argument("--schedule", choices=("closed", "replay", "fixed"), required=True,
                        help="closed: one outstanding request per stream; replay: reuse an OFF trace; "
                        "fixed: every stream dispatches every --interval-us with phases 0,5,1,3,7 tenths")
    parser.add_argument("--interval-us", type=int, default=2000,
                        help="fixed schedule period per stream (2000 = 1000 writes/s over two writers)")
    parser.add_argument("--requests", type=int, default=200, help="measured requests per stream")
    parser.add_argument("--worker", choices=("inline", "process"), default="inline",
                        help="process runs vink-worker for every arm, enabling only its Reputation job in worker/all")
    parser.add_argument("--arms", default=",".join(ARMS),
                        help="comma-separated subset of " + ",".join(ARMS) + " (must include off)")
    parser.add_argument("--launcher", choices=("local-budget", "direct"), default="local-budget",
                        help="direct runs cargo in the caller's own resource scope (e.g. a Linux systemd scope)")
    parser.add_argument("--arrivals", type=Path, help="reuse a saved five-stream replay trace")
    parser.add_argument("--rounds", type=int, default=5)
    parser.add_argument("--output", type=Path, required=True, help="new evidence directory outside the checkout")
    args = parser.parse_args()
    url = os.environ.get("VINK_TEST_DATABASE_URL", "")
    if urlsplit(url).hostname not in {"localhost", "127.0.0.1", "::1"}:
        parser.error("set VINK_TEST_DATABASE_URL to the loopback PostgreSQL scratch instance")
    if args.rounds < 1 or (args.arrivals and args.schedule != "replay"):
        parser.error("use positive rounds and supply a trace only with replay")
    arms = tuple(args.arms.split(","))
    if "off" not in arms or len(set(arms)) != len(arms) or not set(arms) <= set(ARMS):
        parser.error("--arms must be distinct names from " + ",".join(ARMS) + " including off")
    if not 1 <= args.requests <= 20_000 or args.interval_us < 1:
        parser.error("--requests must be 1..20000 and --interval-us positive")
    args.output = args.output.resolve()
    if args.output.is_relative_to(ROOT):
        parser.error("--output must be outside the checkout")
    args.output.mkdir(mode=0o700)
    head = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    dirty = bool(subprocess.check_output(["git", "status", "--porcelain"], cwd=ROOT))
    trace = None
    if args.schedule == "fixed":
        trace = [[args.interval_us * j + args.interval_us * phase // 10 for j in range(args.requests)]
                 for phase in FIXED_PHASES]
        (args.output / "arrivals.json").write_text(json.dumps(trace))
    elif args.schedule == "replay":
        if args.arrivals:
            trace = json.loads(args.arrivals.read_text())
        else:
            reference = window(args, url, "off", "reference", None)
            trace = [stream["start_us"] for stream in reference["streams"]]
        if not isinstance(trace, list) or len(trace) != 5 or any(
            not isinstance(stream, list) or len(stream) != args.requests
            or any(type(offset) is not int or offset < 0 for offset in stream)
            or stream != sorted(stream)
            for stream in trace
        ):
            parser.error(f"expected five streams of {args.requests} nonnegative, sorted microsecond offsets")
        (args.output / "arrivals.json").write_text(json.dumps(trace))
    samples = {arm: [] for arm in arms}
    with (args.output / "summary.log").open("x", buffering=1) as summary:
        print("head", head, "dirty", dirty, "authors", args.authors, "runtime", args.runtime,
              "schedule", args.schedule, "rounds", args.rounds, "requests", args.requests,
              "worker", args.worker, "arms", ",".join(arms), "launcher", args.launcher,
              "interval_us", args.interval_us if args.schedule == "fixed" else None, file=summary)
        for block in range(args.rounds):
            # Rotate each arm through every position; alternate cycles run in reverse.
            order = [0, 1, 4, 2, 3] if len(arms) == 5 else list(range(len(arms)))
            if (block // len(arms)) % 2:
                order.reverse()
            for position in order:
                arm = arms[(block + position) % len(arms)]
                result = window(args, url, arm, block, trace)
                latency = write_times(result)
                samples[arm].append(latency)
                print(block, arm, "write_p95_us", quantile(latency, .95),
                      "wal_bytes", result["wal_bytes"], "applied", result["applied"],
                      "drain_us", result["drain_us"], "max_age_ms", result["max_sampled_age_ms"],
                      "peak_sampled_backlog", result["peak_sampled_backlog"],
                      "remaining", result["remaining"], "foreground_us", result["foreground_us"],
                      "app_pg_cpu_s", result["cpu_s"], "worker_cpu_s", result["worker_cpu_s"], file=summary)
                reads = {}
                for stream in result["streams"][2:]:
                    reads.setdefault(stream["route"], []).extend(stream["service_us"])
                for route, timings in reads.items():
                    print(block, arm, route, "read_p50/p95/p99_us",
                          *(quantile(timings, f) for f in (.5, .95, .99)), file=summary)
                if trace is not None:
                    print(block, arm, "replay_writers", json.dumps(replay_writers(result, trace)), file=summary)
        for arm in arms:
            pooled = [v for block in samples[arm] for v in block]
            print(arm, "p50/p95/p99_us", *(quantile(pooled, f) for f in (.5, .95, .99)),
                  "paired_p95_delta_pct",
                  [round(100 * (quantile(a, .95) / quantile(b, .95) - 1), 2)
                   for a, b in zip(samples[arm], samples["off"])], file=summary)


if __name__ == "__main__":
    main()
