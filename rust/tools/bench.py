#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Check and summarise the results of benchmarks.

    bench.py FILE.json...

Reads each document and the table beside it, checks that both have the same
frames, and computes the percentiles again. Prints milliseconds of the measured
frames of all repetitions. Fails if anything does not agree.
"""
import csv
import json
import sys
from pathlib import Path

SCHEMA = "ps5vk-benchmark-2"
TIMES = {"frame": "interval_ns", "CPU": "cpu_ns", "waiting": "wait_ns",
         "present": "present_ns", "GPU": "gpu_ns"}


def summary(values):
    """Nearest rank, or None without values."""
    ordered = sorted(values)
    if not ordered:
        return None
    rank = lambda percent: ordered[-(-len(ordered) * percent // 100) - 1]
    return {"p50": rank(50), "p95": rank(95), "p99": rank(99), "max": ordered[-1]}


def rows(document):
    """The cells that the table must have."""
    for series in document["series"]:
        for frame in series["frames"]:
            cells = {"sample": document["sample"], "load": document["load"],
                     "mode": series["mode"], "repetition": series["repetition"],
                     "frame": frame["frame"], "measured": int(frame["measured"])}
            cells |= {key: frame[key] for key in TIMES.values()}
            times = frame["pass_ns"] or [None] * len(series["passes"])
            for info, time in zip(series["passes"], times, strict=True):
                cells[f"pass {info['name']}_ns"] = time
            yield {key: "" if value is None else str(value) for key, value in cells.items()}


def measured(series):
    """Lists of times by name, of the frames that count."""
    frames = [f for f in series["frames"] if f["measured"]]
    times = {name: [f[key] for f in frames if f[key] is not None]
             for name, key in TIMES.items()}
    for at, info in enumerate(series["passes"]):
        times[info["name"]] = [f["pass_ns"][at] for f in frames if f["pass_ns"]]
    return times


def check(path):
    document = json.loads(path.read_text(encoding="utf-8"))
    name = path.stem
    if document["schema"] != SCHEMA:
        return f"{name}: unknown schema {document['schema']}"
    if document["omitted"]:
        print(f"{name}: omitted, {document['omitted']}")
        return None
    if document["failure"]:
        print(f"{name}: FAILED, {document['failure']}")
    with path.with_suffix(".csv").open(encoding="utf-8", newline="") as file:
        table = list(csv.DictReader(file))
    # Series without a pass leave its cell empty.
    expected = [{key: row.get(key, "") for key in table[0]} for row in rows(document)] if table else []
    if table != expected or len(table) != sum(len(s["frames"]) for s in document["series"]):
        return f"{name}: the table is not of this document"
    protocol, all_times = document["protocol"], {}
    for series in document["series"]:
        if [f["frame"] for f in series["frames"]] != list(range(protocol["warmup"] + protocol["frames"])):
            return f"{name}: frames are missing"
        times = measured(series)
        if {key: summary(values) for key, values in times.items()} != series["summary"]:
            return f"{name}: the summary is wrong"
        for key, values in times.items():
            all_times.setdefault(key, []).extend(values)
    if document["complete"] != (len(document["series"]) == protocol["repeats"]):
        return f"{name}: the number of series is wrong"
    width, height = document["screen"]
    print(f"{name}: {document['gpu']['name']}, {width}x{height}, {len(document['series'])} x "
          f"{protocol['frames']} frames{'' if document['complete'] else ', INCOMPLETE'}")
    for key, values in all_times.items():
        found = summary(values)
        cells = [f"{found[p] / 1e6:9.3f}" for p in ("p50", "p95", "p99", "max")] if found else ["unavailable"]
        print(f"  {key:16}", *cells)
    return None


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    problems = [problem for path in sys.argv[1:] if (problem := check(Path(path)))]
    if problems:
        sys.exit("\n".join(problems))


if __name__ == "__main__":
    main()
