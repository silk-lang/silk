# vel

`vel` is a systems programming language evolving from C toward modern ergonomics and safety without sacrificing compilation speed or incrementality. It pairs a preprocessor-free module system with cached direct C header imports (`import c`), zero-overhead lazy effects and services, fast NLL borrow checking, deterministic `Drop`, a pure-C baseline (`vel cc`), a dual Vel + C LSP 3.17 server (`vel lsp`), dual native backends (`direct` and `llvm`), and content-addressed incremental caching.

## Repository Layout

- [`compiler/`](compiler/README.md) — self-hosted Vel compiler, bootstrap checks and benchmarks
- `compiler/src/lang/` — `vel` language compiler, formatter (`vel fmt`), persistent analysis server (`--analyze-server`), task/build runner, and benchmark suite
- `compiler/src/c/` — pure-C baseline compiler (`vel cc`) kept free of `vel`-specific features as an honest A/B reference
- `compiler/src/backend/` & `compiler/src/driver/` — shared SSA IR, optimization passes, direct native backends/linkers (x86_64/ELF, AArch64/Mach-O, WebAssembly), and LLVM bitcode backend
- `lsp/` — pure-Vel LSP 3.17 server (`vel-lsp`, launched via `vel lsp`) supporting both `.vel` and `.c`/`.h` workspaces
- [`stdlib/`](stdlib/README.md) — standard library guide, API conventions, platform limits and test commands
- `examples/` — runnable examples, including bidirectional C interop ([`examples/c_interop/`](examples/c_interop/main.vel)) (see [examples/README.md](examples/README.md))
- `docs/invariants.md` — normative language, visibility, and incrementality invariants

## Install a dev build

Download the compiler for Linux x86-64 or Apple Silicon macOS. The [release manifest](https://releases.silklang.org/releases.json) lists all builds and their SHA-256 checksums.

```sh
# Last manually pinned compiler
curl -fsSL https://releases.silklang.org/install.sh | sh

# Newest successful build
curl -fsSL https://releases.silklang.org/install.sh | sh -s -- --latest

# A specific ID from releases.json
curl -fsSL https://releases.silklang.org/install.sh | sh -s -- --release 746-17da0d324bc9
```

Add `$HOME/.vel/bin` to `PATH`. The installer verifies the archive's SHA-256, keeps each compiler with its stdlib and C headers under `~/.vel/versions`, and switches the `vel` symlink. Set `VEL_HOME` to change the install directory.

### Publish and pin

Each push to `main` builds the self-hosted Vel compiler on Linux and macOS with LLVM at `-O2`. The release ID combines `git rev-list --count HEAD` and the first 12 characters of the commit SHA. Only after both archives upload does `releases.json` list the new ID and its checksums. The highest commit count wins `latest`, even when jobs finish out of order. A new ID with the same count wins a tie.

To change the default or roll back, open **Actions → Pin release → Run workflow** on `main` and enter an ID from `releases.json`. Publishing never changes the pin.

The [Release workflow](https://github.com/silk-lang/vel/actions/workflows/release.yml) runs `vel task publish` with the Actions secret `CLOUDFLARE_API_TOKEN` and variable `CLOUDFLARE_ACCOUNT_ID`. It needs read and write access to the public `vel-releases` R2 bucket. The pin workflow uses the checksum-pinned bootstrap compiler from `tools/build-stage0.sh` to run `vel task pin` even if the current compiler fails to build.

## Building `vel`

For a development build, run `vel build --backend=direct` from the repository
root. The compiler lands at `compiler/.vel-cache/out/vel`. Add `--all` to build
`lsp/.vel-cache/out/vel-lsp` too. If your installed compiler still requires statement
semicolons, build the new CLI from the repository root first.

```sh
tools/build-stage0.sh
tools/build-stage1.sh build/stage0/bin/vel build/vel
./build/vel build --all --backend=direct --stdlib stdlib
```

### Release build

Vel builds itself. On Linux x86-64 or Apple Silicon macOS, install Clang
and LLVM, then run these commands from the repository root.

```sh
tools/build-vel.sh
./build/release/vel --help
```

This downloads the checksum-pinned Vel bootstrap into `build/stage0` and
builds `vel` and `vel-lsp` in `build/release`. To use an existing compatible
compiler offline, run `tools/build-vel.sh /path/to/vel`.

See [the compiler guide](compiler/README.md) for the three-stage bootstrap,
test suites and benchmark commands.

## Using `vel`

### Start a project

`vel init [directory]` creates a runnable `src/main.vel` and ignores `/.vel-cache/` in a new `.gitignore`. It works offline and defaults to the current directory. Existing ignore rules are left alone. Initialization refuses to overwrite an entry or initialize over `vel.toml` or `tasks.vel`.

```sh
vel init hello
cd hello
vel run  # Hello, Vel!
```

### Statement boundaries

End a simple statement or declaration with a line break, a closing brace or
the end of the file. Vel rejects trailing semicolons. Keep both separators
in a `for` header, including `for (;;)`. Use `{}` for an empty loop body.

```vel
fn sum(n: i32) -> i32 {
  var total = 0
  for (var i = 0; i < n; i++) {
    total += i
  }
  return total
}
```

Start a return value on the same line as `return`. An incomplete expression
can continue on the next line, as can a chain starting with `.` or `|>`.
Keep the opening `(` of a call or `[` of an index on the receiver's line.
Put a multiplication sign at the end of the preceding line because a
leading `*` starts a dereference.

### Program entry

In addition to a plain integer exit status, `main` can return a `Result` or a lazy `Effect`. You can also write a fallible `effect fn main`. Provide all required services inside the program. The compiler rejects unresolved requirements at the entry point.

```vel
fn main() -> Result<i32, u8> {
  return .Ok(0)
}
```

The runtime executes a returned effect once. An integer success value becomes the exit status. Other successes, including void, exit with 0. An `.Err` or `fail` exits with 1.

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

At `-O0` an index or a subslice outside its array, slice or `str` stops the
program with its place, the index and the length, and fails a test. Optimized
builds leave the checks out. `-fbounds-checks` and `-fno-bounds-checks` choose
either at any level. Raw pointers and C files are never checked.

On Linux and macOS, the LLVM backend can reuse a local code generation
daemon for up to 60 seconds of idle time. Vel separates daemons by user,
protocol version, compiler executable and explicit `VEL_LIBLLVM` selection.
These settings apply to both `vel` and `vel cc`.

- Set `VEL_NO_LLVM_DAEMON=1` to keep LLVM work in the build process when
  measuring CPU time or comparing cold builds.
- Set `VEL_LIBLLVM` to the path of a specific shared library to try before
  the system defaults.
- Set `VEL_NO_LIBLLVM=1` to bypass both the daemon and in-process libLLVM
  and use external Clang for code generation.

### Preprocessor-free C interop (`import c`, mixed `.vel` + `.c`, `export fn`)

`.vel` source files have no C preprocessor (`#include`, `#define`, etc. are rejected with `V0088`). Instead, import C headers directly with cached interface synthesis, link `.c` sources in the same invocation, expose Vel functions to C with `export fn` / `pub export fn`, and emit a C header with `--emit-header` (see [examples/c_interop/](examples/c_interop/main.vel)):

```sh
# Compile mixed .vel + .c together and emit a C header for exported Vel symbols
./build/release/vel --root examples/c_interop --emit-header /tmp/vel_exports.h -O2 -o /tmp/vel-cinterop examples/c_interop/main.vel examples/c_interop/mylib.c
/tmp/vel-cinterop
```

In `tasks.vel` (`std.build`), mixed projects can pass `cSources` / `includeDirs` on `TargetSpec` (or `b.addCSources` / `b.addIncludeDirs`).

### Project commands (`vel build`, `vel run`, `vel plan`, `vel task`)

Run project commands from the directory containing `vel.toml`, `tasks.vel` (see [examples/tasks_app/](examples/tasks_app/tasks.vel)), or a zero-config `src/main.vel`:

```sh
vel plan          # Print a JSON build request without running build steps
vel build         # Build the default target (pass --trace for cache details)
vel run           # Build and run the default executable target
vel test          # Build and run test targets (with surgical per-test caching)
vel task --list   # List custom tasks defined in tasks.vel
vel task <name>   # Run a named task (pass task args directly)
```

For LLVM link-time optimization, use `vel build --backend=llvm -O3 -flto=full` or `-flto=thin`. Use `-fno-lto` to disable it. Both manifest-only projects and targets configured by `std.build` record explicit LTO flags in the build request so `vel compile` can replay them.

### Build cache

Project commands and direct compilation share compiler artifacts under
`$VEL_HOME/cache/v1` (default `~/.vel/cache/v1`). The compiler keeps separate
stores for Vel and `vel cc` and scopes each store to the compiler executable.
Compatible builds reuse module interfaces, compiled fragments, function bodies
and LLVM objects across projects and worktrees. Outputs, test records, step
stamps and the editor's last successful request stay in the project's `.vel-cache/`
by default.

Try switching configurations with `vel build --trace`, `vel build --cfg fast --trace`,
then `vel build --trace` again. Vel can reuse the first configuration's fragments
on the third build. It still checks the current output before skipping the link.
Set distinct `out` paths on named targets to keep both executables.

Use `vel build --cache-dir ./scratch` to put project state and compiler caches
under a directory of your choice. For direct compilation, `vel --cache-dir DIR main.vel`
sets the compiler cache itself. [Cache details](docs/workspaces.md#cache-locations)
cover configuration keys and concurrent builds.

### Workspaces

A [workspace](docs/workspaces.md) names projects in `vel.work.toml`. Each member
keeps its own `tasks.vel`, working directory, outputs and test records. Members
share compiler artifacts by default. From this repo:

```sh
vel graph build --all                       # Inspect jobs without running tasks
vel build --all -j 8                        # Share eight workers across builds
vel test -m compiler --target lang_tests    # Run one suite
vel task -m compiler --list                 # List the member's custom tasks
vel run -m compiler -- --help               # Run the newly built compiler
vel build --all --watch                     # Rebuild on input changes
```

Use `vel task -m <member> <name> [args...]` to run a member task. Without `-m`,
`vel task` stays local. Progress goes to stderr; use `--progress=plain` for logs
or `--progress=off` to suppress it without hiding diagnostics.

### Local packages

Declare local dependencies in `vel.toml`. Each path points to a directory with its own `vel.toml`, relative to the declaring manifest. Without `tasks.vel`, the default entry is `<source>/main.vel`; `source` defaults to `src`.

```toml
[package]
name = "app"

[dependencies]
greeting = { path = "../salutations" }
```

In [the example app](examples/packages/app/src/main.vel), `import greeting { message }` gets `message` from [the dependency's `src/lib.vel`](examples/packages/salutations/src/lib.vel). That file re-exports `message` from `english.vel`. Consumers cannot import `greeting.english` directly.

To use the same library from Git, replace the `greeting` dependency with a full
commit pin. The optional `path` selects a package inside the repository.

```toml
[dependencies]
greeting = { git = "https://github.com/silk-lang/vel.git", rev = "fd424da4e3b07de9ceec7cbf604e6a9447adf962", path = "examples/packages/salutations" }
```

Vel fetches a [pinned dependency](docs/package-build-plan.md#git-dependencies)
on first import and reuses the checkout offline.

Try the two targets in [tasks.vel](examples/packages/app/tasks.vel) with `vel` on `PATH`:

```sh
cd examples/packages/app
vel run                         # Hello from salutations!
vel run --target plain          # Hello from the app!
vel task release                # Submit an optimized build of app
vel plan --target app > request.json
vel compile request.json        # Rebuild from source without reading manifests or running tasks
```

By default, a target can import any declared dependency. `build.only(names)` narrows that list. The `plain` target allows none, so its plan needs only the app package. See [Packages and task-owned builds](docs/package-build-plan.md) for target selection, generated files, and when to regenerate a request.

### Testing (`vel test`)

Write co-located top-level `test "name" [! Err] { ... }` blocks directly inside any `.vel` module — they are skipped with zero overhead in non-test builds (editing a `test` block never invalidates `vel build` caches). Inline inferred `effect { ... }` blocks (and `move effect { ... }`) infer return, error, and service requirements from their body so you can wire mocks and ambient overrides directly via `run effect { ... } |> Effect.provide(...)` with no wrapper function (see [examples/testing/](examples/testing/main.vel)):

```vel
test "loadConfig parses mock IO" ! ConfigError {
  var a = testAlloc()
  var mock = MockIo.new(a)
  _ = expectOk(mock.seedFd(10, "remote:8443\n"))
  var logs = MemoryLogger.new(a, LogLevel.Info)

  var cfg = run effect {
    run loadConfig(10, a)
  }
  |> Effect.provide(&mut mock)
  |> Effect.provide(&mut logs)

  expectDeepEq(&cfg, &expected)
}
```

Assertions (`expectEq`/`expectEqual`, `expectDeepEq`, `expectStrEq`, soft `check*`, `expectPanic`, `note`, `skip`, leak-checked `testAlloc()`, and cacheable `tempDir()`) report to the ambient `std.testing.TestRunner` service with structural field-path diffs on structs, enums, slices, and strings. By default `vel test` links `std.testing.runner`, which tracks executed function digests (`silk_seen`) and host inputs (`std.testing.observe`) for surgical per-test caching and crash/timeout resume:

```sh
# Test a file (and all reachable imported modules) directly
vel test examples/testing/main.vel -v

# Run the core standard library tests. See stdlib/README.md for the optional OpenSSL suite.
vel test --stdlib "$PWD/stdlib" --include-stdlib-tests --root "$PWD/stdlib" stdlib/tests.vel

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

Vel code written with `x := value` or a bare `x: Type = value` is rewritten to `var` and `const`.

### Language Server (`vel lsp`)

For a package project, open the directory containing `vel.toml` as the workspace and run `vel build --target <name>` there. The editor uses the last successful build's package map from `.vel-cache/requests/request.json` without running tasks. Rebuild with the default cache location to switch targets or refresh bindings.

`vel-lsp` is a dual Vel (`.vel`) + C (`.c`/`.h`) LSP 3.17 server written in Vel (`lsp/`) and backed by the persistent `vel --analyze-server` engine with zero-disk-write overlays and automatic `compile_commands.json` discovery. It supports live diagnostics, hover, go-to-definition (across Vel modules, `std.*`, and `import c` into C headers), references, completions, document/workspace symbols, semantic tokens, formatting, rename, and `$/cancelRequest`.

```sh
# Build both vel and vel-lsp into build/release/
tools/build-vel.sh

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
        root_dir = vim.fs.root(0, { "vel.toml", "tasks.vel", "compile_commands.json", ".git" }),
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
