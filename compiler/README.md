# compiler

The native Silk compiler, written in Silk. It builds itself: CI compiles this
package with the pinned seed release (`native-seed.json`) to get N1, then N1
compiles it again.

| Path | What it holds |
| --- | --- |
| `src/` | Compiler source. `main.silk` is the entry point; `lexer/`, `parser/`, `hir/`, `semantic/`, `backend/` (MIR, layout, LLVM text), `diagnostic/`, `format/`, `documentation/`, `driver/` |
| `conformance/` | Native conformance programs and runners |
| `fixtures/` | Test inputs |
| `profiling/` | Measurements of the compiler's generated code |
| `native-seed.json` | The pinned seed compiler used to build N1 |
| `silk.toml` | Package manifest |

The build and test steps CI runs are in `.github/workflows/selfhost.yml`.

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

Verify the schema's official metaschema, tracked manifests and boundary fixtures, together with
the JSON Schema Test Suite, with:

```sh
silk task --manifest-path ci/silk.toml --stdlib stdlib conformance json-schema --compiler /path/to/silkc --clang /path/to/clang
```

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

A script is a TOML file of `[[edit]]` tables applied in order. `kind` is `trivia`, `body`,
`header-same-type`, `header-new-type`, `add`, `delete` or `rename`, and `module` is the edited
module's path below the package's module directory. A rename names the new path in `to`; every
other kind replaces `find`, which must occur exactly once in the module, with `replace`.
`fixtures/replay` holds one script for the compiler and two for the standard library, the
second (`stdlib-long.toml`) twenty edits that add and remove one comment:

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

For the standard library, assemble `fixtures/stdlib-root` as the `stdlib-root` CI job does and
run `silk check --stdlib <that directory> --replay <checkout>/compiler/fixtures/replay/stdlib.toml`
in it.

### Replay budgets

The `incremental` CI job replays both scripts and judges each log against
`fixtures/replay/budgets.toml` with the `replay budgets` task of the `ci` package:

```sh
silk task --manifest-path ci/silk.toml --stdlib stdlib replay budgets --workspace stdlib <log>
```

An edit fails its budget when it runs more units or marks more outdated than the step allows,
or when its demands exceed the allowed fraction of the initial check's. Those demands are the
fixed cost of an update: the recheck walks every root again and hits nearly every unit it
reaches. Verified and unchanged counts are floors, and the compiler script's rejection counts
must match. `update-us` and `check-us` are printed and never judged: they are wall-clock times.
The same job runs the standard library script with `--differential`, which must report
`differences=0` at every step, and replays every corpus program with the `replay corpus` task,
which adds a comment to each `main.silk` and removes it again, concurrently and cached under
`build/ci/replay-corpus`, and requires both stores to agree. The compiler replay runs without
`--differential`, since two compiler stores need more memory than a CI runner has. The long
standard library script's entry has a `retention` budget instead: its `answers` and
`mir-functions` may not grow from step 2 to the last step, so what an edit replaces is released
and a long session stays the same size.

Most of what an edit marks outdated is the edited module's fanout: every unit that reads it,
directly or through another unit, marked and then verified. New code that uses the module adds
to it, so each entry measures it on a trivia edit (its `fanout` step), which is bounded only by a
`ceiling`: a fraction of the initial check's `graph-units`, about three times the measured one.
Adding modules that read the module therefore never needs a budget change, while an edit that
invalidates a large part of the workspace fails. The module's other edits are budgeted with
`outdated-over-fanout`: how many more units than the fanout step marked in the same log the
edit's kind may mark, or fewer when negative. Those offsets move only when the compiler's
invalidation does; each is the measured difference plus 10 units, so ordinary drift passes.

The budgets allow twice the measured units (at least 20 more) and about two and a half times
the largest measured demand fraction. When a change moves a step's numbers for a good reason, replay the
script and update its entry. Measured on 2026-10-22:

| Step | Compiler units | Compiler demands | Stdlib units | Stdlib demands |
| --- | --- | --- | --- | --- |
| initial check | 146,118 | 16,780,544 | 68,944 | 2,303,049 |
| trivia | 6 | 0.6% | 19 | 1.1% |
| body | 5 | 0.6% | 20 | 1.1% |
| header, same type | 10 | 0.6% | 31 | 1.6% |
| add | 12 | 0.6% | 35 | 1.1% |
| header, new type | 9 | 0.6% | 22 | 1.1% |
| delete | 8 | 0.6% | 31 | 1.1% |
| rename | 19 | 0.6% | 187 | 1.5% |

An update marks outdated every unit that consumed a change, directly or through another unit,
and a demand then verifies an outdated unit before it reruns it: the unit stays current when
every dependee it consumed kept its answer, judged by the answer fingerprints. A budgeted
`verified` count is a floor on the units an edit confirms that way. Implementation heads and
members store absolute spans, so an edit that moves an `impl` reruns its heads, but their answers
hash without those spans and their dependers are verified. The units that rerun on a trivia edit
are those heads and MIR lowerings, whose `module:line:column` site labels move with the lines.
A call through a type or a receiver reads the owner's member of its own name (the
`InherentMember` family, a projection of the owner's whole member list), so adding or deleting a
method reruns only the member list and the projections of names that changed.

A revisable store keeps each module's declaration sweep and the escape check of the package's
concrete bodies as units of the `ModuleCheck` family. They are no providers: `checkDeclarations`
and `checkModule` run them and record the root demands and source reads they make, so a recheck
verifies an unaffected module's sweep instead of walking its roots again, and reuses the escape
check while every MIR answer it read is current. The escape check is one whole-program walk, so
an edit that changes any MIR answer it reached (a trivia edit moves site labels) runs it again,
and it is most of what a recheck costs.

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

It copies the workspace (`--workspace`, the current directory by default) and its standard
library into `--work` (`/tmp/silk-edit-benchmark`, removed first), so the checkout is never
edited, and runs every command with `SILK_CACHE_MODE=workspace`. `--packages` picks from
`silk-compiler`, `silk-tool` and `the-conductor` (`--workspace examples/the-conductor --stdlib
stdlib`), `--commands` from `build`, `check` and `test`, `--only` the edits, and `--later` how
many edits follow the first (3). Each sample is one line of
`<work>/samples.jsonl` and each run's output is in `<work>/logs`. The places it edits are listed
in `ci/src/bench/EditSite.silk`; the task stops when a file no longer holds its line exactly once,
and the place must move then. The whole matrix takes about 50 minutes on a 4-core machine, most of
it in `silk test` on the compiler.

### Language server replay

On Linux and macOS, `bench lsp` opens the compiler sources over framed JSON-RPC, applies
in-memory edits and saves each response in a numbered round directory. Keep the fixture at the
same absolute path for every compiler. URIs appear in responses. Pass a new output directory
for each run so each server starts with a fresh cache.

```sh
silk task --manifest-path ci/silk.toml --stdlib stdlib bench lsp \
  --compiler /tmp/baseline-silkc --workspace /tmp/silk-fixture \
  --scenario features --rounds 3 --output /tmp/lsp-before
silk task --manifest-path ci/silk.toml --stdlib stdlib bench lsp \
  --compiler /tmp/candidate-silkc --workspace /tmp/silk-fixture --scenario features \
  --rounds 3 --output /tmp/lsp-after --before /tmp/lsp-before/1
```

`cold` measures open-to-outline. `warm` first runs the selected compiler's CLI check in
the round's cache, then measures open-to-hover and receipt of current-version diagnostics.
`features` exercises edits and queries against `BodyDriver.silk`, `Workspace.silk` and a
second package. Its field rename captures the server's explicit refusal when it cannot cover
every use. `burst` waits for the final version of nine queued edits. `settled` warms the cache and polls the
server's `silk/statistics` busy view before measuring diagnostics and idle requests. It
requires a compiler with that view. `soak` records 200 edit-to-outline latencies over ten
minutes and writes resident memory samples to `rss.csv`.

Each run prints p50 and p95 wall time in microseconds. `peak-rss-kib` holds the server's
process high-water mark where supported. `--before` compares parsed JSON, including result
order, errors, versions and request IDs. For internal timings build a compiler with LSP
tracing and pass `--trace-server`. Each round writes `trace.jsonl` with nested spans and
process resident-set samples. Use a separate untraced run for latency comparisons.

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

`--seed` names one sequence of edits, so a failure can be run again. `--only` picks the edits
from `comment`, `blank`, `literal`, `swap`, `rename`, `call`, `uncall` and `duplicate`;
`--edit-stdlib` edits the standard library copy too, and `--keep-going` continues past a round
whose builds disagree. Such a round is saved in `<work>/failures/round-<n>` with every round's
edits up to it, both builds' status, executable digest and output, and the edited sources.

## Check roots

The language server checks one module or one declaration at a time, through
`Semantic.checkModule` and `Semantic.checkDeclaration`, so an edit refreshes only the
entries it reaches. `silk check --roots` checks the package as usual, then checks each of
its modules again through `checkModule` (plus `Semantic.checkForeignConflicts`) and
compares the two by module, code and span. It writes one
`silk-check-roots only=package|roots <module> <code> <start>-<end>` line per rejection
only one side reached, then `silk-check-roots modules=<count> rejections=<count>
differences=<count>`, and fails the check when they differ. The `ci` task `corpus check-roots`
runs it on every corpus program, each as its own package.

`SILK_VERIFY_MIR=1` enables the mechanical MIR checks used by CI. Use it when reproducing
selfhost compilation failures: it checks compiler-placed drops before MIR compaction, independently
of source borrow checking. Lifetime facts follow only feasible edges for literal or known Boolean
conditions; unknown conditions retain both paths.

`SILK_SSA_SKIP=<pass>[,<pass>...][@<symbol text>]` leaves named passes out of a direct-backend
build (`--backend direct`), to find the pass behind a miscompile: rebuild with one pass skipped at
a time and see which one makes the program behave. The passes are those of
`SsaPipeline.prepare` (`copies`, `wide-copies`, `promote`, `pack`, `cfg`, `thread`, `forward`,
`gvn`, `dce`, `idioms`, `unroll`, `licm`, `share-indices`, `factor`, `scale`, `packed-bytes`,
`scalarize`, `pair`, `rotate`, `pack-stores`), the wasm emitter's expression trees (`trees`), and
the MIR inliner's speed budgets for calls in loops (`loop-inline`) and elsewhere (`wide-inline`).
`speed` names every step a speed build runs and a size build does not (`wide-copies`, `unroll`,
`licm`, `pair`, `loop-inline`, `wide-inline`), so `SILK_SSA_SKIP=speed` makes a speed build
optimize as `--optimization size` does; start a bisection there. `dce` is only the dead code
elimination of the scalar rounds; the cleanup a pass runs after itself goes with that pass. An
`@` suffix limits the set to the functions whose symbol contains the text after it, except
`loop-inline` and `wide-inline`, which apply to the whole build. A name that is no pass fails the
build with the list of names; an LLVM build checks the names and ignores the set.

A non-empty set is part of the semantic cache image's name, the reuse key of `silk build`, and
the key of a project's compile steps, so a build with another set never reuses output built
without it, and a build without the variable keeps its usual caches. Verification does not
rerun on code a build adopts from its cache, so pair the switch with `SILK_VERIFY_MIR=1` and a
fresh `--cache-dir` when the verifier's report matters; the report names the pass that broke the
function.

## Wasm corpus and benchmark

[`scripts/WasmCorpus.ts`](scripts/WasmCorpus.ts) builds `corpus/native` programs for
`wasm32-wasip1` and runs them under `node:wasi` or Wasmtime, in one of three modes: `corpus`,
`bench` and `profile`. It is a developer tool for work on the direct wasm backend: no CI workflow
runs it. It uses the checkout's `stdlib` unless `--stdlib` names
another, builds at most `--jobs` programs at once (default 2), and writes its results as JSON with
`--json <file>`.

The `corpus` mode builds every program, or only the `--only a,b` programs, with one
`--backend` (`direct` or `llvm`, default `direct`) and `--optimization` (`none`, `speed` or `size`,
default `speed`). It checks each run's exit status, trap, stdout and stderr against the program's
expected outcome, and prints one line per program: `PASS`, `FAIL` (wrong outcome), `BUILD` (the
build failed) or `SKIP` (C units, components, dynamic libraries or a program the compiler must
reject, which cannot run this way). It runs with V8's optimizing tier.
Many programs fail on wasm for reasons the backend does not cause, such as file system access, so
compare with an earlier run instead: with `--baseline <earlier corpus json>` it lists every program
that passed then and does not now, and exits 1 if there is one.

```sh
node compiler/scripts/WasmCorpus.ts corpus --compiler <silkc> --json before.json
node compiler/scripts/WasmCorpus.ts corpus --compiler <new silkc> --baseline before.json
```

The `bench` mode builds each program in
[`scripts/wasm-benchmark-track.json`](scripts/wasm-benchmark-track.json) with LLVM and with the
direct backend, at `speed` and at `size`, and times all four builds in each engine `--engines`
names:

- `v8-optimizing`: V8 compiles every function with TurboFan before the first run, and nothing
  runs in Liftoff.
- `v8-baseline`: V8 compiles every function with Liftoff before the first run, and nothing tiers
  up.
- `v8-tiering`: V8's default, which compiles a function with Liftoff when it is first called and
  recompiles the hot ones with TurboFan.
- `wasmtime`: the Wasmtime binary `--wasmtime <path>` names. Each module is compiled once with
  `wasmtime compile`, and each run is a new process of the precompiled code, timed less the median
  time of a process that runs an empty command.

The default is the three V8 engines, and Wasmtime as well when `--wasmtime` is given. A V8 engine
compiles a module once in one Node process, makes a new instance for each run, and times `_start`
alone. Each build runs once, then again until at least two more runs have taken at least 200 ms
together; the first run and the median of the later ones are reported apart, as first run and
steady state. Wasmtime has only a steady state, since each of its runs starts afresh. Every run of
every build in every engine must have the program's expected outcome and agree with the others.

The whole benchmark repeats `--passes` times (default 2). A pass times the LLVM and direct builds
of one optimization one right after the other in each engine, so a program's direct/LLVM time
ratio is taken within each pass and then averaged geometrically over the passes; ratios of times
from different passes would mostly measure the machine. A program counts in an engine only if its
LLVM build takes more than 2 ms in every pass. The output starts with a summary: per engine and
phase, the geometric mean of the programs' ratios, the least and greatest mean of a single pass,
and how far ratios and times of the same thing differ between passes, typically and at worst.
That spread is the noise floor of the machine: a change smaller than it is not a result. Then come
each engine's steady-state times, and module sizes and function counts.

Times vary from machine to machine and run to run, but the number of wasm instructions a run
executes does not. The benchmark also rewrites each module into a copy that counts what it
executes, runs that copy once in the first pass, and reports the exact count, in all and for
classes such as `call`, `local.get`, loads and stores. `block`, `loop`, `else`, `end` and `nop` are not counted.

With `--baseline <earlier bench json>` it also prints, per engine both runs timed, each program's
steady-state ratio before and after, marked `~` when a pass of one run had a ratio within the
other's passes, which leaves the change within the noise. Then it prints the exact change in each
build's executed instructions and each direct build's module size. Keep benchmark JSON outside the
repository. The benchmark exits 1 if a program could not be measured.

```sh
node compiler/scripts/WasmCorpus.ts bench --compiler <silkc> --wasmtime "$(command -v wasmtime)" --json base.json
node compiler/scripts/WasmCorpus.ts bench --compiler <new silkc> --only regex,json-value \
  --engines v8-optimizing --passes 1 --baseline base.json
```

The `profile` mode shows where the time of tracked programs goes, every program or the
`--only a,b` programs, built with both backends at one `--optimization` (`speed` or `size`,
default `speed`). It runs each build in one V8 `--engine` under V8's sampling profiler for at
least a second after the first run. The default engine is `v8-baseline`, since TurboFan inlines
calls and then charges a callee's time to its caller. Per program it prints the two builds side by
side: run time, module size, functions, parameters per function, and each class of instruction as
the module contains it and as a run executes it. Then, per build, the `--top` functions (default
12) by self time or by executed instructions, with their calls, and the time spent outside the
module, in WASI calls and the engine. Neither backend writes a `name` section in a build without
debug information, so functions show as `#<index>`, and the two builds' functions cannot be paired
by name.

```sh
node compiler/scripts/WasmCorpus.ts profile --compiler <silkc> --only regex --top 8
```

The tool needs Node 24.15 or newer; Wasmtime is needed only for the `wasmtime` engine.

## Toolchains

The compiler, `silkc` in a release, knows nothing about Silk versions: it runs itself. The
[silk tool](../tool) chooses and installs versions and forwards each command to the selected
compiler with `SILK_TOOLCHAIN` and `SILK_HOME` set.

## Build cache

By default, compiled objects, native C/C++ objects, semantic caches, step caches, and glibc link
stubs live in a shared system cache at `$SILK_HOME/cache/v1` (`~/.silk/cache/v1`, or
`%LOCALAPPDATA%\silk\cache\v1` on Windows when `SILK_HOME` is unset). Distinct workspaces and
git worktrees share content-addressed artifacts while keeping per-project semantic scopes isolated
by canonical workspace root and package name. Final build products remain in each workspace's
`build/` directory.

The previous per-workspace layout under `build/` remains available as an option. Precedence is
command-line flags, then environment variables, then `$SILK_HOME/settings.toml`, then the default:

```sh
silk build --cache-mode workspace          # keep caches inside build/ for this command
SILK_CACHE_MODE=workspace silk build       # per-workspace cache via environment
silk build --cache-dir /path/to/cache      # custom shared cache root (stores under <dir>/v1)
SILK_CACHE_DIR=/path/to/cache silk build   # custom shared cache root via environment
```

Default settings live in `$SILK_HOME/settings.toml`:

```toml
[cache]
mode = "shared"        # "shared" (default) or "workspace"
# dir = "/path/to/cache"
max-size = "10G"       # or SILK_CACHE_MAX_SIZE
max-age-days = 30      # or SILK_CACHE_MAX_AGE_DAYS
kept-compilers = 5
```

Inspect and manage the shared cache with `silk cache`:

```sh
silk cache path                          # print the active cache root, or "workspace"
silk cache info                          # print disk usage by category and active limits
silk cache prune                         # enforce size, age, and compiler-version limits now
silk cache prune --max-size 2G --max-age-days 7
silk cache clean                         # remove all entries in the shared cache
```

`silk clean` removes the current project's `build/` directory and its shared semantic scopes
without discarding objects or scopes belonging to other workspaces. Pass `silk clean --cache` to
also clear the shared system cache. Automatic garbage collection runs at most once every 24 hours
and never evicts files touched within the last hour.

### Immutable package caches and external dependency checking

External dependencies (git checkouts, fetched archives, and transitive paths inside them, marked
`external = true` in `silk.build.request::Package`) follow two rules matching the standard library:

- **Uniform warning capping**: all warnings (`MOD0007`, `SEM0254`, `SEM0255`, `SEM0273`, `SEM0274`,
  and future warnings) are suppressed on external dependency and stdlib modules in both CLI and LSP
  output. `hir.Usage` is skipped on those modules when populating `ImportSummaries` (`FORMAT 7`),
  and cached entries upgrade in place without downgrading if a file is later checked as a local
  module.
- **Lazy checking and immutable package caches**: `silk check` and `silk build` sweep owned modules
  (root package and local path dependencies / overrides) eagerly and check external dependency
  bodies only on demand when reachable, while preserving `param` schema registration, `FFI-010`
  export rooting, `FFI-005` foreign claim checking, active `impl` coherence (memoized under
  `Family.ModuleCheck` `name = 9`, `CacheImage.FORMAT 20`), and root-invariant escape boundaries
  (`BuildRecord.FORMAT 17`).

In shared cache mode, immutable external dependencies publish reusable semantic packs under
`<cache>/packages/<pkgKey>/` (with per-package `FinalProfile` projection, `observing`-partitioned
`PackageDefinitionIndex`, atomic merge-on-publish, and strict 5-level advisory lock ordering).
Tiered GC (`CacheGc`) protects immutable `packages/` behind a dedicated 30-day / 4 GiB tier,
skips locked entries via `tryLockShared`, and removes stale `.tmp.*` files only after 24 hours.

### Cache verification oracle (`SILK_CACHE_VERIFY=1`)

Set `SILK_CACHE_VERIFY=1` to run the compiler's determinism and soundness oracle over an existing
cache. In verify mode every cache skip gate (project reuse, `ImportSummaries`, semantic scope and
package caches, codegen object caches, and direct Mach-O incremental linking) performs a read-only
check of what the cache would have reused, executes a fresh computation from scratch, and compares
the two. Any corrupt cache file (distinguished explicitly from `Absent` and benign `Stale`),
digest mismatch, or tampered on-disk Mach-O code page (checked via full-file 4 KiB
`CodeDirectory` verification) prints `silk: cache-verify mismatch [...]` on stderr and exits
non-zero without overwriting the offending cache entry.

### Direct Mach-O incremental patching (`SILKMCH4`)

On `aarch64-apple-darwin` (and cross-compiling to it), the direct Mach-O linker maintains a
two-section `<output>.machostate` (`SILKMCH4`) sidecar with independent SHA-256 checksums for its
compact Header and Body. Unchanged rebuilds take a Header-only `Skipped` fast path without decoding
the Body or re-running `MachOResolve.prepare`, guarded by a `NativeManifest` of resolved file
digests and negative `-L`/`-F` search probes. Dirty Silk edits patch code, data, fixed-width
`__DWARF` entries, and affected 4 KiB `CodeDirectory` hash slots in place (or into bounded
headroom with headroom-covering compact unwind records for mixed native links) after verifying the
on-disk bytes of every dirty page against its existing `CodeDirectory` slot.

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
threads used (`cpu`, in percent) are counters. `build`, `check`, `test`, `run`, `debug`, `hash`
and `task` take it. Every process of one command writes to the same file under one trace: the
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
cannot. The language server has no such option.

What a trace holds, from the outside in:

| Span | The work |
| --- | --- |
| `silkc` | The process, with its `command` |
| `project.select`, `compiler.stamp`, `target` | Finding the packages, the compiler's identity, one package's artifact |
| `unit.build`, `unit.check`, `unit.test` | One compilation, with its `output`, `target` and `optimization` |
| `load` | `load.sources`, then one `load.wave` per level of imports: `load.read`, `load.parse` and `load.imports` |
| `parse.share` | One share of a wave's files, or of the files parsed ahead, with its `files`, on the thread that parsed it. The load keeps one thread per processor but one for all its waves, and parses a wave's untaken shares itself, so each parsing thread is one track. Under the span that was current when the share was queued |
| `parse.file` | One file, with its `module` (as `package:path`) and `bytes`: `lex`, `parse`, `hir.lower`. Under a `parse.share`, under `load.parse` for a wave of one file, or where a query first read a file no load parsed |
| `cache` | Reading the semantic cache of the last build |
| `semantic` | `check` and `codegen`, with the process's `memory.peak_bytes` at their end |
| `check` | `check.runtime`, one `check.module` per module (`check.sweep` when its declarations are swept rather than verified), `check.escapes` |
| `codegen` | `codegen.erasures`, `codegen.walk` (a build may walk more than once: `discovering`, `observing`), `codegen.replay` and `codegen.rewalk` of a build record, `codegen.assemble` |
| `check.imports`, `check.syntax` | What the build checks after the walk |
| `cache.packs`, `cache.save`, `cache.write` | Keeping the build for the next one; a build writes in `cache.save`; after `silk check`, `cache.write` runs in a copy of the process |
| `link` | `link.prepare`, `objects` (`units` in the program, `compiled` of them now), `optimize` |
| `object` | One codegen unit on a compiling thread, with its `package`: `bitcode.encode` and the Clang `process` |
| `process` | One program the compiler ran, with its `program` |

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
span opened for every query or body must be a `Tracing.detail` span. Work in a loop that ends
many spans calls `Tracing.pump()` so the recorder is written before it fills, and a process calls
`Tracing.flush()` before it copies itself.
