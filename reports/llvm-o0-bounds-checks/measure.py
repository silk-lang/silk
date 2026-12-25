"""measure.py BEFORE AFTER PROGRAMS NAME...: million instructions of a cold -O0 build, one worker.

BEFORE and AFTER are source trees with build/release/silk. PROGRAMS is the directory gen.py wrote.
Columns: BEFORE, AFTER, AFTER with -fno-bounds-checks, and the last two divided by the first.
"""
import os, re, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor
before, after, programs, names = *sys.argv[1:4], sys.argv[4:]
os.environ["SILK_NO_LLVM_DAEMON"] = "1"
def count(job):
    name, backend, tree, extra = job
    with tempfile.TemporaryDirectory() as d:
        r = subprocess.run(["valgrind", "--tool=cachegrind", "--cache-sim=no", "--cachegrind-out-file=/dev/null",
            f"{tree}/build/release/silk", "--no-cache", "-j1", f"--backend={backend}", "-O0", *extra, "--stdlib", f"{tree}/stdlib",
            "--root", f"{programs}/{name}", "-o", f"{d}/x", f"{programs}/{name}/main.silk"], capture_output=True, text=True)
    if r.returncode: sys.exit(r.stdout + r.stderr)
    return int(re.search(r"refs:\s+([\d,]+)", r.stderr)[1].replace(",", "")) / 1e6
forms = [(before, []), (after, []), (after, ["-fno-bounds-checks"])]
with ThreadPoolExecutor(4) as pool:
    for backend in ("llvm", "direct"):
        for name in names:
            a, b, c = pool.map(count, [(name, backend, *f) for f in forms])
            print(f"{backend:7}{name:13}{a:9.1f}{b:9.1f}{c:9.1f}  {b / a:5.2f}x {c / a:5.2f}x", flush=True)
