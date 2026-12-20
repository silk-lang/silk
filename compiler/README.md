# Building Vel with Vel

Run these commands from the repository root. Have Clang and LLVM available
for the LLVM backend, C interop and runtime tests.

## Bootstrap

The binary seed is Vel release `381-96ec75f2fd40`. The ID and
Linux x86-64 and macOS arm64 archive digests are recorded in
[`tools/build-stage0.sh`](../tools/build-stage0.sh). The installer checks
the digest before extraction. It uses `build/stage0` inside the checkout
and leaves the user's installed Vel alone.

The binary seed requires statement terminators. The script uses it to compile
the transitional compiler from Git revision `2d7eea6` and its matching stdlib.
This produces a stage 0 that can read the current tree. Shallow checkouts need
access to that revision on the remote. Once both native archives of a
semicolon-free compiler have been verified, pin them and remove this extra
build step.

```sh
tools/build-stage0.sh
stage0=$PWD/build/stage0/bin/vel
tools/bootstrap-vel.sh "$stage0" both
```

For offline builds, pass a compatible executable to `tools/bootstrap-vel.sh`
or `tools/build-vel.sh`. To reconstruct the last Silk-based bootstrap, see
the compiler guide at Git tag `bootstrap-314876d`.

The pinned compiler can miscompile the packed expression operator tags when
it emits LLVM. Both release and local builds first use Direct at `-O0` to
build the current compiler. That compiler then emits the LLVM release build.

Linux x86-64 release builds use ThinLTO to optimize calls across compiler
modules. This takes longer to build the compiler but can improve its subsequent
compile times. To reproduce the release configuration, install Clang 18 and
LLD 18 (`clang-18` and `lld-18` on Ubuntu), then run:

```sh
mkdir -p build/stage1 build/release
tools/build-stage1.sh "$stage0" build/stage1/vel
VEL_NO_LLVM_DAEMON=1 build/stage1/vel --stdlib stdlib --root compiler/src --no-cache \
  --backend=llvm -O2 -flto=thin --clang="$(command -v clang-18)" \
  -Wl,--thinlto-jobs=4 -Wl,--threads=4 \
  -o build/release/vel compiler/src/main.vel
```

The recipe requests four linker workers. The ThinLTO driver currently forwards
only library paths and libraries, so LLD can use more workers.
macOS release builds continue to use ordinary LLVM O2.

To advance the seed, verify both native builds of a published release,
then update the ID and both SHA-256 values together from
[the manifest](https://releases.silklang.org/releases.json). The installer's
default channel is controlled separately by the **Pin release** workflow.

Select `direct` or `llvm` to exercise one backend. The script creates a new directory under `build/bootstrap/`
for every run. It builds one Direct `vel1`, then builds `vel2` and `vel3` for
each selected backend using Direct at `-O0` or LLVM at `-O2`.
Leave the sources unchanged until the script exits. Module caching and the
resident LLVM daemon are disabled. The script prints both SHA-256 digests
and fails if `vel2` and `vel3` differ.

For a shorter development cycle, build just the CLI with allocation checks.

```sh
"$stage0" --stdlib stdlib --root compiler/src --cfg allocChecks \
  -o build/vel1 compiler/src/main.vel
```

## Checks

Set `vel` to an absolute path. Select the desired stage from the bootstrap
directory or use the development executable shown here.

```sh
vel=$PWD/build/release/vel
find compiler -name "*.vel" -exec "$vel" fmt --check {} +
for layer in semantic backend driver c lang; do
  "$vel" test --stdlib stdlib --root compiler/src --cfg allocChecks \
    --no-cache "compiler/src/$layer/mod.vel" || exit 1
done
"$vel" test --stdlib stdlib --root stdlib --include-stdlib-tests \
  --cfg allocChecks --no-cache stdlib/tests.vel
```

Add `--backend=llvm -O2` to test LLVM code generation. The project file
`compiler/tasks.vel` also registers the five layer suites. Each suite
includes tests in its dependencies, so their counts overlap.

The process-based ModuleCases suite is separate. It invokes the compiler named
by `VEL_EXE` in temporary projects and checks executable results, diagnostics,
cache invalidation, C imports and project commands. The test process must start
inside this repository. The suite creates an isolated compiler installation
for the missing-stdlib case.

```sh
VEL_EXE="$vel" "$vel" test --stdlib stdlib --root compiler/src \
  --cfg allocChecks --no-cache --timeout 300 --filter ModuleCases \
  compiler/src/lang/tests/runtime.vel
"$vel" --stdlib stdlib --root lsp -o "$(dirname "$vel")/vel-lsp" lsp/main.vel
```

### C and ELF integration

On Linux x86-64, run `tools/test-cc-elf.sh "$vel"` with Clang, LLD,
LLVM tools (including `llvm-dwarfdump`) and binutils on PATH. The check
uses both C backends, creates two FIFOs in a temporary directory, and
checks section collection, archive inputs, debug address lookup and
diagnostics from an unsuccessful link.

Plain C `char` follows the target unless overridden by `-fsigned-char`
or `-funsigned-char`. The last override wins. For ELF executables,
`-Wl,--gc-sections` traces input sections from the entry point, startup
and shutdown arrays and retained sections. Collection works at input
section granularity. Functions sharing a single text section stay
together. `-Wl,--no-gc-sections` disables collection. Uncompressed
DWARF sections in linked objects are kept without repeating `-g`.

## Benchmarks

BenchVel runs 30 incremental build scenarios. Its executable contains the driver
being measured. Compile it with optimizations for timing comparisons.

```sh
"$vel" --stdlib stdlib --root compiler/src --backend=llvm -O2 \
  -o build/bench-vel compiler/src/bench_vel.vel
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

### SQLbench regression check

Before accepting a performance change, compare two release builds with
matching standard libraries, headers and C runtimes on the same idle host.
Use Python 3, a host C compiler, Ninja and a trusted SQLbench M4 checkout.
The script imports its runner and uses a temporary build directory.

```sh
python3 tools/check-sqlbench.py ../sqlbench /path/to/reference/bin/vel \
  /path/to/candidate/bin/vel --jsonl direct.jsonl
```

The default checks Direct. Add `--backend llvm` to check LLVM separately.
For both Vel and C in debug and release, the runner resets project caches,
disables the LLVM daemon and times through linking. Each executable must
reproduce the golden database outside the timed interval. Sample zero warms
the OS cache. The next 11 pairs alternate which compiler goes first.

The check fails on an incorrect database, a failed build or a median paired
slowdown over 10% with the candidate slower in at least 10 of 11 pairs.
Use `--limit PERCENT` to change the threshold. A large but inconsistent
slowdown prints `review`. Repeat it on an idle host. The paired change can
differ from the ratio of the two independently reported medians.

## Linking Vel objects externally

Use `-c --out-dir` to emit the entry object and its imported Vel modules.
For `main.vel` the entry is `main.o` and dependencies are numbered
`main.unit-0.o`, `main.unit-1.o` and so on in dependency order. This keeps
modules with the same basename distinct. Use a fresh directory per build
because the compiler leaves unrelated files and old objects in place.
Plain `-c` and `-c -o file.o` still emit only the entry object.

On Linux x86-64, a program using libc can be linked as a static PIE with
GCC and the host's static libc development files. From the project root,
set `vel` to the compiler path and adjust the source paths as needed.

```sh
objects=$(mktemp -d)
"$vel" --backend=direct -O2 --root src -c --out-dir "$objects" src/main.vel
gcc -static-pie "$objects"/*.o -lm -o app
```

The same command works with `--backend=llvm`. Supply any extra runtime
objects, C sources and libraries the program requires at link time.
Static linking can reduce launch time at the cost of a larger executable.

## Optimizing mixed Vel and C executables

Pass both source files in the same `vel --backend=direct -O3` link to let
Vel inline small, self-contained functions across the language boundary
on x86-64 Linux and arm64 macOS. A Vel caller needs a matching imported
C declaration. A C caller can use a `pub export fn` from Vel. The compiler
checks the calling convention, types and target features before inlining.
Edits to an imported C body invalidate cached Vel code even if the header
stays unchanged.

This optimization covers bounded leaf bodies. The reverse direction currently
handles small external C callers with one unresolved callee and no local data.
Prebuilt objects, debug builds and instrumented tests use ordinary calls.
When `--emit-header` generates the header needed to compile C, only C callers
can use cross-language inlining because Vel modules are compiled first.
See the [mixed benchmark](../examples/bench/x86/README.md#mixed-vel-and-c-calls)
for a runnable example.

## Optimizing a multi-file C link

On x86-64 Linux, pass the C sources together to let the Direct backend
inline across translation units at `-O3`.

```sh
vel cc --backend=direct -O3 -j4 api.c client.c main.c -o app
```

Vel looks for a function with at least 16 references to one other source
file and at least half its relocations going to that file. It selects at
most one pair per link, then checks the bodies and call signatures in SSA.
The original definitions stay available to other callers. Debug builds,
object-only builds, and links containing prebuilt objects skip this step.

The specialized fragment has its own cache entry. Both files and their
included headers contribute dependencies. An edit to either side can cost
more than a single-file rebuild. Passing `--no-cache` runs the same
optimizations without reading or writing the disk cache.

The ordinary SSA and x86-64 passes also run on Vel and mixed programs.
These include packing two loop-carried bytes for comparison and converting
eligible byte switches to lookup tables. On x86-64 the byte comparison
keeps the original short-circuit path at a page boundary or when the
signed index would wrap. Volatile loads always stay separate.
