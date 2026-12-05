# compiler

The native Silk compiler, written in Silk.

## Manifest validation

[`silk.build.manifest.Manifest`](../stdlib/silk/build/manifest.silk) is the manifest definition.
The compiler reads it with the shared TOML schema reader. `silk manifest-schema` derives the
published [JSON Schema](../stdlib/silk/build/manifest.schema.json) from that type. The JSON
Schema describes structure; code-backed checks enforce relationships such as dependency sources.

`silk lsp` validates unsaved files whose decoded basename is exactly `silk.toml`. It publishes
`TOML` syntax errors and `MANIFEST_SCHEMA` constraint errors with UTF-8 or UTF-16 source ranges,
refreshes them after edits, and clears them on close. Manifests never enter the Silk parser or
formatter; unrelated TOML files do not receive manifest validation. Filesystem-dependent build
semantics, such as dependency resolution, remain build checks.

LSP clients must include manifest documents in their selector, for example
`{ scheme: "file", language: "toml", pattern: "**/silk.toml" }`, alongside their Silk selector.
No editor client implementation is maintained in this repository.

## Edit replay

`silk check --replay <script>` measures how much of a revisable semantic store an edit
invalidates. It checks the package as `silk check` does, but in a store opened with
`Semantic.make`, then applies each edit of the script to the store's revision, calls
`Semantic.update` and checks again. It prints no diagnostics; each step writes one line:

```text
silk-replay step=1 kind=trivia module=silk/collections/bytes.silk demands=211352 hits=211338 units-run=14 marked-outdated=14 graph-units=64550 graph-bytes=46662656 answers=68759 mir-functions=5927 rejections=5 update-us=238 check-us=904871
```

`demands`, `hits`, `units-run` and `marked-outdated` are what that step added to the store's
`Statistics`; `graph-units` and `graph-bytes` are the dependency graph's size after it, and
`answers` and `mir-functions` the completed answers and lowered MIR functions the store holds.
After each check the replay drops what the language server drops after each of its steps: the
request's roots (`Request.forgetRoots`) and the lowered functions no answer names any more
(`Semantic.releaseStaleMir`), which a unit that reruns has replaced.
`rejections` counts the root package's rejections and every parsed module's syntax errors, and
`update-us` and `check-us` are the wall time of `Semantic.update` and of the check. Step 0 is the
first check. The `replay.update` and `replay.check` spans of a trace cover the same work.

A script is a TOML file of `[[edit]]` tables applied in order; `Kind` in
`src/driver/EditReplay.silk` lists the edit kinds, and the reader names the rule a malformed edit
breaks. The scripts are in `fixtures/replay`:

```sh
cd compiler && silk check --stdlib ../stdlib --replay fixtures/replay/compiler.toml
```

With `--differential`, each step also checks the same revision in a fresh `Semantic.oneShot`
store and compares the two stores' rejections by module, code and span. It writes
`silk-replay-differential step=<n> rejections=<count> differences=<count>`, after one
`silk-replay-differential step=<n> only=revised|one-shot <module> <code> <start>-<end>` line per
rejection only one store reached, and the replay exits with status 1 when any step differs. A
difference is a reconciliation bug in the revisable store. The one-shot store gets the revisable
store's final profile, so a step that edits a `param` declaration compares against the profile
assembled before the edit.

With `SILK_REPLAY_RUNS` set, every edit step also writes one `silk-replay-run step=<n> <unit>`
line per unit it ran, such as `Body silk/collections/bytes.Bytes.append`, and one
`silk-replay-stale step=<n> <unit> <- <dependee>` line per outdated unit that failed
verification, naming the first dependee it found changed: another unit, a whole `file`, or an
`input` by its module and selector. Count them to find what an edit fans out through:

```sh
SILK_REPLAY_RUNS=1 silk check ... --replay <script> | grep '^silk-replay-stale step=4 ' | sort | uniq -c
```

For the standard library, assemble `fixtures/stdlib-root` as the `incremental` CI job's
standard-library replay step does and run
`silk check --stdlib <that directory> --replay <checkout>/compiler/fixtures/replay/stdlib.toml`
in it.

### Replay budgets

The `incremental` CI job judges each replay log against `fixtures/replay/budgets.toml`, whose
header states the step and fanout rules; a `retention` entry (`ci/src/replay/Verdict.silk`)
bounds how much `answers` and `mir-functions` grow over a long session. When a change moves a
step's numbers for a good reason, replay the script and update its entry, allowing about twice the
measured units (at least 20 more) and about two and a half times the largest measured demand
fraction.

### Edit latency benchmark

`bench edits` times the commands of an edit loop after one edit to a package: `silk build`,
`silk check` and `silk test`. It reports the cold run, the first edit after it and the edits
after that side by side, for the kinds of edit `leaf`, `large`, `std` (generic standard-library
code), `signature` (a parameter renamed), `field` (an optional public field added), `comment`,
`lines` (lines added above code) and `test`.
CI does not run it and it asserts nothing about time: run it by hand before and after a change
that claims to make an edit loop faster, on the same quiet machine, and compare the reports.

```sh
silk task --manifest-path ci/silk.toml --stdlib stdlib bench edits \
  --compiler build/silkc --clang "$(command -v clang)" --packages silk-tool
```

Each place it edits, in `ci/src/bench/EditSite.silk`, must hold its line exactly once; move the
place when it no longer does. The whole matrix takes about 50 minutes on a 4-core machine, most of
it in `silk test` on the compiler.

### Language server replay

On Linux and macOS, `bench lsp` opens the compiler sources over framed JSON-RPC, applies
in-memory edits and saves each response in a numbered round directory. URIs appear in responses,
so keep the fixture at the same absolute path for every compiler.

```sh
silk task --manifest-path ci/silk.toml --stdlib stdlib bench lsp \
  --compiler /tmp/baseline-silkc --workspace /tmp/silk-fixture \
  --scenario features --rounds 3 --output /tmp/lsp-before
silk task --manifest-path ci/silk.toml --stdlib stdlib bench lsp \
  --compiler /tmp/candidate-silkc --workspace /tmp/silk-fixture --scenario features \
  --rounds 3 --output /tmp/lsp-after --before /tmp/lsp-before/1
```

Each run prints p50 and p95 wall time in microseconds. `peak-rss-kib` holds the server's
process high-water mark where supported. `--before` compares parsed JSON, including result
order, errors, versions and request IDs. `cold` measures open-to-outline; `warm` runs a CLI
check in the round's cache first, then measures open-to-hover and diagnostics. `settled` polls the
server's `silk/statistics` busy view, so it fails against a compiler without that view.
`--trace-server` writes each round's server trace to `trace.jsonl`; compare latency only between
untraced runs.

### Incremental fuzzer

`fuzz incremental` checks that an incremental build gives what a cold build gives. It copies a
workspace, edits it at random for `--iterations` rounds (20), and after each round builds the
package with the cache the earlier rounds left, sets that build's `build` directory aside and
builds the same sources cold. The two must agree on the exit status, the diagnostics and the bytes
of the executable; `--command check` compares status and diagnostics only. CI does not run it:
run it after a change to the semantic cache, the build record or codegen units.

```sh
silk task --manifest-path ci/silk.toml --stdlib stdlib fuzz incremental \
  --compiler build/silkc --clang "$(command -v clang)" --package silk-tool --iterations 30 --seed 7
```

## Check roots

`silk check --roots` compares a package check with the per-module checks the language server
makes; the `ci` task `corpus check-roots` runs it on every corpus program.

`SILK_VERIFY_MIR=1` enables the mechanical MIR checks used by CI. Use it when reproducing
selfhost compilation failures: it checks compiler-placed drops before MIR compaction, independently
of source borrow checking. Lifetime facts follow only feasible edges for literal or known Boolean
conditions; unknown conditions retain both paths.

`SILK_SSA_SKIP=<pass>[,<pass>...][@<symbol text>]` leaves named passes out of a direct-backend
build, to find the pass behind a miscompile: rebuild with one pass skipped at a time and see which
one makes the program behave. The names are `NAMES` and `SPEED` in `src/backend/SsaPipeline.silk`.
Start a bisection with `SILK_SSA_SKIP=speed`, which makes a speed build optimize as a size build
does. An `@` suffix limits the set to functions whose symbol contains the text, except the
inliner's speed budgets. Verification does not rerun on code a build adopts from its cache,
so pair the switch with `SILK_VERIFY_MIR=1` and a fresh `--cache-dir` when the verifier's report
matters; the report names the pass that broke the function.

## Wasm corpus and benchmark

[`scripts/WasmCorpus.ts`](scripts/WasmCorpus.ts) builds `corpus/native` programs for
`wasm32-wasip1` and runs them as a corpus run, a benchmark against LLVM builds, or a profile; its
source documents the modes and options. Many programs fail on wasm for reasons the backend does
not cause, such as file system access, so judge a backend change against an earlier run with
`--baseline`. In the benchmark, the spread between passes is the machine's noise floor: a change
smaller than it is not a result. Keep benchmark JSON outside the repository.

```sh
node compiler/scripts/WasmCorpus.ts corpus --compiler <silkc> --json before.json
node compiler/scripts/WasmCorpus.ts corpus --compiler <new silkc> --baseline before.json
node compiler/scripts/WasmCorpus.ts bench --compiler <silkc> --wasmtime "$(command -v wasmtime)" --json base.json
node compiler/scripts/WasmCorpus.ts profile --compiler <silkc> --only regex --top 8
```

## Toolchains

The compiler, `silkc` in a release, knows nothing about Silk versions: it runs itself. The
[silk tool](../tool) chooses and installs versions and forwards each command to the selected
compiler with `SILK_TOOLCHAIN` and `SILK_HOME` set.

## Build cache

Caches live in a shared system cache at `$SILK_HOME/cache/v1` (`~/.silk/cache/v1` when
`SILK_HOME` is unset), or inside each workspace's `build/` with `workspace` mode. Precedence is
command-line flags, then environment variables, then `$SILK_HOME/settings.toml`, then the default:

```toml
[cache]
mode = "shared"        # or "workspace"; --cache-mode, SILK_CACHE_MODE
# dir = "/path/to/cache"  # --cache-dir, SILK_CACHE_DIR
max-size = "10G"       # SILK_CACHE_MAX_SIZE
max-age-days = 30      # SILK_CACHE_MAX_AGE_DAYS
kept-compilers = 5
```

`silk cache --help` lists the commands that show, prune and clear it.

`SILK_CACHE_VERIFY=1` recomputes everything each cache gate would reuse, compares the two, and
exits non-zero on a mismatch; `src/driver/CacheVerify.silk` documents it.

### Immutable package caches and external dependency checking

External dependencies (git checkouts, fetched archives, and transitive paths inside them, marked
`external = true` in `silk.build.request::Package`) follow the standard library's two rules:

- **Uniform warning capping**: every warning is suppressed on external dependency and stdlib
  modules in both CLI and LSP output, and `hir.Usage` is skipped on those modules when populating
  `ImportSummaries`.
- **Lazy checking**: `silk check` and `silk build` sweep owned modules (the root package and local
  path dependencies and overrides) eagerly and check external dependency bodies only when
  reachable, while keeping `param` schema registration, `FFI-010` export rooting, `FFI-005`
  foreign claim checking, active `impl` coherence, and root-invariant escape boundaries.

In shared cache mode, immutable external dependencies publish reusable semantic packs under
`<cache>/v1/semantic/<compiler>/packages/<pkgKey>/`. Garbage collection evicts the active
compiler's package caches last and exempts them from automatic age expiry.

## Tracing the compiler

The compiler records its own work as OpenTelemetry spans and logs with `silk.trace`, the way a
Silk program does: `@trace` on the function that does a piece of work, `Trace.span` where the
name or an attribute is only known inside. `src/Tracing.silk` provides the recorder and writes
the trace. It is off unless asked for:

```sh
silk build --trace build.ndjson                       # phases, files, units
silk build --trace build.ndjson --trace-queries 100   # and each query run of 100 µs or more
silk build --trace build.pftrace                      # the same as a Perfetto trace, with counters
```

`--trace` names a file the compiler appends to: OTLP JSON, one request per line, which an
OpenTelemetry collector takes at `/v1/traces` and `/v1/logs` as it is. A file named `.pftrace`
or `.perfetto-trace` gets Perfetto packets instead (`silk.trace.perfetto`), which
[ui.perfetto.dev](https://ui.perfetto.dev) and `trace_processor` open: each span is a slice on
the track of the thread that ran it, each log an instant on the process's `log` track, and every
10 ms the process's resident memory (`memory.resident`) and the share of one processor its
threads used (`cpu`, in percent) are counters. `build`, `check`, `test`, `run`, `debug`, `hash`,
`task` and `lsp` take it. Every process of one command writes to the same file under one trace: the
workspace members a build copies itself for, the copy that writes the semantic cache, and the
compiler a workspace command starts for each member. A traced `check` does its work in its own
process.

`silkc compile --request` takes the same from the `trace` record of its compilation request
(`CompilerTrace` in `silk.build.request`): the `file`, the `queries` threshold, and the `parent`,
a W3C `traceparent` under which the compilation's spans continue the trace of the program that
wrote the request. A command takes that parent as `--trace-parent`. Nothing in the environment
asks for a trace, and a build writes no `trace` record into the request it publishes.

The compilations a tasks program starts are not traced yet: `silk task --trace` and a `build` that
`src/tasks.silk` answers trace the compiler that builds the tasks program, and no `trace` record
reaches the requests its graph compiles. Linux and macOS compilers trace; another host's says it
cannot.

With `--trace-queries`, each run of a semantic query is a span named for its family, such as
`query.Body` or `query.Mir`, with the declaration it is about as `subject`, and each borrow check
is a `borrow.check`. A run about a declaration says where it is written: its package as
`silk.package`, its module's path in the package as `code.file.path`, and the line and column of
its header as `code.line.number` and `code.column.number`. A borrow check gives the package and
path, and its parent query run the line. They nest as the queries demanded each other, so the tree under a
`check.module` or a `codegen.walk` is the order the work was done in. A build runs hundreds of
thousands of them: the value is the number of microseconds a run must take to be written, `0` for
every one. A shorter run is written too when a span below it is, such as the parse of a file an
import read first, so every span of the file has its parent. Recording a span costs about a
tenth of a microsecond. A thread of its own writes the file, about two microseconds a span, most
of that its JSON, while the compiling thread goes on; it stops before the compiler copies itself
with `fork`. A check of the harfrust shaping test harness writes 240,000 spans and takes about 2%
longer. Without `--trace`, or with only the phases traced, a build takes as long as one with no
tracing in the compiler at all.

Whether or not the runs have spans, each compilation logs what they add up to, as log records
under its `semantic` span:

- `queries: {runs} runs for {demands} demands`: the store's `demands`, `hits` and `runs`.
- `query.family {family}`: per family, its `runs`, its `hits` (demands its memo answered without a
  run), how many of those hits were `verified` (marked outdated by an edit, then found current),
  `own_ns` (the time in its runs and in no query they demanded) and `total_ns`.
- `query.module {module}`: the same for the queries about one module's declarations, for each
  module that took a millisecond or more of its own. This is the list of files that are slow to
  check.

The numbers are the records' attributes; `event.template` tells the three apart. The `cache` span
of a store that reads a cache file says what it took from it: `adopted_roots` (module checks
reused), `stale_roots` (those to check again), `adopted_units` (query answers adopted current),
`changed_inputs` (sources and inputs that read differently now), and `own` (whether the file was
the package's own or a dependency's). The `objects` span of a build gives its `units` and how
many were `compiled`, the rest coming from the object cache.

An attribute keeps 64 bytes of text, so a longer path or name keeps its end. The recorder is
bounded and never waits: a trace that lacks spans says so on standard error when the process ends.

A new span is one line. Put `@trace(name: "phase.step")` on the function, or open
`let _traced = Trace.span("phase.step")` and name what it is about with
`Trace.set("module", &Tracing.label(path))`. Without a trace asked for, a span costs a few nanoseconds,
but its attributes are still evaluated: build one that allocates only under `Tracing.on()`. A
span opened for every query or body must be a `Tracing.detail` span. A loop that ends many spans
calls `Tracing.pump()`, and a process calls `Tracing.flush()` before it forks.
