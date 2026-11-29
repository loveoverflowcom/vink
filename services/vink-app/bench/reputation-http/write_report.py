"""Report HTTP and SQLx timings from the five-arm Reputation scratch matrix."""
import argparse
from collections import Counter, defaultdict
import json
import math
from pathlib import Path
from statistics import mean

from matrix import ARMS, quantile


def read_cell(path):
    window = timing = None
    with path.open() as source:
        for line in source:
            if "WINDOW {" in line:
                window = json.loads(line.split("WINDOW ", 1)[1])
            elif "WRITE_TIMING {" in line:
                timing = json.loads(line.split("WRITE_TIMING ", 1)[1])
    if window is None:
        raise ValueError(f"missing HTTP samples in {path}")
    return window, timing


def measure_request(row, names, service):
    index, size, idle, elapsed, calls = row
    statement_us = Counter()
    previous = overlap = 0
    for identifier, duration, end in calls:
        statement = " ".join(names[str(identifier)].split())
        if not statement or duration <= 0 or end < previous:
            raise ValueError("invalid SQLx sample")
        overlap = max(overlap, previous - (end - duration))
        previous = end
        statement_us[statement] += duration / 1000
    if not {"acquire", "COMMIT"} <= statement_us.keys():
        raise ValueError("missing pool acquisition or commit")
    acquire = statement_us.pop("acquire")
    sql = sum(statement_us.values())
    return {
        "http_us": service[index], "acquire_us": acquire, "sql_us": sql,
        "other_server_us": elapsed / 1000 - acquire - sql,
        "other_http_us": service[index] - elapsed / 1000,
        "commit_us": statement_us["COMMIT"], "pool_size": size, "pool_idle": idle,
        "overlap_us": overlap / 1000, "statement_us": statement_us,
    }


def summarize(cells):
    service = []
    requests = []
    slow = []
    rates = []
    blocks = []
    for path in cells:
        window, timing = read_cell(path)
        writers = window["streams"][:2]
        elapsed = [v for writer in writers for v in writer["service_us"]]
        starts = [v for writer in writers for v in writer["start_us"]]
        service.extend(elapsed)
        blocks.append(quantile(elapsed, .95))
        rates.append(round(1e6 * (len(starts) - 1) / (max(starts) - min(starts)), 1))
        if timing is None:
            continue
        rows = timing["requests"]
        if sorted(r[0] for r in rows) != list(range(len(elapsed))):
            raise ValueError(f"missing or duplicate request IDs in {path}")
        measured = [measure_request(r, timing["names"], elapsed) for r in rows]
        requests.extend(measured)
        slow.extend(sorted(measured, key=lambda r: r["http_us"])[-math.ceil(.05 * len(rows)):])
    result = {
        "http_p50_p95_p99_us": [quantile(service, p) for p in (.5, .95, .99)],
        "p95_by_block_us": blocks, "issued_writes_s_by_block": rates,
    }
    if not requests:
        return result
    if len(requests) != len(service):
        raise ValueError("instrumentation differs between blocks")
    for key in ("acquire_us", "sql_us", "commit_us", "other_server_us", "other_http_us"):
        values = [row[key] for row in requests]
        result[f"{key}_p50_p95"] = [round(quantile(values, p), 1) for p in (.5, .95)]
    result["max_pool_size"] = max(row["pool_size"] for row in requests)
    result["zero_idle_pct"] = round(100 * mean(row["pool_idle"] == 0 for row in requests), 2)
    result["max_logged_overlap_us"] = round(max(row["overlap_us"] for row in requests), 1)
    result["slowest_5pct_mean_us"] = {
        key: round(mean(r[key] for r in slow), 1)
        for key in ("http_us", "acquire_us", "sql_us", "other_server_us", "other_http_us")
    }
    contributions = defaultdict(float)
    for row in slow:
        for label, cost in row["statement_us"].items():
            contributions[label] += cost
    result["slowest_5pct_statement_mean_us"] = {
        label: round(total / len(slow), 1) for label, total in contributions.items()
    }
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--prefix", default="", help="optional cell filename prefix including its separator")
    args = parser.parse_args()
    data = {}
    for arm in ARMS:
        pattern = f"{args.prefix}[0-9]*-{arm}.log"
        cells = sorted(args.directory.glob(pattern), key=lambda p: int(p.stem.split("-")[-2]))
        if not cells:
            parser.error(f"no cells matching {pattern}")
        block_ids = [int(p.stem.split("-")[-2]) for p in cells]
        if block_ids != list(range(len(cells))):
            parser.error(f"missing or duplicate block for {arm}")
        data[arm] = summarize(cells)
    baseline = data["off"]["p95_by_block_us"]
    for arm in data.values():
        arm["paired_p95_delta_pct"] = [
            round(100 * (v / b - 1), 2)
            for v, b in zip(arm["p95_by_block_us"], baseline, strict=True)
        ]
    print(json.dumps(data, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
