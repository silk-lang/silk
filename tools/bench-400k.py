#!/usr/bin/env python3
"""Measure a reproducible 400,000-line build and verify each generated binary."""

import argparse
import os
import sys
from pathlib import Path
import subprocess
import tempfile
import time


def generate(root):
    # 200 modules with 100 functions of 20 lines each. Editing the first
    # function changes the result without changing the public interface.
    modules = [f"leaf{i}" for i in range(200)]
    for module in modules:
        lines = []
        for i in range(100):
            arg = "x" if i == 0 else f"step{i - 1}(x)"
            public = "pub " if i == 99 else ""
            lines += [f"{public}fn step{i}(x: i32) -> i32 {{", f"  var v = {arg}"]
            lines += ["  v += 1"] * 16
            lines += ["  return v", "}"]
        (root / f"{module}.silk").write_text("\n".join(lines) + "\n")

    lines = [f"import {module}" for module in modules]
    lines += ["fn main() -> i32 {", "  var sum: i32 = 0"]
    lines += [f"  sum += {module}.step99(0)" for module in modules]
    lines += ["  return sum - 320000", "}"]
    (root / "main.silk").write_text("\n".join(lines) + "\n")


def run_compiler(command, root, resources):
    if not resources:
        subprocess.run(command, check=True, cwd=root)
        return ""
    # Wait for this build alone. RUSAGE_CHILDREN would retain the cold peak
    # across both incremental runs and include the generated test binaries.
    with subprocess.Popen(command, cwd=root) as process:
        _, status, usage = os.wait4(process.pid, 0)
        process.returncode = os.waitstatus_to_exitcode(status)
        if process.returncode:
            raise subprocess.CalledProcessError(process.returncode, command)
    mib = usage.ru_maxrss / (1024 ** 2 if sys.platform == "darwin" else 1024)
    return f", {mib:.1f} MiB peak RSS, {usage.ru_utime + usage.ru_stime:.3f} CPU s"


def measure(compiler, backend, root, resources=False):
    output = root / "app"
    source = root / "leaf0.silk"
    command = [
        compiler, "--root", root, "--stdlib", Path(__file__).resolve().parents[1] / "stdlib",
        "--cache-dir", root / "cache", f"--backend={backend}", "-O0",
        "-o", output, root / "main.silk",
    ]
    for phase in ("cold", "unchanged", "leaf edit"):
        if phase == "leaf edit":
            source.write_text(source.read_text().replace("v += 1", "v += 2", 1))
        start = time.perf_counter()
        stats = run_compiler(command, root, resources)
        elapsed = time.perf_counter() - start
        status = subprocess.run([output], cwd=root).returncode
        expected = 1 if phase == "leaf edit" else 0
        if status != expected:
            raise SystemExit(f"{phase} produced exit code {status}, expected {expected}")
        print(f"{backend} {phase} {elapsed * 1000:.1f} ms{stats}", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=Path)
    parser.add_argument("--backend", choices=["direct", "llvm"], default="direct")
    parser.add_argument("--resources", action="store_true",
                        help="report per-build peak RSS and CPU time on Linux and macOS")
    args = parser.parse_args()
    if args.resources and (sys.platform not in ("linux", "darwin") or not hasattr(os, "wait4")):
        parser.error("--resources requires Linux or macOS with wait4")
    with tempfile.TemporaryDirectory(prefix="silk-400k-") as directory:
        root = Path(directory)
        generate(root)
        measure(args.compiler.resolve(strict=True), args.backend, root, args.resources)
