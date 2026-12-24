"""Measure native benchmark batches in shuffled order and verify every result."""
import argparse
import json
import os
import random
import statistics
import subprocess
from pathlib import Path

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("label")
parser.add_argument("samples", type=int)
parser.add_argument("variants", help="comma-separated build labels")
parser.add_argument("suites", nargs="*")
args = parser.parse_args()
out = Path(os.environ.get("OUT", "build/native-bench"))
tasks = json.loads((out / "src/tasks.json").read_text())
legacy = [
    "CRC-32", "Adler-32", "Hash128", "SHA-256", "MD5", "BLAKE2b-512",
    "Hex", "Base64", "Levenshtein bytes", "Damerau-Levenshtein", "SHA-1", "SHA-512",
]
tasks["suite"] = [(name, 0, 256) for name in legacy]
tasks["bench"] = [("Repository Levenshtein", 0, 1024)]
keys = args.variants.split(",")
suites = args.suites or list(tasks)
if args.samples < 1 or len(keys) < 2 or len(set(keys)) != len(keys):
    parser.error("Provide a positive sample count and at least two unique variants")
rng = random.Random(23648 + sum(map(ord, args.label)))
names = [task[0] for suite in suites for task in tasks[suite]]
results = []
expected = {}
for trial in range(-2, args.samples):
    row = {}
    for suite in rng.sample(suites, len(suites)):
        for key in rng.sample(keys, len(keys)):
            binary = out / "bin" / f"{key}-{suite}"
            output = subprocess.check_output([binary], text=True)
            if suite == "bench":
                data = json.loads(output)
                fields = [(0, data["checksum"], statistics.median(data["samplesNs"]))]
            else:
                fields = [tuple(map(int, line.split())) for line in output.splitlines()]
            if len(fields) != len(tasks[suite]):
                raise ValueError(f"{binary} returned {len(fields)} rows")
            for i, (op, check, ns) in enumerate(fields):
                name, _, count = tasks[suite][i]
                if op != i or ns <= 0 or expected.setdefault(name, check) != check:
                    raise ValueError(f"{binary} failed {name}, expected {expected.get(name)}, got {fields[i]}")
                row.setdefault(name, {})[key] = ns / count
    if trial >= 0:
        results.append([[row[name][key] for key in keys] for name in names])
raw = dict(names=names, keys=keys, expected=expected, results=results)
(out / f"{args.label}.json").write_text(json.dumps(raw))
print("Median ns per repetition", *keys, f"speedup vs {keys[0]}")
ratios = []
for i, name in enumerate(names):
    medians = [statistics.median(row[i][k] for row in results) for k in range(len(keys))]
    ratios.append([medians[0] / m for m in medians[1:]])
    print(name, *map(round, medians), *(round(x, 3) for x in ratios[-1]))
print("Geometric mean speedup", *keys[1:])
print(*(round(statistics.geometric_mean(col), 3) for col in zip(*ratios)))
