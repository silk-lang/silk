# Building Vel with Vel

The self-hosted compiler lives in `compiler_vel/src`. The Silk implementation in
`compiler/` supplies the stage 0 executable. Run the commands below from the
repository root. Use the Silk version in `silk.toml` and a host toolchain with
Clang and LLVM available for the LLVM backend, C interop and runtime tests.

## Bootstrap

```sh
(cd compiler && silk build --release)
stage0=$PWD/build/x86_64-unknown-linux-gnu/release/vel
tools/bootstrap-vel.sh "$stage0" both
```

Adjust the target directory to match the host. Select `direct` or `llvm` to
exercise one backend. The script creates a new directory under `build/bootstrap/`
for every run. It compiles the same source tree with each successive compiler,
using Direct at `-O0` and LLVM at `-O2`. Leave the sources unchanged until the
script exits. Module caching and the resident LLVM daemon are disabled. The
script prints both SHA-256 digests and fails if `vel2` and `vel3` differ.

For a shorter development cycle, build just the CLI with allocation checks.

```sh
"$stage0" --stdlib stdlib --root compiler_vel/src --cfg allocChecks \
  -o build/vel1 compiler_vel/src/main.vel
```

## Checks

Set `vel` to an absolute path. Select the desired stage from the bootstrap
directory or use the development executable shown here.

```sh
vel=$PWD/build/vel1
"$vel" fmt --check compiler_vel
for layer in semantic backend driver c lang; do
  "$vel" test --stdlib stdlib --root compiler_vel/src --cfg allocChecks \
    --no-cache "compiler_vel/src/$layer/mod.vel" || exit 1
done
"$vel" test --stdlib stdlib --root stdlib --include-stdlib-tests \
  --cfg allocChecks --no-cache stdlib/tests.vel
```

Add `--backend=llvm -O2` to test LLVM code generation. The project file
`compiler_vel/tasks.vel` also registers the five layer suites. Each suite
includes tests in its dependencies, so their counts overlap.

The process-based ModuleCases suite is separate. It invokes the compiler named
by `VEL_EXE` in temporary projects and checks executable results, diagnostics,
cache invalidation, C imports and project commands. The test process must start
inside this repository. The suite creates an isolated compiler installation
for the missing-stdlib case.

```sh
VEL_EXE="$vel" "$vel" test --stdlib stdlib --root compiler_vel/src \
  --cfg allocChecks --no-cache --timeout 300 --filter ModuleCases \
  compiler_vel/src/lang/tests/runtime.vel
"$vel" --stdlib stdlib --root lsp -o "$(dirname "$vel")/vel-lsp" lsp/main.vel
```

## Benchmarks

BenchVel runs 30 incremental build scenarios. Its executable contains the driver
being measured. Compile it with optimizations for timing comparisons.

```sh
"$vel" --stdlib stdlib --root compiler_vel/src --backend=llvm -O2 \
  -o build/bench-vel compiler_vel/src/bench_vel.vel
build/bench-vel --backend=both --opt=O2
python3 tools/bench-400k.py "$vel"
python3 tools/bench-400k.py "$vel" --backend llvm
```

The scale benchmark generates 200 leaf modules of 2,000 lines each plus an
entry module. It times a cold build, an unchanged rebuild and a single leaf
edit. Each build runs in the same temporary project, and each binary must
produce the expected exit code. Compare two compilers with the same generator
and host. On Linux and macOS, add `--resources` to report peak resident
memory and CPU time separately for each compiler invocation. The peak includes
process startup, which can dominate very small incremental builds.
