#!/usr/bin/env python3
"""Compare two Silk installations on paired clean SQLbench builds."""

import argparse
import json
import os
from pathlib import Path
import random
from statistics import median
import subprocess
import sys
import tempfile


PAIRS = 11


def check_database(exe, fixtures, output):
    csv = fixtures / "csv"
    output.unlink(missing_ok=True)
    subprocess.run([exe, "load", output, csv / "golden_customers.csv",
                    csv / "golden_orders.csv"], check=True, timeout=30)
    if output.read_bytes() != (fixtures / "golden.db").read_bytes():
        raise SystemExit(f"{exe} produced an incorrect database")


def compare(args, work):
    # The runner reads these paths at import time. Never reuse a user's builds.
    os.environ["SQLBENCH_BUILD"] = str(work / "build")
    os.environ["SQLBENCH_RESULTS"] = str(work / "results")
    sys.path.insert(0, str(args.sqlbench / "runner"))
    import main as runner

    paths = runner.paths.select([f"silk-{args.backend}", f"c-silkcc-{args.backend}"])
    cases = [(p, profile) for p in paths for profile in p.profiles]
    pairs = {case: [] for case in cases}
    rng = random.Random(584)
    for i in range(PAIRS + 1):
        # Warm the OS cache once. SQLbench resets project state for every build.
        order = list(enumerate(cases))
        rng.shuffle(order)
        for index, (path, profile) in order:
            pair = {}
            compilers = [("base", args.base), ("candidate", args.candidate)]
            if (i + index) % 2:
                compilers.reverse()
            for label, compiler in compilers:
                os.environ["SILK"] = str(compiler)
                exe, record = runner.build(path, profile, sample=i)
                if exe is None:
                    raise SystemExit(f"{label} failed to build {path.name}/{profile}")
                check_database(exe, args.sqlbench / "fixtures/m2", work / "out.db")
                pair[label] = record["wall_s"] * 1000
                if args.jsonl:
                    print(json.dumps(dict(record, compiler=label)), file=args.jsonl, flush=True)
            if i:
                pairs[path, profile].append((pair["base"], pair["candidate"]))

    failed = False
    print("path/profile                 base     candidate   paired change   slower")
    for (path, profile), samples in pairs.items():
        base, candidate = map(median, zip(*samples))
        change = 100 * (median(b / a for a, b in samples) - 1)
        slower = sum(b > a for a, b in samples)
        # A noisy host can skew a median. Require a consistent direction too.
        regression = change > args.limit and slower >= PAIRS - 1
        failed |= regression
        status = "REGRESSION" if regression else "review" if change > args.limit else ""
        print(f"{path.name + '/' + profile:25} {base:8.1f} ms {candidate:8.1f} ms"
              f" {change:+10.1f}%   {slower:2}/{PAIRS}", status)
    return failed


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("sqlbench", type=Path, help="trusted SQLbench M4 checkout")
    parser.add_argument("base", type=Path, help="reference bin/silk")
    parser.add_argument("candidate", type=Path, help="candidate bin/silk")
    parser.add_argument("--backend", choices=("direct", "llvm"), default="direct")
    parser.add_argument("--limit", type=float, default=10, help="allowed slowdown in percent")
    parser.add_argument("--jsonl", type=argparse.FileType("x"), help="write raw records to a new file")
    args = parser.parse_args()
    args.sqlbench = args.sqlbench.resolve()
    args.base = args.base.resolve(strict=True)
    args.candidate = args.candidate.resolve(strict=True)
    if not (args.sqlbench / "runner/main.py").is_file():
        parser.error("expected a SQLbench checkout with runner/main.py")
    if not 0 <= args.limit < float("inf"):
        parser.error("--limit must be a finite nonnegative percentage")
    with tempfile.TemporaryDirectory(prefix="silk-sqlbench-") as directory:
        sys.exit(compare(args, Path(directory)))
