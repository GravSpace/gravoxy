#!/usr/bin/env python3
"""Aggregate k6 summary JSON files into a Markdown comparison table."""

import csv
import glob
import json
import os
import sys

TARGET_ORDER = ["upstream", "nginx-no-ka", "nginx-ka", "gravoxy"]
SCENARIO_ORDER = ["baseline", "payload", "post", "headers", "tls", "spike"]


def load_stats(out_dir):
    stats = {}
    path = os.path.join(out_dir, "stats.csv")
    if not os.path.exists(path):
        return stats
    with open(path, newline="") as f:
        for row in csv.DictReader(f):
            stats[(row["target"], row["scenario"])] = (
                row.get("cpu_perc", "-"),
                row.get("mem_usage", "-").split("/")[0].strip(),
            )
    return stats


def fmt_delta(val, ref):
    if ref <= 0:
        return "-"
    pct = ((val - ref) / ref) * 100.0
    sign = "+" if pct >= 0 else ""
    return f"{sign}{pct:.1f}%"


def main():
    if len(sys.argv) < 2:
        print("Usage: compare.py <results_dir>", file=sys.stderr)
        sys.exit(1)
    out_dir = sys.argv[1]
    stats = load_stats(out_dir)

    records = {}
    scenarios = set()
    targets = set()
    for path in sorted(glob.glob(os.path.join(out_dir, "*.json"))):
        name = os.path.basename(path)[:-5]
        matched = False
        for t in TARGET_ORDER:
            prefix = f"{t}-"
            if name.startswith(prefix):
                scenario = name[len(prefix):]
                target = t
                matched = True
                break
        if not matched:
            parts = name.split("-", 1)
            if len(parts) != 2:
                continue
            target, scenario = parts
        with open(path) as f:
            data = json.load(f)
        m = data.get("metrics", {})
        dur = m.get("http_req_duration", {}).get("values", {})
        rps = m.get("http_reqs", {}).get("values", {}).get("rate", 0.0)
        err = m.get("http_req_failed", {}).get("values", {}).get("rate", 0.0) * 100.0
        records[(target, scenario)] = {
            "rps": rps,
            "med": dur.get("med", 0.0),
            "p95": dur.get("p(95)", 0.0),
            "p99": dur.get("p(99)", 0.0),
            "err": err,
        }
        scenarios.add(scenario)
        targets.add(target)

    ordered_scenarios = [s for s in SCENARIO_ORDER if s in scenarios] + sorted(
        scenarios - set(SCENARIO_ORDER)
    )
    ordered_targets = [t for t in TARGET_ORDER if t in targets] + sorted(
        targets - set(TARGET_ORDER)
    )

    lines = [
        f"# Nginx vs Gravoxy k6 Benchmark Report",
        "",
        f"Source: `{os.path.basename(out_dir)}` | Access log Nginx: `{os.environ.get('NGINX_ACCESS_LOG', 'on')}`",
        "",
    ]

    if not records:
        lines.append("_No benchmark JSON files found._")
        print("\n".join(lines))
        return

    for scenario in ordered_scenarios:
        lines.append(f"## Scenario: `{scenario}`")
        lines.append("")
        lines.append("| Target | RPS | Δ vs nginx-no-ka | Δ vs nginx-ka | p50 (ms) | p95 (ms) | p99 (ms) | Err % | CPU | Mem |")
        lines.append("| :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |")
        noka_rps = records.get(("nginx-no-ka", scenario), {}).get("rps", 0.0)
        ka_rps = records.get(("nginx-ka", scenario), {}).get("rps", 0.0)
        for target in ordered_targets:
            rec = records.get((target, scenario))
            if not rec:
                continue
            cpu, mem = stats.get((target, scenario), ("-", "-"))
            d_noka = "-" if target in ("nginx-no-ka", "upstream") else fmt_delta(rec["rps"], noka_rps)
            d_ka = "-" if target in ("nginx-ka", "upstream") else fmt_delta(rec["rps"], ka_rps)
            lines.append(
                f"| `{target}` | {rec['rps']:.1f} | {d_noka} | {d_ka} | "
                f"{rec['med']:.2f} | {rec['p95']:.2f} | {rec['p99']:.2f} | "
                f"{rec['err']:.2f}% | {cpu} | {mem} |"
            )
        lines.append("")

    print("\n".join(lines))


if __name__ == "__main__":
    main()
