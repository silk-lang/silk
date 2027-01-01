# silk

`silk` is a systems programming language evolving from C toward modern ergonomics and safety without sacrificing compilation speed or incrementality. It pairs a preprocessor-free module system with cached direct C header imports (`import c`), zero-overhead lazy effects and services, fast NLL borrow checking, deterministic `Drop`, a pure-C baseline (`silk cc`), a dual Silk + C LSP 3.17 server (`silk lsp`), dual native backends (`direct` and `llvm`), and content-addressed incremental caching.

## Repository Layout

- [`compiler/`](compiler/README.md) — self-hosted Silk compiler, bootstrap checks and benchmarks
- `compiler/src/lang/` — `silk` language compiler, formatter (`silk fmt`), persistent analysis server (`--analyze-server`), task/build runner, and benchmark suite
- `compiler/src/c/` — pure-C baseline compiler (`silk cc`) kept free of `silk`-specific features as an honest A/B reference
- `compiler/src/backend/` & `compiler/src/driver/` — shared SSA IR, optimization passes, direct native backends/linkers (x86_64/ELF, AArch64/Mach-O, WebAssembly), and LLVM bitcode backend
- `lsp/` — pure-Silk LSP 3.17 server (`silk-lsp`, launched via `silk lsp`) supporting both `.silk` and `.c`/`.h` workspaces
- [`stdlib/`](stdlib/README.md) — standard library guide, API conventions, platform limits and test commands
- `examples/` — runnable examples, including bidirectional C interop ([`examples/c_interop/`](examples/c_interop/main.silk)) (see [examples/README.md](examples/README.md))
- `docs/invariants.md` — normative language, visibility, and incrementality invariants
- [`docs/verification.md`](docs/verification.md): contracts on functions and how `silk verify` proves them

## Graphics and games

The active [silk-modules](https://github.com/silk-lang/silk-modules) repository contains [gfx3d](https://github.com/silk-lang/silk-modules/tree/main/gfx3d) and the WebGPU bindings. Check its compiler pin before building examples. Its task and export syntax can differ from this branch.

For Wasm hot loops, read large records through a borrow such as `const body = &w.bodies[i]` when you need a few fields. Assigning the record to a local makes a value copy. Keep the borrow short and update individual fields when possible.

Unsuffixed floating literals and local constants inferred directly from them take the width of an `f32` operand in arithmetic and comparisons. Use an explicit `f64` annotation to keep double precision. For wasm32-unknown-unknown links, `--backend=llvm -O3` enables full link-time optimization by default. Use `-fno-lto` to opt out or `-flto=thin` to request thin LTO.

## Install a dev build

Download the compiler for Linux x86-64 or Apple Silicon macOS. The [release manifest](https://releases.silklang.org/releases.json) lists all builds and their SHA-256 checksums.

```sh
# Last manually pinned compiler
curl -fsSL https://releases.silklang.org/install.sh | sh

# Newest successful build
curl -fsSL https://releases.silklang.org/install.sh | sh -s -- --latest

# A specific ID from releases.json
curl -fsSL https://releases.silklang.org/install.sh | sh -s -- --release 11660-211641b2ebcd
```

Add `$HOME/.silk/bin` to `PATH`. The installer verifies the archive's SHA-256, keeps each compiler with its stdlib and C headers under `~/.silk/versions`, and switches the `silk` symlink. Set `SILK_HOME` to change the install directory.

Run `silk --version --json` to see the exact compiler identity. Use
`sh install.sh --version VERSION` for a published SemVer. See the
[package tools guide](docs/package-tools.md) for version ranges, `silk x`,
sandbox prerequisites and import permission checks.

### Publish and pin

Each push to `main` builds the self-hosted Silk compiler on Linux and macOS with LLVM at `-O2`. The release ID combines `git rev-list --count HEAD` and the first 12 characters of the commit SHA. Only after both archives upload does `releases.json` list the new ID and its checksums. The highest commit count wins `latest`, even when jobs finish out of order. A new ID with the same count wins a tie.

To change the default or roll back, open **Actions → Pin release → Run workflow** on `main` and enter an ID from `releases.json`. Publishing never changes the pin.

The [Release workflow](https://github.com/silk-lang/silk/actions/workflows/release.yml) runs `silk task publish` with the Actions secret `CLOUDFLARE_API_TOKEN` and variable `CLOUDFLARE_ACCOUNT_ID`. It needs read and write access to the public `vel-releases` R2 bucket. The pin workflow uses the checksum-pinned bootstrap compiler from `tools/build-stage0.sh` to run `silk task pin` even if the current compiler fails to build.

## Building `silk`

For a development build, run `silk build` from the repository
root. The compiler lands at `compiler/.silk-cache/out/silk`. Add `--all` to build
`lsp/.silk-cache/out/silk-lsp` too. If your installed compiler still requires statement
semicolons, or reports `C0156` in files of `stdlib/` because it cannot read contracts, build
the new CLI from the repository root first.

```sh
tools/build-stage0.sh
tools/build-stage1.sh build/stage0/bin/silk build/silk
./build/silk build --all --stdlib stdlib
```

### Release build

Silk builds itself. On Linux x86-64 or Apple Silicon macOS, install Clang
and LLVM, then run these commands from the repository root.

```sh
tools/build-silk.sh
./build/release/silk --help
```

This downloads the checksum-pinned Silk bootstrap into `build/stage0` and
builds `silk` and `silk-lsp` in `build/release`. To use an existing compatible
compiler offline, run `tools/build-silk.sh /path/to/silk`.

See [the compiler guide](compiler/README.md) for the three-stage bootstrap,
test suites and benchmark commands.

## Using `silk`

### Start a project

`silk init [directory]` creates a runnable `src/main.silk` and ignores `/.silk-cache/` in a new `.gitignore`. It works offline and defaults to the current directory. Existing ignore rules are left alone. Initialization refuses to overwrite an entry or initialize over `silk.toml` or `tasks.silk`.

```sh
silk init hello
cd hello
silk run  # Hello, Silk!
```

### Statement boundaries

End a simple statement or declaration with a line break, a closing brace or
the end of the file. Silk rejects trailing semicolons. Keep both separators
in a `for` header, including `for (;;)`. Use `{}` for an empty loop body.

```silk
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

### Operators on structs

A struct with an `add` method also works with `+`. The names are `add`, `sub`, `mul`, `div` and `neg`, and `scale` for a product with a number.

```silk
struct Vec2 { x: f32, y: f32 }
impl Vec2 {
  fn add(self: Self, b: Vec2) -> Vec2 { return { self.x + b.x, self.y + b.y } }
  fn scale(self: Self, n: f32) -> Vec2 { return { self.x * n, self.y * n } }
}

fn moved(at: Vec2, speed: Vec2, seconds: f32) -> Vec2 {
  return at + speed * seconds
}
```

`at += speed * seconds` works too. The method must take `self` by value or as `&Self`.

### Program entry

`main` has no parameters, or `argc: i32` and `argv: **u8` as in C. `std.env.argsFromMain` makes a `Vec<str>` of them. A `pub fn main` with other parameters is an ordinary function that other modules can call. With `-ffreestanding` your own code calls `main`, with any parameters.

In addition to a plain integer exit status, `main` can return a `Result` or a lazy `Effect`. Without a return type the program exits with 0. You can also write a fallible `effect fn main`. Any other result is an error. Provide all required services inside the program. The compiler rejects unresolved requirements at the entry point.

```silk
fn main() -> Result<i32, u8> {
  return .Ok(0)
}
```

The runtime executes a returned effect once. An integer success value becomes the exit status. Other successes, including void, exit with 0. An `.Err` or `fail` exits with 1.

### Compose lazy effects

Declare independent failures and required services with comma-separated rows, as in `Effect<User ! NetworkError, DecodeError ? HttpClient, Cache>`. Use `Effect.catch<NetworkError>` to recover from a whole domain and `std.effects.with` to supply a service. The [effect rows guide](docs/effect-rows.md) and [runnable example](examples/effect_rows/main.silk) show how to preserve the rest of both rows in a library function.

### Validate data with a schema

Use `std.schema` when a value can have the right Silk type but still be
invalid for your application. A `u16` can hold zero, for example, but a
client needs a nonzero destination port.

```silk
import std.schema as Schema

struct Endpoint { pub port: u16 }

const EndpointSchema = Schema.Struct<Endpoint>({
  .port = Schema.Int |> Schema.atLeast(1),
})

fn main() -> Result<i32, Schema.ValidationError> {
  var server: Endpoint = { .port = 443 }
  try Schema.validate(EndpointSchema, &server)
  return .Ok(0)
}
```

Change `443` to `0` to trigger `BelowMin`. The `try` propagates the error
and the program exits with status 1. The [schema walkthrough](stdlib/schema/README.md#decode-and-validate-json)
shows how to read JSON, handle a failed rule and encode a valid value.
See [custom checks](stdlib/schema/README.md#custom-checks) for rules that
compare fields and [transformations](stdlib/schema/README.md#transformations)
for converting between types.

### Compile a `.silk` program directly

```sh
# Single-file build
./build/release/silk -O2 -o /tmp/silk-hello examples/hello/main.silk
/tmp/silk-hello

# Multi-module build with explicit root, cache dir, and cache trace
./build/release/silk --root examples/pipeline --cache-dir /tmp/silk-cache -O2 --trace -o /tmp/silk-pipeline examples/pipeline/main.silk

# Build with LLVM instead of the default direct backend
./build/release/silk --backend=llvm -O2 -o /tmp/app main.silk
```

At `-O0` an index or a subslice outside its array, slice or `str` stops the
program with its place, the index and the length, and fails a test. In an
object from `-c` or `-S` it stops the program without a message. Optimized
builds leave the checks out. `-fbounds-checks` and `-fno-bounds-checks` choose
either at any level. Raw pointers and C files are never checked.

Every optimization level uses the direct backend by default on x86-64 Linux
and Apple Silicon macOS, for `silk` and `silk cc`. Silk picks LLVM without
being asked for other targets (WebAssembly included), and for `-shared`,
`-flto`, `--clang=<path>` and `--dump=llvm`. Pass `--backend=direct` or
`--backend=llvm` to choose yourself.

Floating-point arithmetic rounds after every operation, so `a * b + c` gives
the same result on every target. Call `std.math.fma` for a fused result, or
pass `-ffp-contract=on` to let the compiler fuse within an expression. C code
keeps C's default and may fuse where the target has the instruction.

A cast from a float to an integer drops the fraction and saturates: a value
that does not fit gives the nearest one that does, and NaN gives 0. Constants
and every target agree. `std.math.roundEven` rounds to the nearest whole number,
a half to the even one, as one instruction where the target has it.

On Linux and macOS, the LLVM backend can reuse a local code generation
daemon for up to 60 seconds of idle time. Silk separates daemons by user,
protocol version, compiler executable and explicit `SILK_LIBLLVM` selection.
These settings apply to both `silk` and `silk cc`.

- Set `SILK_NO_LLVM_DAEMON=1` to keep LLVM work in the build process when
  measuring CPU time or comparing cold builds.
- An installed Silk for Linux brings an LLVM library (`lib/silk/libsilk-llvm.so`),
  so it needs none from the system. [`tools/llvm`](tools/llvm/build.sh) builds it
  from LLVM 18. Elsewhere, Silk looks for the LLVM of the system.
- Set `SILK_LIBLLVM` to the path of a specific shared library to try before
  these defaults.
- Set `SILK_NO_LIBLLVM=1` to bypass both the daemon and in-process libLLVM
  and use external Clang for code generation. WebAssembly code then has no
  SIMD, as LLVM shifts some vectors wrongly and only Silk's own use of the
  library corrects that.

### Preprocessor-free C interop (`import c`, mixed `.silk` + `.c`, `unsafe export fn`)

`.silk` source files have no C preprocessor (`#include`, `#define`, etc. are rejected with `V0088`). Instead, import C headers directly with cached interface synthesis, link `.c` sources in the same invocation, expose Silk functions to C with `unsafe export fn` / `pub unsafe export fn`, and emit a C header with `--emit-header` (see [examples/c_interop/](examples/c_interop/main.silk)):

```sh
# Compile mixed .silk + .c together and emit a C header for exported Silk symbols
./build/release/silk --root examples/c_interop --emit-header /tmp/silk_exports.h -O2 -o /tmp/silk-cinterop examples/c_interop/main.silk examples/c_interop/mylib.c
/tmp/silk-cinterop
```

In `tasks.silk` (`std.build`), mixed projects can pass `cSources` / `includeDirs` on `TargetSpec` (or `b.addCSources` / `b.addIncludeDirs`).

### Project commands (`silk build`, `silk run`, `silk plan`, `silk verify`, `silk task`)

Run project commands from the directory containing `silk.toml`, `tasks.silk` (see [examples/tasks_app/](examples/tasks_app/tasks.silk)), or a zero-config `src/main.silk`:

```sh
silk plan          # Print a JSON build request without running build steps
silk build         # Build the default target (pass --trace for cache details)
silk run           # Build and run the default executable target
silk test          # Build and run test targets (with surgical per-test caching)
silk verify        # Prove the contracts of every target
silk task --list   # List custom tasks defined in tasks.silk
silk task <name>   # Run a named task (pass task args directly)
```

For LLVM link-time optimization, use `silk build --backend=llvm -O3 -flto=full` or `-flto=thin`. Use `-fno-lto` to disable it. Both manifest-only projects and targets configured by `std.build` record explicit LTO flags in the build request so `silk compile` can replay them.

Project commands also take `-g`, `-fbounds-checks`, `-fno-bounds-checks`, `-ffp-contract=`, `-ffenv-access` and the CPU
flags of the compiler, such as `-march=x86-64-v3`, `-mavx2`, `-msimd128` and `-pthread`. They go into the build request of every target
of the command. An option that a command does not have is an error. `silk test` runs tests on this machine, or in
Node.js with `--target wasm32-unknown-unknown`, and refuses the `--target` of another one.

### Build cache

Project commands and direct compilation share compiler artifacts under
`$SILK_HOME/cache/v1` (default `~/.silk/cache/v1`). The compiler keeps separate
stores for Silk and `silk cc` and scopes each store to the compiler executable.
Compatible builds reuse module interfaces, compiled fragments, function bodies
and LLVM objects across projects and worktrees. Outputs, test records, step
stamps and the editor's last successful request stay in the project's `.silk-cache/`
by default.

The installer runs `silk warm`, which compiles the common standard modules with the
usual debug and release options. Every build with the same options starts from the
result, also one with its own `--cache-dir`. Only the LLVM objects among it are for builds
with the shared cache. `silk warm <options>` adds others, such as
`silk warm -O3`. Nothing depends on it: without a match the build compiles them itself.

Try switching configurations with `silk build --trace`, `silk build --cfg fast --trace`,
then `silk build --trace` again. Silk can reuse the first configuration's fragments
on the third build. It still checks the current output before skipping the link.
Set distinct `out` paths on named targets to keep both executables.

Use `silk build --cache-dir ./scratch` to put project state and compiler caches
under a directory of your choice. For direct compilation, `silk --cache-dir DIR main.silk`
sets the compiler cache itself. [Cache details](docs/workspaces.md#cache-locations)
cover configuration keys and concurrent builds.

### Workspaces

A [workspace](docs/workspaces.md) names projects in `silk.work.toml`. Each member
keeps its own `tasks.silk`, working directory, outputs and test records. Members
share compiler artifacts by default. From this repo:

```sh
silk graph build --all                       # Inspect jobs without running tasks
silk build --all -j 8                        # Share eight workers across builds
silk test -m compiler --target lang_tests    # Run one suite
silk task -m compiler --list                 # List the member's custom tasks
silk run -m compiler -- --help               # Run the newly built compiler
silk build --all --watch                     # Rebuild on input changes
```

Use `silk task -m <member> <name> [args...]` to run a member task. Without `-m`,
`silk task` stays local. Progress goes to stderr; use `--progress=plain` for logs
or `--progress=off` to suppress it without hiding diagnostics.

### Local packages

Declare local dependencies in `silk.toml`. Each path points to a directory with its own `silk.toml`, relative to the declaring manifest. Without `tasks.silk`, the default entry is `<source>/main.silk`; `source` defaults to `src`.

```toml
[package]
name = "app"

[dependencies]
greeting = { path = "../salutations" }
```

In [the example app](examples/packages/app/src/main.silk), `import greeting { message }` gets `message` from [the dependency's `src/lib.silk`](examples/packages/salutations/src/lib.silk). That file re-exports `message` from `english.silk`. Consumers cannot import `greeting.english` directly.

To use the same library from Git, replace the `greeting` dependency with a full
commit pin. The optional `path` selects a package inside the repository.

```toml
[dependencies]
greeting = { git = "https://github.com/silk-lang/silk.git", rev = "4a646dd22cc3e1726de098bf821794565ae077ad", path = "examples/packages/salutations" }
```

Silk fetches a [pinned dependency](docs/package-build-plan.md#git-dependencies)
on first import and reuses the checkout offline. Review HTTPS dependencies before
authorizing unrestricted local use with `silk trust DIGEST`.

Try the two targets in [tasks.silk](examples/packages/app/tasks.silk) with `silk` on `PATH`:

```sh
cd examples/packages/app
silk run                         # Hello from salutations!
silk run --target plain          # Hello from the app!
silk task release                # Submit an optimized build of app
silk plan --target app > request.json
silk compile request.json        # Rebuild from source without reading manifests or running tasks
```

By default, a target can import any declared dependency. `build.only(names)` narrows that list. The `plain` target allows none, so its plan needs only the app package. See [Packages and task-owned builds](docs/package-build-plan.md) for target selection, generated files, and when to regenerate a request.

### Testing (`silk test`)

Write co-located top-level `test "name" [! Err] { ... }` blocks directly inside any `.silk` module — they are skipped with zero overhead in non-test builds (editing a `test` block never invalidates `silk build` caches). Inline inferred `effect { ... }` blocks (and `move effect { ... }`) infer return, error, and service requirements from their body so you can wire mocks and ambient overrides directly via `run effect { ... } |> Effect.provide(...)` with no wrapper function (see [examples/testing/](examples/testing/main.silk)):

```silk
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

Assertions (`expectEq`/`expectEqual`, `expectDeepEq`, `expectStrEq`, soft `check*`, `expectPanic`, `note`, `skip`, leak-checked `testAlloc()`, and cacheable `tempDir()`) report to the ambient `std.testing.TestRunner` service with structural field-path diffs on structs, enums, slices, and strings. By default `silk test` links `std.testing.runner`, which tracks executed function digests (`silk_seen`) and host inputs (`std.testing.observe`) for surgical per-test caching and crash/timeout resume:

```sh
# Test a file (and all reachable imported modules) directly
silk test examples/testing/main.silk -v

# Run the core standard library tests. See stdlib/README.md for the optional OpenSSL suite.
silk test --stdlib "$PWD/stdlib" --include-stdlib-tests --root "$PWD/stdlib" stdlib/tests.silk

# Filtering, output formats, timeout, leak checking, and cache control
silk test examples/testing/main.silk --filter loadConfig --format json
silk test examples/testing/main.silk --file math.silk --format tap --timeout 30
silk test examples/testing/main.silk --no-cache --leak-check
silk test examples/testing/main.silk --no-leak-check

# Run the tests as WebAssembly in Node.js, which has to be on PATH. A trap fails only the test that it is in.
# What they import must not need an operating system. In a project, this runs the default tests; a target of
# tests can also set .targetTriple.
silk test src/parser.silk --target wasm32-unknown-unknown

# Pluggable userland test runner iterating Build.tests()
silk test examples/testing/main.silk --test-runner examples/testing/custom_runner.silk

# Or define named test targets (including custom testRunner) in tasks.silk:
#   b.addTest({ .name = "unit", .entry = "main.silk", .root = "." })
#   b.addTest({ .name = "custom", .entry = "main.silk", .root = ".", .testRunner = "custom_runner.silk" })
silk test --target custom
```

### Contracts and proofs (`silk verify`)

Say what a function expects and gives back, and let `silk verify` prove it for every input, show inputs that break it, or say that it cannot decide. It also finds an index out of bounds, a division by zero and a failed assertion in the code that a contract reaches.

```silk
fn indexOf(data: &[u8], wanted: u8) -> usize
  ensures { result == data.len || data[result] == wanted }
{
  var i: usize = 0
  while (i < data.len && data[i] != wanted)
    invariant { i <= data.len }
    decreases { data.len - i }
  {
    i += 1
  }
  return i
}
```

```sh
silk verify                       # Prove the contracts of the project
silk verify src/search.silk       # Start at one file
silk verify --filter indexOf      # Only contracts whose name holds the text
```

Ordinary builds ignore contracts, so the executable is the same with and without them. [Contracts and proofs](docs/verification.md) covers the clauses, the outcomes and what a proof takes for granted.

### Formatting (`silk fmt`)

Format `.silk` and C source files in place, or verify formatting in CI:

```sh
silk fmt path/to/file.silk
silk fmt --check path/to/dir/
silk fmt --stdin < input.silk
```

### Language Server (`silk lsp`)

The server ships with the compiler, next to `silk`. It needs no build before it can check a file. Imports resolve through the nearest `silk.toml` whose source directory holds the file. Without one, the module root is the nearest directory with a `main.silk` or `tasks.silk`. The server never runs tasks and never downloads Git dependencies, so build once to fetch those and to create generated files.

`silk-lsp` is a dual Silk (`.silk`) + C (`.c`/`.h`) LSP 3.17 server written in Silk (`lsp/`) and backed by the persistent `silk --analyze-server` engine with zero-disk-write overlays and automatic `compile_commands.json` discovery. It supports live diagnostics, hover, go-to-definition (across Silk modules, `std.*`, and `import c` into C headers), references, completions, document/workspace symbols, semantic tokens, formatting, rename, and `$/cancelRequest`.

Imports complete as you type them, from the first part of the path to the names in braces. Completion also offers names that the file does not import yet and adds the import, and a quick fix does the same for a name that is already there. To look around the standard library, type `import std.`, hover a module for its description and names, go to its definition, or search the workspace symbols, which include the library. Editors can show it as a tree with two requests of our own: `silk/modules` lists the modules, and `silk/exports` with the `uri` of one lists what it offers.

```sh
# Build both silk and silk-lsp into build/release/
tools/build-silk.sh

# Launch over stdio (invoked by your editor)
./build/release/silk lsp

# Optional CLI flags (supported by `silk lsp` and `silk-lsp` directly):
#   --silk <path>       compiler binary path (or SILK_BIN env var)
#   --stdlib <path>    stdlib directory path (or SILK_STDLIB env var)
#   --log-level <lvl>  trace|debug|info|warn|error|off (default: warn)
#   --log-file <path>  write structured NDJSON logs to file (default: stderr)
```

#### Editor Setup

- **VS Code**: install the [Silk extension](https://github.com/silk-lang/silk-vscode).
- **Zed**: install the extension in [tree-sitter-silk](https://github.com/silk-lang/tree-sitter-silk#zed). That repository also has the tree-sitter grammar for Neovim and Helix.
- **Neovim** (Lua `vim.lsp.start` / `nvim-lspconfig`):
  ```lua
  vim.api.nvim_create_autocmd("FileType", {
    pattern = { "silk", "c" },
    callback = function()
      vim.lsp.start({
        name = "silk-lsp",
        cmd = { "/path/to/build/release/silk", "lsp" },
        root_dir = vim.fs.root(0, { "silk.toml", "tasks.silk", "compile_commands.json", ".git" }),
      })
    end,
  })
  ```
- **Helix** (`languages.toml`):
  ```toml
  [language-server.silk-lsp]
  command = "/path/to/build/release/silk"
  args = ["lsp"]
  ```
- **Other LSP clients**: configure the server command as `silk` with args `["lsp"]` (or invoke `silk-lsp` directly with `--silk /path/to/silk`) for `.silk`, `.c`, and `.h` files.

### Baseline C compiler (`silk cc`)

Invoke the pure-C baseline compiler directly for A/B testing or C compilation:

```sh
./build/release/silk cc -O2 -o /tmp/hello hello.c
./build/release/silk cc --backend=llvm -O2 -o /tmp/hello hello.c
```

Headers are searched in the order of GCC: first the `-I` directories, then `-isystem`, then those of the compiler and the system. `CPATH`, `C_INCLUDE_PATH` and `LIBRARY_PATH` add directories, also when `silk` compiles files directly. `-nostartfiles`, `-nodefaultlibs` and `-nostdlib` leave out the start files, the system libraries, or both.

`-E` writes the preprocessed text with its lines and line markers, `-E -P` without markers, and `-E -dM` all macros. C files see `__OPTIMIZE__`, `__PIC__` and `__PIE__` as with GCC, and `__DATE__` and `__TIME__` in local time or from `SOURCE_DATE_EPOCH`. `_FORTIFY_SOURCE` is accepted but adds no checks, because Silk does not know the sizes of objects behind pointers.

It takes the options of gcc and Clang. One that would make a different program, such as `-m32`, `-fshort-enums` or
`-fsanitize=`, is either done or refused. Options about speed or protection, such as `-funroll-loops` or
`-fstack-protector`, can have no effect. The same holds for C files that `silk` compiles. For Linux, linker options
such as `-Wl,--defsym`, `-Wl,--wrap` and `-Wl,-T` need `--backend=llvm`, without `-static`.

## Running Benchmarks

The opt-in 61-module, 30-scenario warm-edit benchmark suite (`BenchSilk`) compares `silk` (`direct` and `llvm`) against `silk cc`, `clang+ninja`, and `rust` (`cargo`), verifying identical runtime exit codes and strict incremental cache invariants across every scenario.

```sh
# Default: runs both direct and llvm backends vs silk cc, clang+ninja, and rust at -O0
# and prints a unified side-by-side comparison table + summary footer
build/release/silk --root compiler/src --stdlib stdlib --backend=llvm -O2 -o build/bench-silk compiler/src/bench_silk.silk
build/bench-silk

# Single-backend runs
build/bench-silk --backend=direct
build/bench-silk --backend=llvm

# Optimized (-O2) run across all 4 compilers (combinable with --backend=...)
build/bench-silk --opt=O2
```
