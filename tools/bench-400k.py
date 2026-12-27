#!/usr/bin/env python3
"""Measure a 400,000-line build or a smaller effects fixture and verify each binary."""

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


EFFECT_DEPTH = 16


def generate_effects(root, mode):
    # The same 512 calls and two failure paths, using either a handwritten
    # carrier (also works on the old compiler) or the equivalent error row.
    modules, depth = 32, EFFECT_DEPTH
    rows = mode != "wrapper"
    forward = mode in ("concrete", "generic")
    errors = "Disk, Network" if rows else "Failure"
    disk = "Disk.Full" if rows else "Failure.Disk(Disk.Full)"
    network = "Network.Down" if rows else "Failure.Network(Network.Down)"
    imports = "import domains { Disk, Network" + ("" if rows else ", Failure") + " }"
    definitions = "pub enum Disk : u8 { Full = 3 }\npub enum Network : u8 { Down = 5 }\n"
    if not rows:
        definitions += "pub enum Failure { Disk(Disk), Network(Network) }\n"
    if forward:
        # Same imported helper and call sites. Only the signature varies.
        imports = imports[:-2] + ", forward }"
        signature = ("<T, !E, ?R>(task: Effect<T ! E ? R>) -> T ! E ? R"
                     if mode == "generic" else "(task: Effect<i32 ! Disk, Network>) -> i32 ! Disk, Network")
        definitions += f"pub effect fn forward{signature} {{ return run task }}\n"
    (root / "domains.silk").write_text(definitions)
    lines = [imports]
    for leaf in range(modules):
        lines.append(f"import leaf{leaf}")
        steps = [imports]
        if mode in ("direct", "flatmap"):
            steps += ["effect fn ident(x: i32) -> i32 { return x }",
                      "effect fn inc(x: i32) -> i32 { return x + 1 }"]
        for i in range(depth):
            public = "pub " if i == depth - 1 else ""
            arg = f"run step{i - 1}(x)" if i else "x"
            if forward and i:
                arg = f"run forward(step{i - 1}(x))"
            steps.append(f"{public}effect fn step{i}(x: i32) -> i32 ! {errors} {{")
            if not i:
                steps += [f"  if (x == -1) {{ fail {disk} }}",
                          f"  if (x == -2) {{ fail {network} }}"]
            steps.append(f"  var v = {arg}")
            if mode == "flatmap":
                steps.append("  return run ident(v) |> Effect.flatMap(|n| inc(n))")
            elif mode == "direct":
                steps += ["  const n = run ident(v)", "  return run inc(n)"]
            else:
                steps += ["  v += 1", "  return v"]
            steps.append("}")
        (root / f"leaf{leaf}.silk").write_text("\n".join(steps) + "\n")

    lines += [f"effect fn total(x: i32) -> i32 ! {errors} {{", "  var sum: i32 = 0"]
    lines += [f"  sum += run leaf{i}.step{depth - 1}(x)" for i in range(modules)]
    lines += [f"  return sum - {modules * depth}", "}", """
effect fn main() -> i32 {
  for (var i = -2; i <= 0; i++) {
    var r = run total(i) |> Effect.result()
    match r {
      .Ok(v) => { if (i != 0) { return 2 } return v },
      .Err(e) => {
        match e {
          .Disk(d) => { if (i != -1 || d != Disk.Full) { return 3 } },
          .Network(n) => { if (i != -2 || n != Network.Down) { return 4 } },
        }
      },
    }
  }
  return 5
}
"""]
    (root / "main.silk").write_text("\n".join(lines))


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


def measure(compiler, backend, root, resources=False, mode=None):
    output = root / "app"
    source = root / "leaf0.silk"
    # The same local helper is called once at every step of this leaf.
    helper = mode in ("direct", "flatmap")
    before, after = ("return x + 1", "return x + 2") if helper else ("v += 1", "v += 2")
    command = [
        compiler, "--root", root, "--stdlib", Path(__file__).resolve().parents[1] / "stdlib",
        "--cache-dir", root / "cache", f"--backend={backend}", "-O0",
        "-o", output, root / "main.silk",
    ]
    for phase in ("cold", "unchanged", "leaf edit"):
        if phase == "leaf edit":
            source.write_text(source.read_text().replace(before, after, 1))
        start = time.perf_counter()
        stats = run_compiler(command, root, resources)
        elapsed = time.perf_counter() - start
        status = subprocess.run([output], cwd=root).returncode
        expected = (EFFECT_DEPTH if helper else 1) if phase == "leaf edit" else 0
        if status != expected:
            raise SystemExit(f"{phase} produced exit code {status}, expected {expected}")
        print(f"{backend} {phase} {elapsed * 1000:.1f} ms{stats}", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("compiler", type=Path)
    parser.add_argument("--backend", choices=["direct", "llvm"], default="direct")
    parser.add_argument("--effects", choices=["wrapper", "rows", "concrete", "generic", "direct", "flatmap"],
                        help="measure a separate 32-module effects workload with this error representation, forwarding helper or call style")
    parser.add_argument("--resources", action="store_true",
                        help="report per-build peak RSS and CPU time on Linux and macOS")
    args = parser.parse_args()
    if args.resources and (sys.platform not in ("linux", "darwin") or not hasattr(os, "wait4")):
        parser.error("--resources requires Linux or macOS with wait4")
    with tempfile.TemporaryDirectory(prefix="silk-400k-") as directory:
        root = Path(directory)
        if args.effects:
            generate_effects(root, args.effects)
        else:
            generate(root)
        measure(args.compiler.resolve(strict=True), args.backend, root, args.resources, args.effects)
