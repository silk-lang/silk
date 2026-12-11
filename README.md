# vel

`vel` is a systems programming language evolving from C toward modern ergonomics and safety without sacrificing compilation speed or incrementality. It pairs a preprocessor-free module system, zero-overhead lazy effects and services, fast NLL borrow checking, deterministic `Drop`, and a pure-C baseline (`vel cc`) with dual native backends (`direct` and `llvm`) and content-addressed incremental caching.

## Repository Layout

- `compiler/src/lang/` — `vel` language compiler, formatter (`vel fmt`), task/build runner, and benchmark suite
- `compiler/src/c/` — pure-C baseline compiler (`vel cc`) kept free of `vel`-specific features as an honest A/B reference
- `compiler/src/backend/` & `compiler/src/driver/` — shared SSA IR, optimization passes, direct native backends/linkers (x86_64/ELF, AArch64/Mach-O, WebAssembly), and LLVM bitcode backend
- `stdlib/` — `std.*` standard library (`mem`, `collections`, `cli`, `schema`, `machine`, `sync`, `thread`, `runtime`, `io`, `panic`, `testing`, `build`)
- `examples/` — runnable examples (see [examples/README.md](examples/README.md))
- `docs/invariants.md` — normative language, visibility, and incrementality invariants

## Building `vel`

Requires the Silk toolchain (`silk`):

```sh
cd compiler && silk build --release
```

This builds the compiler binary at `build/<target>/release/vel` (for example, `build/x86_64-unknown-linux-gnu/release/vel`).

## Using `vel`

### Compile a `.vel` program directly

```sh
# Single-file build
./build/<target>/release/vel -O2 -o /tmp/vel-hello examples/hello/main.vel
/tmp/vel-hello

# Multi-module build with explicit root, cache dir, and cache trace
./build/<target>/release/vel --root examples/pipeline --cache-dir /tmp/vel-cache -O2 --trace -o /tmp/vel-pipeline examples/pipeline/main.vel

# Select backend explicitly (direct or llvm)
./build/<target>/release/vel --backend=direct -O0 -o /tmp/app main.vel
./build/<target>/release/vel --backend=llvm -O2 -o /tmp/app main.vel
```

### Project commands (`vel build`, `vel run`, `vel plan`, `vel task`)

In a directory containing `tasks.vel` (see [examples/tasks_app/](examples/tasks_app/tasks.vel)) or a zero-config `src/main.vel`:

```sh
vel plan          # Emit resolved BuildRequest plan
vel build         # Build the default target (pass --trace for cache details)
vel run           # Build and run the default executable target
vel test          # Build and run test targets
vel task --list   # List custom tasks defined in tasks.vel
vel task <name>   # Run a named task (pass task args directly)
```

### Formatting (`vel fmt`)

Format `.vel` and C source files in place, or verify formatting in CI:

```sh
vel fmt path/to/file.vel
vel fmt --check path/to/dir/
vel fmt --stdin < input.vel
```

### Baseline C compiler (`vel cc`)

Invoke the pure-C baseline compiler directly for A/B testing or C compilation:

```sh
./build/<target>/release/vel cc -O2 -o /tmp/hello hello.c
./build/<target>/release/vel cc --backend=llvm -O2 -o /tmp/hello hello.c
```

## Running Benchmarks

The opt-in 61-module, 30-scenario warm-edit benchmark suite (`BenchVel`) compares `vel` (`direct` and `llvm`) against `vel cc`, `clang+ninja`, `silk` (`silkc`), and `rust` (`cargo`), verifying identical runtime exit codes and strict incremental cache invariants across every scenario.

```sh
# Default: runs both direct and llvm backends vs vel cc, clang+ninja, silk, and rust at -O0
# and prints a unified side-by-side comparison table + summary footer
cd compiler && silk task bench-vel --release

# Single-backend runs
cd compiler && silk task bench-vel --release -- --backend=direct
cd compiler && silk task bench-vel --release -- --backend=llvm

# Optimized (-O2) run across all 5 compilers (combinable with --backend=...)
cd compiler && silk task bench-vel --release -- --opt=O2
```
