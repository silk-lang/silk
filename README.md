# vel

`vel` is a systems programming language evolving from C toward modern ergonomics and safety without sacrificing compilation speed or incrementality. It pairs a preprocessor-free module system with cached direct C header imports (`import c`), zero-overhead lazy effects and services, fast NLL borrow checking, deterministic `Drop`, a pure-C baseline (`vel cc`), a dual Vel + C LSP 3.17 server (`vel lsp`), dual native backends (`direct` and `llvm`), and content-addressed incremental caching.

## Repository Layout

- [`compiler/`](compiler/README.md) — self-hosted Vel compiler, bootstrap checks and benchmarks
- `compiler/src/lang/` — `vel` language compiler, formatter (`vel fmt`), persistent analysis server (`--analyze-server`), task/build runner, and benchmark suite
- `compiler/src/c/` — pure-C baseline compiler (`vel cc`) kept free of `vel`-specific features as an honest A/B reference
- `compiler/src/backend/` & `compiler/src/driver/` — shared SSA IR, optimization passes, direct native backends/linkers (x86_64/ELF, AArch64/Mach-O, WebAssembly), and LLVM bitcode backend
- `lsp/` — pure-Vel LSP 3.17 server (`vel-lsp`, launched via `vel lsp`) supporting both `.vel` and `.c`/`.h` workspaces
- `stdlib/` — `std.*` standard library (`mem` incl. `mem.ops`, `collections`, `fmt`, `log`, `json`, `text` incl. `text.{scan,unicode}`, `time`, `path`, `fs`, `env`, `hash`, `crypto.sha2`, `encoding.endian`, `num.{mod,wide_int,decimal}`, `proc` with piped child I/O, `os.{dl,toolchain}`, `net.unix`, `cli`, `schema` incl. `schema.{json,toml}`, `machine`, `sync`, `thread`, `runtime` incl. unified `runtime.{forEachPar,mapPar}`, `io` incl. `io.{writer,reader}`, `panic`, `testing`, `build`, plus `stdlib/tests.vel` for the full stdlib test suite)
- `examples/` — runnable examples, including bidirectional C interop ([`examples/c_interop/`](examples/c_interop/main.vel)) (see [examples/README.md](examples/README.md))
- `docs/invariants.md` — normative language, visibility, and incrementality invariants

## Building `vel`

Vel is self-hosted. From the repository root, use an existing compatible
Vel compiler and a host LLVM toolchain to build both executables.

```sh
tools/build-vel.sh /path/to/vel
./build/release/vel --help
```

If you have no Vel compiler, use a full Git clone and Silk 0.1.0-dev.122
to rebuild the pinned seed from history.

```sh
tools/build-stage0.sh
tools/build-vel.sh build/vel0
```

See [the compiler guide](compiler/README.md) for the three-stage bootstrap,
test suites and benchmark commands.

## Using `vel`

### Compile a `.vel` program directly

```sh
# Single-file build
./build/release/vel -O2 -o /tmp/vel-hello examples/hello/main.vel
/tmp/vel-hello

# Multi-module build with explicit root, cache dir, and cache trace
./build/release/vel --root examples/pipeline --cache-dir /tmp/vel-cache -O2 --trace -o /tmp/vel-pipeline examples/pipeline/main.vel

# Select backend explicitly (direct or llvm)
./build/release/vel --backend=direct -O0 -o /tmp/app main.vel
./build/release/vel --backend=llvm -O2 -o /tmp/app main.vel
```

### Preprocessor-free C interop (`import c`, mixed `.vel` + `.c`, `export fn`)

`.vel` source files have no C preprocessor (`#include`, `#define`, etc. are rejected with `V0088`). Instead, import C headers directly with cached interface synthesis, link `.c` sources in the same invocation, expose Vel functions to C with `export fn` / `pub export fn`, and emit a C header with `--emit-header` (see [examples/c_interop/](examples/c_interop/main.vel)):

```sh
# Compile mixed .vel + .c together and emit a C header for exported Vel symbols
./build/release/vel --root examples/c_interop --emit-header /tmp/vel_exports.h -O2 -o /tmp/vel-cinterop examples/c_interop/main.vel examples/c_interop/mylib.c
/tmp/vel-cinterop
```

In `tasks.vel` (`std.build`), mixed projects can pass `cSources` / `includeDirs` on `TargetSpec` (or `b.addCSources` / `b.addIncludeDirs`).

### Project commands (`vel build`, `vel run`, `vel plan`, `vel task`)

In a directory containing `tasks.vel` (see [examples/tasks_app/](examples/tasks_app/tasks.vel)) or a zero-config `src/main.vel`:

```sh
vel plan          # Emit resolved BuildRequest plan
vel build         # Build the default target (pass --trace for cache details)
vel run           # Build and run the default executable target
vel test          # Build and run test targets (with surgical per-test caching)
vel task --list   # List custom tasks defined in tasks.vel
vel task <name>   # Run a named task (pass task args directly)
```

### Testing (`vel test`)

Write co-located top-level `test "name" [! Err] { ... }` blocks directly inside any `.vel` module — they are skipped with zero overhead in non-test builds (editing a `test` block never invalidates `vel build` caches). Inline inferred `effect { ... }` blocks (and `move effect { ... }`) infer return, error, and service requirements from their body so you can wire mocks and ambient overrides directly via `run effect { ... } |> Effect.provide(...)` with no wrapper function (see [examples/testing/](examples/testing/main.vel)):

```vel
test "loadConfig parses mock IO" ! ConfigError {
  a := testAlloc();
  mock := MockIo.new(a);
  _ := expectOk(mock.seedFd(10, "remote:8443\n"));
  logs := MemoryLogger.new(a, LogLevel.Info);

  cfg := run effect {
    run loadConfig(10, a)
  }
  |> Effect.provide(&mut mock)
  |> Effect.provide(&mut logs);

  expectDeepEq(&cfg, &expected);
}
```

Assertions (`expectEq`/`expectEqual`, `expectDeepEq`, `expectStrEq`, soft `check*`, `expectPanic`, `note`, `skip`, leak-checked `testAlloc()`, and cacheable `tempDir()`) report to the ambient `std.testing.TestRunner` service with structural field-path diffs on structs, enums, slices, and strings. By default `vel test` links `std.testing.runner`, which tracks executed function digests (`silk_seen`) and host inputs (`std.testing.observe`) for surgical per-test caching and crash/timeout resume:

```sh
# Test a file (and all reachable imported modules) directly
vel test examples/testing/main.vel -v

# Run the entire `std.*` standard library unit test suite
vel test --include-stdlib-tests --root stdlib stdlib/tests.vel

# Filtering, output formats, timeout, leak checking, and cache control
vel test examples/testing/main.vel --filter loadConfig --format json
vel test examples/testing/main.vel --file math.vel --format tap --timeout 30
vel test examples/testing/main.vel --no-cache --leak-check
vel test examples/testing/main.vel --no-leak-check

# Pluggable userland test runner iterating Build.tests()
vel test examples/testing/main.vel --test-runner examples/testing/custom_runner.vel

# Or define named test targets (including custom testRunner) in tasks.vel:
#   b.addTest({ .name = "unit", .entry = "main.vel", .root = "." })
#   b.addTest({ .name = "custom", .entry = "main.vel", .root = ".", .testRunner = "custom_runner.vel" })
vel test --target custom
```

### Formatting (`vel fmt`)

Format `.vel` and C source files in place, or verify formatting in CI:

```sh
vel fmt path/to/file.vel
vel fmt --check path/to/dir/
vel fmt --stdin < input.vel
```

### Language Server (`vel lsp`)

`vel-lsp` is a dual Vel (`.vel`) + C (`.c`/`.h`) LSP 3.17 server written in Vel (`lsp/`) and backed by the persistent `vel --analyze-server` engine with zero-disk-write overlays and automatic `compile_commands.json` discovery. It supports live diagnostics, hover, go-to-definition (across Vel modules, `std.*`, and `import c` into C headers), references, completions, document/workspace symbols, semantic tokens, formatting, rename, and `$/cancelRequest`.

```sh
# Build both vel and vel-lsp into build/release/
tools/build-vel.sh /path/to/vel

# Launch over stdio (invoked by your editor)
./build/release/vel lsp

# Optional CLI flags (supported by `vel lsp` and `vel-lsp` directly):
#   --vel <path>       compiler binary path (or VEL_BIN env var)
#   --stdlib <path>    stdlib directory path (or VEL_STDLIB env var)
#   --log-level <lvl>  trace|debug|info|warn|error|off (default: warn)
#   --log-file <path>  write structured NDJSON logs to file (default: stderr)
```

#### Editor Setup

- **Neovim** (Lua `vim.lsp.start` / `nvim-lspconfig`):
  ```lua
  vim.api.nvim_create_autocmd("FileType", {
    pattern = { "vel", "c" },
    callback = function()
      vim.lsp.start({
        name = "vel-lsp",
        cmd = { "/path/to/build/release/vel", "lsp" },
        root_dir = vim.fs.root(0, { "tasks.vel", "compile_commands.json", ".git" }),
      })
    end,
  })
  ```
- **Helix** (`languages.toml`):
  ```toml
  [language-server.vel-lsp]
  command = "/path/to/build/release/vel"
  args = ["lsp"]
  ```
- **VS Code / generic LSP clients**: configure the server command as `vel` with args `["lsp"]` (or invoke `vel-lsp` directly with `--vel /path/to/vel`) for `.vel`, `.c`, and `.h` files.

### Baseline C compiler (`vel cc`)

Invoke the pure-C baseline compiler directly for A/B testing or C compilation:

```sh
./build/release/vel cc -O2 -o /tmp/hello hello.c
./build/release/vel cc --backend=llvm -O2 -o /tmp/hello hello.c
```

## Running Benchmarks

The opt-in 61-module, 30-scenario warm-edit benchmark suite (`BenchVel`) compares `vel` (`direct` and `llvm`) against `vel cc`, `clang+ninja`, `silk` (`silkc`), and `rust` (`cargo`), verifying identical runtime exit codes and strict incremental cache invariants across every scenario.

```sh
# Default: runs both direct and llvm backends vs vel cc, clang+ninja, silk, and rust at -O0
# and prints a unified side-by-side comparison table + summary footer
build/release/vel --root compiler/src --stdlib stdlib --backend=llvm -O2 -o build/bench-vel compiler/src/bench_vel.vel
build/bench-vel

# Single-backend runs
build/bench-vel --backend=direct
build/bench-vel --backend=llvm

# Optimized (-O2) run across all 5 compilers (combinable with --backend=...)
build/bench-vel --opt=O2
```
