#!/usr/bin/env python3
"""Measure a reproducible 400,000-line build and verify each generated binary."""

import argparse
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
            lines += [f"{public}fn step{i}(x: i32) -> i32 {{", f"  v := {arg};"]
            lines += ["  v += 1;"] * 16
            lines += ["  return v;", "}"]
        (root / f"{module}.vel").write_text("\n".join(lines) + "\n")

    lines = [f"import {module}" for module in modules]
    lines += ["fn main() -> i32 {", "  sum: i32 = 0;"]
    lines += [f"  sum += {module}.step99(0);" for module in modules]
    lines += ["  return sum - 320000;", "}"]
    (root / "main.vel").write_text("\n".join(lines) + "\n")


def measure(compiler, backend, root):
    output = root / "app"
    source = root / "leaf0.vel"
    command = [
        compiler, "--root", root, "--stdlib", Path(__file__).resolve().parents[1] / "stdlib",
        "--cache-dir", root / "cache", f"--backend={backend}", "-O0",
        "-o", output, root / "main.vel",
    ]
    for phase in ("cold", "unchanged", "leaf edit"):
        if phase == "leaf edit":
            source.write_text(source.read_text().replace("v += 1;", "v += 2;", 1))
        start = time.perf_counter()
        subprocess.run(command, check=True, cwd=root)
        elapsed = time.perf_counter() - start
        status = subprocess.run([output], cwd=root).returncode
        expected = 1 if phase == "leaf edit" else 0
        if status != expected:
            raise SystemExit(f"{phase} produced exit code {status}, expected {expected}")
        print(f"{backend} {phase} {elapsed * 1000:.1f} ms", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=Path)
    parser.add_argument("--backend", choices=["direct", "llvm"], default="direct")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="vel-400k-") as directory:
        root = Path(directory)
        generate(root)
        measure(args.compiler.resolve(strict=True), args.backend, root)
