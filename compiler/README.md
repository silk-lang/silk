# Building Silk with Silk

Run these commands from the repository root. Have Clang and LLVM available
for the LLVM backend, C interop and runtime tests.

## Direct toolchain

With a current Silk compiler that understands the contracts in this checkout,
build the compiler, package supervisor and language server from the repository
root. Both commands use the Direct backend.

```sh
silk task toolchain
silk task archive direct
```

The first command stages the three executables in `build/direct/`. The second
writes `build/silk-direct.tar.gz` with the standard library, C headers and runtime.
Extract the archive together and put its `bin/` on PATH. Run `silk x --help` and
`silk lsp --version` to check both companions. The package supervisor uses
`std.git`, `std.toml` and the standard HTTPS client. It does not invoke Git or
a scripting runtime. See [package tools](../docs/package-tools.md) for the
Linux features required by isolated tasks.

The build host needs the native libraries for Silk TLS. On Linux x86-64 the
package supervisor links OpenSSL 3 libcrypto statically when the archive is
available, together with zlib and zstd if installed. A dynamic build needs
libcrypto on the destination machine. On Apple Silicon the default archive
is `/opt/homebrew/opt/openssl@3/lib/libcrypto.a`. The Linux release utility
links OpenSSL and zlib for authenticated uploads. Local archiving makes no
network requests and needs no credentials.

## Bootstrap

The binary seed is Silk release `11660-211641b2ebcd`. The ID and
Linux x86-64 and macOS arm64 archive digests are recorded in
[`tools/build-stage0.sh`](../tools/build-stage0.sh). The installer checks
the digest before extraction. It uses `build/stage0` inside the checkout
and leaves the user's installed Silk alone.

```sh
tools/build-stage0.sh
stage0=$PWD/build/stage0/bin/silk
tools/bootstrap-silk.sh "$stage0" both
```

For offline builds, pass a compatible executable to `tools/bootstrap-silk.sh`
or `tools/build-silk.sh`.

Release and local builds first use Direct at `-O0` to build the current
compiler. That compiler then emits the LLVM release build.

Linux x86-64 release builds use ThinLTO to optimize calls across compiler
modules. This takes longer to build the compiler but can improve its subsequent
compile times. To reproduce the release configuration, install Clang 18 and
LLD 18 (`clang-18` and `lld-18` on Ubuntu), then run:

```sh
mkdir -p build/stage1 build/release
tools/build-stage1.sh "$stage0" build/stage1/silk
SILK_NO_LLVM_DAEMON=1 build/stage1/silk --stdlib stdlib --root compiler/src --no-cache \
  --backend=llvm -O2 -flto=thin --clang="$(command -v clang-18)" \
  -Wl,--thinlto-jobs=4 -Wl,--threads=4 \
  -o build/release/silk compiler/src/main.silk
```

The recipe requests four linker workers. The ThinLTO driver currently forwards
only library paths, libraries and the options that say how a program starts, so
LLD can use more workers.
macOS release builds continue to use ordinary LLVM O2.

The compiler for Linux x86-64 can start without the dynamic linker and libc, which
take longer to start than a small C file takes to compile. `tools/build-silk.sh` and
the releases build it so if Clang is there. To do the same, add what this prints to
the command:

```sh
compiler/src/driver/static_start/build-compiler.sh build/own-start
```

Such a compiler still loads libc for LLVM, for `LD_PRELOAD` and `/etc/ld.so.preload`, and with `SILK_SYSTEM_LIBC=1`
in the environment.

A profile of what the compiler does most makes it 3 to 9% faster. The Linux releases are built
with one. To do the same, with `llvm-18` and `libclang-rt-18-dev` installed as well:

```sh
tools/build-profile.sh build/stage1/silk build/silk.profdata
SILK_PROFILE=build/silk.profdata tools/build-silk.sh
```

The first script builds a compiler that counts, and lets it compile parts of this repository,
which takes about three minutes on four cores. It must never compile the benchmarks that Silk is
measured with. The same sources and the same profile give the same compiler, but two profiles
differ a little, so keep the file. Make a new one for new sources: after 50,000 changed lines hardly
any of the gain was left, and the compiler was 12% larger.

macOS has not been tried. A profile from Linux fits only part of the functions there, so it needs
its own, and a Clang 18 with its profile runtime, since Apple's reads other profile versions.

To advance the seed, verify both native builds of a published release,
then update the ID and both SHA-256 values together from
[the manifest](https://releases.silklang.org/releases.json). The installer's
default channel is controlled separately by the **Pin release** workflow.

Select `direct` or `llvm` to exercise one backend. The script creates a new directory under `build/bootstrap/`
for every run. It builds one Direct `silk1`, then builds `silk2` and `silk3` for
each selected backend using Direct at `-O0` or LLVM at `-O2`.
Leave the sources unchanged until the script exits. Module caching and the
resident LLVM daemon are disabled. The script prints both SHA-256 digests
and fails if `silk2` and `silk3` differ.

For a shorter development cycle, build just the CLI with allocation checks.
The seed cannot read contracts yet, so `tools/build-stage1.sh` hands it a copy
of `stdlib/` and `compiler/src/` without them. It finds only clauses that stand
on one line. Use the stage 1 compiler for everything else.

```sh
mkdir -p build/stage1
tools/build-stage1.sh "$stage0" build/stage1/silk
build/stage1/silk --stdlib stdlib --root compiler/src --cfg allocChecks \
  -o build/silk1 compiler/src/main.silk
```

## Checks

Set `silk` to an absolute path. Select the desired stage from the bootstrap
directory or use the development executable shown here.

```sh
silk=$PWD/build/release/silk
find compiler -name "*.silk" -exec "$silk" fmt --check {} +
for layer in semantic backend driver c lang; do
  "$silk" test --stdlib stdlib --root compiler/src --cfg allocChecks \
    --no-cache "compiler/src/$layer/mod.silk" || exit 1
done
"$silk" test --stdlib stdlib --root stdlib --include-stdlib-tests \
  --cfg allocChecks --no-cache stdlib/tests.silk
```

Add `--backend=llvm -O2` to test LLVM code generation. The project file
`compiler/tasks.silk` also registers the five layer suites. Each suite
includes tests in its dependencies, so their counts overlap.

The process-based ModuleCases suite is separate. It invokes the compiler named
by `SILK_EXE` in temporary projects and checks executable results, diagnostics,
cache invalidation, C imports and project commands. The test process must start
inside this repository. The suite creates an isolated compiler installation
for the missing-stdlib case.

```sh
SILK_EXE="$silk" "$silk" test --stdlib stdlib --root compiler/src \
  --cfg allocChecks --no-cache --timeout 300 --filter ModuleCases \
  compiler/src/lang/tests/runtime.silk
"$silk" --stdlib stdlib --root lsp -o "$(dirname "$silk")/silk-lsp" lsp/main.silk
```

### Contracts of the compiler

Some functions have [contracts](../docs/verification.md): instruction encoders,
constant folding, rounding of float constants, size classes. After a change to
one of them, prove them again. Two need more than the default budget: the
encoder of AArch64 bit masks and the rounding to `f32`.

```sh
"$silk" verify --stdlib stdlib --root compiler/src --budget 30000000 compiler/src/main.silk
```

### Verifier

The `lang` suite includes the tests of `silk verify`. While you work on the verifier, run them alone:

```sh
"$silk" test --stdlib stdlib --root compiler/src compiler/src/lang/verify/mod.silk --filter lang.verify
```

After a change to the solver, also [compare its answers with another solver](../docs/verification.md#check-the-solver-against-another-one).

### C and ELF integration

On Linux x86-64, run `tools/test-cc-elf.sh "$silk"` with Clang, LLD,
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

BenchSilk runs 30 incremental build scenarios. Its executable contains the driver
being measured. Compile it with optimizations for timing comparisons.

```sh
"$silk" --stdlib stdlib --root compiler/src --backend=llvm -O2 \
  -o build/bench-silk compiler/src/bench_silk.silk
build/bench-silk --backend=both --opt=O2
"$silk" --root compiler/src -o build/bench-400k tools/bench-400k.silk
build/bench-400k "$silk"
build/bench-400k "$silk" --backend llvm
```

Run the scale benchmark from the repository root so every compiler uses the
same local standard library. It generates 200 leaf modules of 2,000 lines each plus an
entry module. It times a cold build, an unchanged rebuild and a single leaf
edit. Each build runs in the same temporary project, and each binary must
produce the expected exit code. Compare two compilers with the same generator
and host. On Linux and macOS, add `--resources` to report peak resident
memory and CPU time separately for each compiler invocation. The peak includes
process startup, which can dominate very small incremental builds.

### Error row benchmark

Use the same generator and compiler settings to compare a handwritten wrapper enum with a two-domain failure row. The smaller workload checks both failure cases, a successful build, an unchanged rebuild and a private edit. Use the wrapper variant on older compilers that lack error rows.
The concrete and generic variants add the same forwarding call between steps. Both import
one helper from a shared module. Only its signature changes, from a fixed failure row
to a polymorphic success type, error row and service row.

```sh
build/bench-400k "$silk" --effects wrapper --resources
build/bench-400k "$silk" --effects rows --resources
build/bench-400k "$silk" --effects concrete --resources
build/bench-400k "$silk" --effects generic --resources
build/bench-400k "$silk" --effects direct --resources
build/bench-400k "$silk" --effects flatmap --resources
```

### SQLbench regression check

Before accepting a performance change, compare two release builds with
matching standard libraries, headers and C runtimes on the same idle host.
Point the native benchmark at a trusted [SQLbench M4 checkout](https://github.com/silk-lang/sqlbench).
It reads the C sources, Silk sources and golden fixtures directly. For
checkouts using the older `db/vel/src` layout, the benchmark copies the
`.vel` files into its temporary directory with a `.silk` extension.

```sh
"$silk" --root compiler/src -o build/check-sqlbench tools/check-sqlbench.silk
build/check-sqlbench ../sqlbench /path/to/reference/bin/silk \
  /path/to/candidate/bin/silk --jsonl direct.jsonl
```

The default checks Direct. Add `--backend llvm` to check LLVM separately.
For both Silk and C in debug and release, the runner resets project caches,
disables the LLVM daemon and times through linking. Each executable must
reproduce the golden database outside the timed interval. Sample zero warms
the OS cache. The next 11 pairs alternate which compiler goes first.
The runner schedules C translation units in parallel with `silk cc` and links
with the same driver. Compare timings produced by the same runner because
build scheduling affects wall time. The optional `--jsonl` file must be new.
It records each checked sample, including warmups, with compiler path, profile,
source fingerprint and wall time in seconds and nanoseconds.

The check fails on an incorrect database, a failed build or a median paired
slowdown over 10% with the candidate slower in at least 10 of 11 pairs.
Use `--limit PERCENT` to change the threshold. A large but inconsistent
slowdown prints `review`. Repeat it on an idle host. The paired change can
differ from the ratio of the two independently reported medians.

## Linking Silk objects externally

Use `-c --out-dir` to emit the entry object and its imported Silk modules.
For `main.silk` the entry is `main.o` and dependencies are numbered
`main.unit-0.o`, `main.unit-1.o` and so on in dependency order. This keeps
modules with the same basename distinct. Use a fresh directory per build
because the compiler leaves unrelated files and old objects in place.
Plain `-c` and `-c -o file.o` still emit only the entry object.

On Linux x86-64, a program using libc can be linked as a static PIE with
GCC and the host's static libc development files. From the project root,
set `silk` to the compiler path and adjust the source paths as needed.

```sh
objects=$(mktemp -d)
"$silk" --backend=direct -O2 --root src -c --out-dir "$objects" src/main.silk
gcc -static-pie "$objects"/*.o -lm -o app
```

The same command works with `--backend=llvm`. Supply any extra runtime
objects, C sources and libraries the program requires at link time.
Static linking can reduce launch time at the cost of a larger executable.

## Optimizing mixed Silk and C executables

Pass both source files in the same `silk --backend=direct -O3` link to let
Silk inline small, self-contained functions across the language boundary
on x86-64 Linux and arm64 macOS. A Silk caller needs a matching imported
C declaration. A C caller can use a `pub unsafe export fn` from Silk. The compiler
checks the calling convention, types and target features before inlining.
Edits to an imported C body invalidate cached Silk code even if the header
stays unchanged.

This optimization covers bounded leaf bodies. The reverse direction currently
handles small external C callers with one unresolved callee and no local data.
Prebuilt objects, debug builds and instrumented tests use ordinary calls.
When `--emit-header` generates the header needed to compile C, only C callers
can use cross-language inlining because Silk modules are compiled first.
See the [mixed benchmark](../examples/bench/x86/README.md#mixed-silk-and-c-calls)
for a runnable example.

## Optimizing a multi-file C link

On x86-64 Linux, pass the C sources together to let the Direct backend
inline across translation units at `-O3`.

```sh
silk cc --backend=direct -O3 -j4 api.c client.c main.c -o app
```

Silk looks for a function with at least 16 references to one other source
file and at least half its relocations going to that file. It selects at
most one pair per link, then checks the bodies and call signatures in SSA.
The original definitions stay available to other callers. Debug builds,
object-only builds, and links containing prebuilt objects skip this step.

The specialized fragment has its own cache entry. Both files and their
included headers contribute dependencies. An edit to either side can cost
more than a single-file rebuild. Passing `--no-cache` runs the same
optimizations without reading or writing the disk cache.

The ordinary SSA and x86-64 passes also run on Silk and mixed programs.
These include packing two loop-carried bytes for comparison and converting
eligible byte switches to lookup tables. On x86-64 the byte comparison
keeps the original short-circuit path at a page boundary or when the
signed index would wrap. Volatile loads always stay separate.
