#!/usr/bin/env python3
"""check.py SILK [OTHER_SILK]: are 32 small C kernels right, and how many instructions do they run?

Compiles kernels.c with each compiler, compares every kernel's output with a
gcc -O0 build, and counts executed instructions under valgrind. With two
compilers it prints the second one's change against the first, kernel by
kernel. Needs gcc and valgrind. OPT=-O3 picks another level (default -O2)."""
import os, re, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor

KERNELS = range(32)
FILL_ONLY = 99  # fills and hashes the arrays but runs no kernel
source = os.path.join(os.path.dirname(os.path.abspath(__file__)), "kernels.c")
level = os.environ.get("OPT", "-O2")
compilers = [os.path.abspath(path) for path in sys.argv[1:]]
if not compilers:
    sys.exit(__doc__)

with tempfile.TemporaryDirectory() as work, ThreadPoolExecutor(os.cpu_count()) as pool:
    reference = os.path.join(work, "reference")
    subprocess.run(["gcc", "-w", "-O0", source, "-o", reference], check=True)
    programs = []
    for index, compiler in enumerate(compilers):
        programs.append(os.path.join(work, "program%d" % index))
        subprocess.run([compiler, "cc", "-w", level, "--backend=direct", "--no-cache",
                        source, "-o", programs[-1]], check=True, stderr=subprocess.DEVNULL)

    def output(kernel):
        return subprocess.run([reference, str(kernel)], capture_output=True, check=True).stdout

    def count(job):
        program, kernel = job
        run = subprocess.run(["valgrind", "--tool=callgrind", "--callgrind-out-file=/dev/null",
                              program, str(kernel)], capture_output=True)
        return run.stdout, int(re.search(rb"Collected : (\d+)", run.stderr)[1])

    expected = dict(zip(KERNELS, pool.map(output, KERNELS)))
    jobs = [(program, kernel) for program in programs for kernel in [*KERNELS, FILL_ONLY]]
    results = dict(zip(jobs, pool.map(count, jobs)))

wrong = 0
changes = []
for kernel in KERNELS:
    counts = []
    for program in programs:
        printed, total = results[program, kernel]
        counts.append(total - results[program, FILL_ONLY][1])
        if printed != expected[kernel]:
            wrong += 1
            print("WRONG RESULT: kernel %d, compiler %d" % (kernel, programs.index(program) + 1))
    line = "k%-3d" % kernel + "".join("%14d" % n for n in counts)
    if len(counts) == 2:
        changes.append(100 * (counts[1] / counts[0] - 1))
        line += "%+9.2f %%" % changes[-1]
    print(line)
if changes:
    print("mean %+.2f %%, worst %+.2f %%" % (sum(changes) / len(changes), max(changes)))
sys.exit(1 if wrong else 0)
