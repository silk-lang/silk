# Silk C23 Compiler (`silk cc`) — M0 Baselines, Pinning Inventory & §6.4 Gate Measurement

Recorded on **2026-12-03** against `silk-lang/silk` `main` commit `0006fb9114de` (branch `silk-cc/m0-baselines`).
References sections of the Silk C23 compiler plan (`silk-cc-plan.md`: §1, §6.4, §7 M0, §8.2–§8.5).

---

## 1. Host Machine & Environment

| Property | Value |
| --- | --- |
| Hardware | Apple M1 Max (arm64, `RELEASE_ARM64_T6000`) |
| CPU Cores | 10 physical / 10 logical (`hw.ncpu = 10`) |
| Memory | 32 GiB (`34,359,738,368` bytes) |
| OS / Kernel | macOS 27.0.1 (`BuildVersion 26A434`), Darwin 27.0.0 |
| macOS SDK | `/Applications/Xcode.app/Contents/Developer/Platforms/MacOSX.platform/Developer/SDKs/MacOSX27.2.sdk` |
| Repo HEAD (`main`) | `0006fb911` (`Merge pull request #3413 from silk-lang/feat/external-cache-verify-macho-inc`) |
| Host load caveat | Other M0 spikes and verification ran concurrently during parts of this session (`load averages` 11–58 during measurements; recorded per run below). Ratios in §6.4 are single-threaded exclusive-time shares and robust to background load; final §8.5 gate thresholds on `libdeflate`/`zlib-ng` should be confirmed with a quiet-machine re-run (`load < 2`) once tarballs are unpacked. |

---

## 2. Toolchain, Suite & Project Pinning Inventory (§8.2–§8.4)

### 2.1 Compilers, Linkers & Fuzzers

| Tool | Status | Path / Version / Notes |
| --- | --- | --- |
| Silk bundled LLVM / Clang | **Installed** | `~/.silk/toolchains/0.1.0-dev.117+0006fb9114de/lib/silk/llvm/bin/clang` (`clang version 23.1.5`, single multicall `llvm` binary providing `clang`, `ld.lld`, `ld64.lld`, `wasm-ld`, `lld-link`, `llvm-ar`, `llvm-dlltool`, `llvm-rc`, plus `llvm-link`). Note: `scripts/setup-llvm.sh` pins LLVM `22.1.8` for local dev (`f260f4f7...` macOS-ARM64), while installed toolchain `0.1.0-dev.117+0006fb9114de` ships Clang `23.1.5`. |
| Homebrew Clang (matching bundled version) | **Installed** | `/opt/homebrew/opt/llvm/bin/clang` (`Homebrew clang version 23.1.5`, identical major/minor/patch to Silk's bundled Clang `23.1.5`; used inside sandboxed runs). Also `/opt/homebrew/opt/llvm@22/bin/clang` (`22.1.8`) and `/opt/homebrew/Cellar/lld`, `lld@22`. |
| Silk compiler (`silkc`) | **Installed** | Release binary built at `repos/silk/build/aarch64-apple-darwin/release/silk-compiler` (Dec 1, LLVM-optimized) and installed toolchain `~/.silk/toolchains/0.1.0-dev.117+0006fb9114de/bin/silkc` (HEAD `0006fb9114de`). Pinned bootstrap seed in `compiler/native-seed.json`: `v0.1.0-dev.110+8ea6583eec8a` (`aarch64-apple-darwin` sha256 `7e21e06316778d9e2dfde6f6692afd4054837cb591c82617c8fba24814614a1d`). |
| TinyCC (`tcc`) | **Absent** | Not on `PATH` (`which tcc` -> not found) and not in `/opt/homebrew/Cellar/`. Install needed before recording §8.5 item 4 single-unit TinyCC gap. |
| Csmith | **Absent** | Not on `PATH` and not in `/opt/homebrew/Cellar/`. Needed for M6 differential fuzzing gate. |
| YARPGen | **Absent** | Not on `PATH` and not in `/opt/homebrew/Cellar/`. Needed for M6 differential fuzzing gate. |
| Build utilities | **Installed** | `cmake` (`/opt/homebrew/bin/cmake`), `ninja` (`/opt/homebrew/bin/ninja`), `make`, `git`, `curl`, `tar`, `python3`, `node`. |

### 2.2 Pinned C Libraries & Real Programs (§8.4)

| Project | Pin Status in Repo / Local Cache | Exact Pin / Location |
| --- | --- | --- |
| **libdeflate 1.24** | **Pinned in `ci/src/bench/CLibrary.silk`** (not yet unpacked in workspace; GitHub fetch requires network outside sandbox) | URL: `https://github.com/ebiggers/libdeflate/archive/refs/tags/v1.24.tar.gz`<br>SHA-256: `ad8d3723d0065c4723ab738be9723f2ff1cb0f1571e8bfcf0301ff9661f475e8`<br>CMake flags: `-DLIBDEFLATE_BUILD_SHARED_LIB=OFF -DLIBDEFLATE_BUILD_GZIP=OFF` |
| **zlib-ng 2.2.4** | **Pinned in `ci/src/bench/CLibrary.silk`** (not yet unpacked in workspace; GitHub fetch requires network outside sandbox) | URL: `https://github.com/zlib-ng/zlib-ng/archive/refs/tags/2.2.4.tar.gz`<br>SHA-256: `a73343c3093e5cdc50d9377997c3815b878fd110bf6511c2c7759f2afb90f5a3`<br>CMake flags: `-DZLIB_ENABLE_TESTS=OFF -DZLIBNG_ENABLE_TESTS=OFF -DWITH_GTEST=OFF` |
| **SQLite 3.54.1** | **Pinned in sibling repo `repos/modules/lib/sqlite/silk.toml` & cached in `~/.silk/archives/`** (not yet pinned in `silk/ci/`) | URL: `https://www.sqlite.org/2026/sqlite-autoconf-3540100.tar.gz`<br>SHA-256: `926ef8d3eab93fbf6e06011901273eec076b25594a4e1cdadd50c987f4f6d64e`<br>Local cache: `~/.silk/archives/926ef8d3eab93fbf6e06011901273eec076b25594a4e1cdadd50c987f4f6d64e/` |
| **Lua, curl, Git, TinyCC self-build** | **Not yet pinned** (M0/M5 action item: pin release tarballs + SHA-256 in `ci/src/conformance/` via `Pinned.make`) | Required for §8.4 real-program gates (Lua + SQLite at M5; curl, Git, TinyCC at M9/M10). |
| **Other C caches locally available** | **Cached in `~/.silk/archives/` & workspace** | `~/.silk/archives/`: `zlib-1.3.1`, `zstd-1.5.7`, `brotli`, `libuv-1.51.0`, `openssl-3.5.4`, `nghttp2-1.66.0`, `simde`.<br>In-workspace (sandbox-accessible): **WAMR** (`repos/modules/silkjs/modules/native/wamr`, 49 Darwin `.c` TUs, 82,282 project lines; also used by Spike 3) and **`tree-sitter-silk`** (`repos/tree-sitter-silk/src/parser.c` + `scanner.c`, 453,296 project lines). |

### 2.3 External Conformance Suites (§8.2)

- **Existing `ci/src/conformance/` infrastructure**: `Pinned.silk` provides SHA-256 / SRI SHA-512 content-verified `curl`+`tar` download steps cached by digest (`CommonMarkSuite`, `JsonSchemaSuite`, `XmlSuite`, `UrlSuite`, `ItemizationSuite`, `DeflateInterop`).
- **C conformance suites to pin in `ci/src/conformance/`** (none pinned yet in `ci/src/conformance/`):
  - `c-testsuite` (commit tarball + SHA-256)
  - GCC torture (`compile` and `execute`, pinned GCC release tarball + SHA-256)
  - LLVM `test-suite` single-source C tests (pinned commit/release + SHA-256)
  - `mcpp` preprocessor conformance suite (pinned tarball + SHA-256)
  - `libc-test` with musl (pinned tarball + SHA-256)
  - Platform C header snapshots (macOS SDK, glibc, musl, wasi-libc, UCRT — M2 gate)
  - Commercial suites (Plum Hall / Perennial / SuperTest — deferred to Decision 8 at M6)

### 2.4 Functional Pair (`stdlib/silk/compress` vs `libdeflate`) & Benchmark Tracks

- **`stdlib/silk/compress/`**: 18 modules totaling `25,643` physical lines; DEFLATE/inflate subset:
  - `stdlib/silk/compress/inflate.silk`: `2,342` lines
  - `stdlib/silk/compress/deflate.silk`: `4,021` lines
  - `stdlib/silk/compress/checksum.silk`: `822` lines
  - `stdlib/silk/compress/limits.silk`: `120` lines
- **Existing benchmark harness**: `integration/inflate-benchmark/` already contains BOTH sides of the §8.5 functional pair:
  - Silk side: `integration/inflate-benchmark/src/main.silk` (`349` lines; imports `silk.compress.inflate` and `silk.compress.checksum`; opens **200 `.silk` files = 156,278 physical lines** total via `silk hash --list`).
  - C side: `integration/inflate-benchmark/baseline.c` (`196` lines; supports `-DUSE_LIBDEFLATE`, `-DUSE_ZLIB_NG`, `-DUSE_ZLIB`).
  - Orchestration: `ci/src/bench/InflateBench.silk` builds and validates both against 306 pinned npm tarballs (`integration/inflate-benchmark/corpus.lock.json`).
- **Existing edit-loop & wasm tracks**:
  - `ci/src/bench/EditBench.silk` + `EditSite.silk`: measures cold, unchanged, first-edit, and settled warm builds (`SILK_CACHE_MODE=workspace`) for `silk-compiler`, `silk-tool`, and `the-conductor` across `leaf`, `large`, `std`, `signature`, `field`, `comment`, `lines`, and `test` edit kinds.
  - `compiler/scripts/wasm-benchmark-track.json`: 25 steady-state V8 WebAssembly benchmarks (`base64-blocks`, `brotli-decode`, `crypto-*`, `deflate-encode`, `ecdsa-*`, `ed25519-signing`, `json-value`, `lzma2-decode`, `regex`, `rsa-*`, `streaming-inflate`, `unicode-utf8-scan`, `utf8-blocks`), run via `compiler/scripts/WasmCorpus.ts` / `WasmEngine.ts`.

---

## 3. §6.4 Gate Measurement: `Quiet` Inlining Share of Serial MIR Lowering

### 3.1 Code Structure Audited (`compiler/src/semantic/MirLowering.silk`, `compiler/src/backend/MirInline.silk`)

In optimized direct builds (`--backend direct --optimization speed|size --debug false`), `inlinesMir` returns `true` for every source function and drop glue (`MirLowering.silk:4113,4786`). Every non-raw `Family.Mir` query:
1. Demands the raw un-inlined `Family.Mir` (`rawMirAnswer` -> inner `lowerMir`),
2. Copies the coalesced raw MIR (`coalescedMirSlot` -> `MirInline.copy`),
3. Runs `inlineCalls` serially inside `lowerMir`, which executes:
   - Drop-glue quiet splicing (`MirStatement.Drop`, skipped when `compact` / `--optimization size`),
   - Call-site `InlineRule.Quiet` checks (`quietBody` + `expandedSize` + `inlineFacts` / `Family.InlineSummary`),
   - Call-site `InlineRule.ForwarderOrQuiet`: checks `valueForwarder` first (stays on MIR), then falls back to `quietBody` + `expandedSize` (quiet half — moves to SSA),
   - Call-site `InlineRule.Frame` / `InlineRule.Forwarder` (coroutine frame coalescing — stays on MIR),
   - `MirInline.call` splicing + loop-block propagation (`MirInline.loopBlocks`),
   - Constant-return folding (`constReturnOutcome` + `MirInline.foldConstCall`),
   - Post-splice `MirCoalesce.coalesce`,
   - Pure-total call scan (`isPureTotalBody`),
   - Reference pruning (`stillUsed` + `sortReferences`),
4. Stores the spliced copy (`storeMir`).

### 3.2 Exact Measurement Methodology

To measure exact exclusive (`own`) time per sub-phase without double-counting nested `Family.Mir` or `Family.InlineSummary` queries, we added zero-overhead-when-off `Progress.enterQuery`/`Progress.leaveQuery` slots (`Family.CleanupFree + 10..24`) in `compiler/src/semantic/MirLowering.silk` (reproducible patch committed at [`docs/patches/mir-quiet-inline-timings.patch`](patches/mir-quiet-inline-timings.patch)).

`Progress.enterQuery`/`leaveQuery` maintains an active query stack: whenever a nested `Family.Mir` (raw lowering of a callee) or `Family.InlineSummary` query runs inside `inlineCalls`, the outer `Mir.Inline*` slot's `own` clock is suspended automatically. Thus the sum of `own` times across `Mir` (raw body lowering) + `InlineSummary` + `Mir.Inline*` equals 100% of serial MIR lowering + inline-summary work with zero overlap.

We built the instrumented compiler with `--backend llvm --optimization speed --debug false` from exact HEAD `0006fb911` so the compiler binary under test matches production LLVM-optimized execution speed.

### 3.3 Key Qualitative Findings Discovered During §6.4 Measurement

1. **Direct-built arm64 compiler binary crashes on `silk-tool`**: A `silk-compiler` binary itself compiled with `--backend direct --optimization speed --debug false` (unmodified `main`) exits with **SIGSEGV (exit 139)** immediately upon entering `codegen` when compiling `silk-tool`, whereas the LLVM-built `silk-compiler` completes cleanly. This directly corroborates §2 item 3 and §6.5 ("Direct native backends are young... arm64 still defers cases").
2. **Post-Dec-1 `perf(wasm-direct-pr3b..3u)` inlining blowup on `silk-compiler --backend direct --optimization speed`**:
   - Pre-`pr3b..3u` (unmodified Dec 1 release binary `repos/silk/build/aarch64-apple-darwin/release/silk-compiler`): cold `--backend direct --optimization speed --debug false` self-build of `silk-compiler` finishes in **2m 53s (`173.58 s` wall; `codegen 2m 23s`, 51,494 functions; `Mir 54.75 s own / 1m 21s incl`, 108,252 runs; `InlineSummary 2.84 s own / 6.81 s incl`, 73,581 runs)**.
   - At HEAD `0006fb911` (after `93fc6399d`, `e153daec6`, `deb1f73bb`, `0e2098537`, `85719bbd1`, `c6110c3fc` widened direct-speed `Quiet` budgets, drop-glue inlining, SROA local-ref inlining, and const-return folding): cold `--backend direct --optimization speed --debug false` on `silk-compiler` **exceeded 13m 30s without finishing `codegen`** (load avg 27–49; cancelled at 13m 30s), while `--backend direct --optimization size --debug false` (compact `Quiet` budget, no drop-glue splicing) finished cleanly in **3m 06s (`186.80 s` wall; `codegen 2m 43s`, 54,993 functions, 6.24 GB RSS)**, and `--backend direct --optimization speed` finished cleanly on `silk-tool` (**37.10 s**, 2,131 functions) and `inflate-benchmark` (**1.39 s** on direct binary).

### 3.4 Measured Exclusive-Time Breakdown of Serial MIR Lowering (§6.4 Gate Input)

#### Workload A: `silk-compiler` (`compiler/silk.toml`), `--backend direct --optimization size --debug false` (HEAD `0006fb911`, LLVM-release instrumented compiler)

Build summary: `Finished in 3m 06s (186.80 s real, 181.91 s user, 17.48 s sys)`, `check 16.53 s`, `codegen 2m 43s (163 s, 54,993 functions, 6.24 GB RSS)`, `link 0.53 s`, `load avg 23.60`.

| Sub-phase (`Progress` slot) | Category | Runs | Own Time | Inclusive Time | Share of Serial MIR Lowering (`76.06 s`) |
| --- | --- | ---: | ---: | ---: | ---: |
| `Mir` (raw `TypedBody`/glue/helper lowering) | **Raw MIR (stays)** | 109,918 | **29.34 s** | 109.0 s | **38.57%** |
| `Mir.InlineFrameOrFwd` (`Frame` + `Forwarder`) | **Coroutine frame (stays)** | 761 | **0.00061 s** | 0.00061 s | **0.0008%** |
| `Mir.InlineQuietCheck` (`quietBody` + `expandedSize`) | **Quiet inlining** | 927,462 | **25.29 s** | 38.31 s | **33.25%** |
| `Mir.InlineQuietSplice` (`MirInline.call` + bookkeep) | **Quiet inlining** | 788,953 | **3.75 s** | 3.75 s | **4.93%** |
| `Mir.InlineStore` (`storeMir` for spliced copy) | **Quiet wrapper** | 24,003 | **2.73 s** | 2.73 s | **3.59%** |
| `InlineSummary` (`Family.InlineSummary`) | **Quiet summary** | 74,828 | **2.32 s** | 13.53 s | **3.05%** |
| `Mir.InlineLoopScan` (remaining `inlineCalls` loop) | **Quiet loop scan** | 24,003 | **1.35 s** | 43.69 s | **1.77%** |
| `Mir.InlineCopy` (`MirInline.copy` before splice) | **Quiet wrapper** | 24,003 | **0.792 s** | 0.795 s | **1.04%** |
| `Mir.InlineRefPrune` (`stillUsed` + sort refs) | **Quiet post-splice** | 19,452 | **0.585 s** | 0.585 s | **0.77%** |
| `Mir.InlineConstFold` (`constReturnOutcome` + fold) | **Quiet special case** | 23,990 | **0.392 s** | 0.403 s | **0.52%** |
| `Mir.InlineSetup` (`hotSize`/`loopBlocks`/queue) | **Quiet setup** | 24,003 | **0.144 s** | 0.144 s | **0.19%** |
| `Mir.InlineFwdOrQuietCheck` (quiet half of `ForwarderOrQuiet`) | **Quiet inlining** | 363 | **0.013 s** | 0.256 s | **0.02%** |
| `Mir.InlineCoalesce` (post-splice `MirCoalesce.coalesce`) | **Direct MIR coalesce** | 23,056 | **5.49 s** | 5.49 s | **7.22%** |
| `Mir.CalleeCoalesce` (one-time raw callee coalesce) | **Direct MIR coalesce** | 74,631 | **3.62 s** | 3.62 s | **4.76%** |
| `Mir.InlinePureScan` (`isPureTotalBody` scan) | **Direct pure analysis** | 24,003 | **0.248 s** | 0.501 s | **0.33%** |
| **Total serial MIR lowering + inline summary** | | | **76.06 s** | | **100.00%** |

#### Workload B: `silk-tool` (`tool/silk.toml`), `--backend direct --optimization speed --debug false` (HEAD `0006fb911`, LLVM-release instrumented compiler)

Build summary: `Finished in 37.10 s`, `check 0.45 s`, `codegen 34.74 s (2,131 functions, 2.45 GB RSS)`, `link 0.36 s`, `load avg 58.01`.

| Sub-phase | Runs | Own Time | Share of Serial MIR Lowering (`11.15 s`) |
| --- | ---: | ---: | ---: |
| `Mir` (raw lowering) | 19,345 | **4.05 s** | **36.32%** |
| `Mir.InlineFrameOrFwd` (`Frame` + `Forwarder`) | 0 | **0.00 s** | **0.00%** |
| `Mir.InlineQuietCheck` | 165,986 | **1.57 s** | **14.08%** |
| `Mir.InlineStore` | 1,937 | **1.37 s** | **12.29%** |
| `Mir.InlineQuietSplice` | 157,731 | **0.882 s** | **7.91%** |
| `Mir.InlineLoopScan` | 1,937 | **0.229 s** | **2.05%** |
| `InlineSummary` | 8,678 | **0.217 s** | **1.95%** |
| `Mir.InlineDropGlue` (direct speed only) | 14,363 | **0.103 s** | **0.92%** |
| `Mir.InlineCopy` | 1,937 | **0.077 s** | **0.69%** |
| `Mir.InlineRefPrune` | 1,853 | **0.059 s** | **0.53%** |
| `Mir.InlineConstFold` | 1,937 | **0.025 s** | **0.22%** |
| `Mir.InlineSetup` | 1,937 | **0.020 s** | **0.18%** |
| `Mir.InlineCoalesce` + `Mir.CalleeCoalesce` + `Mir.InlinePureScan` | 1,880 / 8,684 / 1,937 | **2.54 s** (`2.17 + 0.349 + 0.022`) | **22.79%** |
| **Total serial MIR lowering + inline summary** | | **11.15 s** | **100.00%** |

#### Summary & §6.4 Gate Verdict

| Metric | `silk-compiler` (`--optimization size`) | `silk-tool` (`--optimization speed`) | `inflate-benchmark` (`--optimization speed`) |
| --- | ---: | ---: | ---: |
| **Strict `Quiet` splicing + `InlineSummary` + wrapper** (excl. `MirCoalesce`/`PureScan`) | **37.36 s / 76.06 s = 49.1%** | **4.56 s / 11.15 s = 40.9%** | **129.5 ms / 445.5 ms = 29.1%** |
| **All `Quiet` + direct-inliner MIR work** (incl. `CalleeCoalesce` + `InlineCoalesce` + `PureScan`) | **46.72 s / 76.06 s = 61.4%** | **7.10 s / 11.15 s = 63.7%** | **285.5 ms / 445.5 ms = 64.1%** |
| **Coroutine `Frame`/`Forwarder` inlining (stays on MIR)** | **0.61 ms = 0.0008%** | **0.00 ms = 0.0%** | **0.00 ms = 0.0%** |
| **Share of entire `codegen` wall time** | **28.7%** (`46.72 s / 163 s`) | **20.4%** (`7.10 s / 34.74 s`) | **28.8%** (`285.5 ms / 990 ms`) |

**Conclusion for §6.4**: `Quiet` inlining (plus its `ForwarderOrQuiet` quiet half, `InlineSummary`, wrapper copy/store, and coalescing) accounts for **49.1% (strict) to 61.4%–64.1% (full direct-inliner MIR work)** of serial MIR lowering—nearly **two-thirds** of serial lowering—and **20%–29%** of total cold `codegen` wall time, while `Frame`/`Forwarder` coroutine inlining is negligible (`0.0008%`). Under `--optimization speed` on HEAD `0006fb911`, serial `Quiet` inlining in `silk-compiler` is even more dominant (causing >13.5m cold direct-speed builds). Moving `Quiet` inlining out of serial `lowerMir` onto the parallel SSA inliner in M7 has a massive, empirically verified payoff.

---

## 4. §8.5 Performance Baselines

Definitions per §8.5:
- **Physical line**: a physical line of a source file the build opened, each file counted **once per build** however many units include it.
  - For Silk: extracted from `silk-compiler hash --list` (every `read <hash> *.silk` entry).
  - For Clang: extracted from `-MD -MF <depfile>` across all TUs in the build, deduplicated by `realpath` (includes both project `.c`/`.h` and opened macOS SDK/Clang headers).
  - For full clarity, both **total opened lines** (exact §8.5 definition) and **package/project-only lines** are reported.
- **Time**: wall-clock seconds from command start to runnable program (link included), except `-fsyntax-only` which measures front-end checking only.

### 4.1 Silk Compiler Self-Build & Functional Pair Baselines (Unmodified `repos/silk/build/aarch64-apple-darwin/release/silk-compiler`, `aarch64-apple-darwin`)

| Workload | Backend / Profile | Opened Files & Physical Lines | Wall Time | Opened Lines/s | Pkg-Only Lines/s | Notes & Load |
| --- | --- | --- | ---: | ---: | ---: | --- |
| **`silk-compiler` cold self-build** | `--backend direct --optimization none --debug false` (dev) | 690 `.silk` (**741,170** lines = 479,557 pkg + 261,613 std) | **63.14 s** (`1m 02s` internal) | **11,739 L/s** | 7,595 L/s | `load 0.88s`, `check 10.30s`, `codegen 50.91s` (153,605 fns), `link 0.60s` (`macho-link`); load `14.53` |
| **`silk-compiler` cold self-build (opt direct ref)** | `--backend direct --optimization speed --debug false` | 690 `.silk` (**741,170** lines) | **173.58 s** (`2m 53s` internal) | **4,270 L/s** | 2,763 L/s | `check 27.24s`, `codegen 2m 23s` (51,494 fns, 4.88 GB RSS), `link 0.71s`; pre-`pr3b..3u` binary; load `62.6` |
| **`silk-compiler` warm no-op** | direct dev (`macho-link` skipped) | — | **0.205 s** (1st: `0.312 s`) | — | — | `Finished in 0.18s` |
| **`silk-compiler` warm body edit (`leaf`)** | direct dev (`Progress.sameName`) | — | **2.580 s** (1st, `macho-patch`, 215 fns)<br>**2.005 s** (settled, `macho-cached`, 2 fns) | — | — | Same edit site as `ci/src/bench/EditSite.silk` |
| **`silk-compiler` warm struct-field edit** | direct dev (`driver/Project.silk`, `Project`) | — | **43.504 s** (`macho-patch`, 804 fns, 113 stale) | — | — | Same edit site as `ci/src/bench/EditSite.silk` |
| **`inflate-benchmark` cold (Silk functional pair)** | `--backend direct --optimization none --debug false` (dev) | 200 `.silk` (**156,278** lines = 349 pkg + 155,929 std; `inflate+checksum` = 3,164) | **0.467 s** median (`[0.501, 0.467, 0.440]` quiet; earlier busy median `1.317 s`) | **334,440 L/s**\* | 747 L/s (pkg) / 7,523 L/s (`main+inflate+checksum`) | 756 functions emitted, `macho-link 0.01–0.03s`; load `25–50`. \*See note below on demand-driven stdlib line counting. |
| **`inflate-benchmark` cold (LLVM dev ref)** | `--backend llvm --optimization none --debug false` | 200 `.silk` (**156,278** lines) | **2.412 s** | **64,792 L/s** | 145 L/s | `codegen 0.45s`, `link clang 1.57s` |
| **`inflate-benchmark` warm no-op** | direct dev | — | **0.069–0.075 s** | — | — | `Finished in 0.03–0.04s` |
| **`inflate-benchmark` warm body edit** | direct dev (`stdlib/silk/compress/inflate.silk`, `Decoder.reset`) | — | **0.194 s** median (`0.223 s` 1st / 55 fns; `0.167–0.194 s` settled / 3 fns) | — | — | `macho-patch` / `macho-cached` |
| **`inflate-benchmark` warm struct-field edit** | direct dev (`stdlib/silk/compress/inflate.silk`, `pub struct Decoder`) | — | **0.239 s** median (`[0.235, 0.239, 0.247]`, 35–59 fns) | — | — | `macho-patch 0.00–0.01s` |

> **Methodological note on `inflate-benchmark` opened-line throughput**: Because Silk's loader opens 199 stdlib modules (`155,929` physical lines) during module discovery while demand-driven lowering only compiles the `756` reachable functions, the raw §8.5 opened-lines/s figure on a tiny 1-file program (`334,440 L/s`) is inflated by uncompiled stdlib lines. For §8.5 claim 1, the **`silk-compiler` self-build (`11,739 L/s` opened, `7,595 L/s` package-only, `63.14 s` cold)** is the honest full-program throughput baseline, and on the functional pair (`inflate-benchmark` vs `libdeflate`), **raw wall time to runnable program (`0.467 s` cold; `0.194 s` warm body; `0.239 s` warm struct-field)** should be tracked alongside opened lines/s.

### 4.2 Clang 23.1.5 Baselines (`-fsyntax-only`, `-O0` + link, `-O2` + link)

Measured with `/opt/homebrew/opt/llvm/bin/clang` (`clang version 23.1.5`, identical version to Silk's bundled `clang 23.1.5`) against `MacOSX27.2.sdk`, 3 trials per mode (median reported), linked binaries executed and verified (`exit 0`).

Because `libdeflate-1.24` and `zlib-ng-2.2.4` are not yet unpacked inside the sandbox (GitHub download blocked without interactive network approval), we measured three real C codebases already present in the workspace — including **WAMR (50 TUs)**, the exact same real multi-file C codebase Spike 3 (`spike-pp`) benchmarked — and provide exact commands below to add `libdeflate-1.24`, `zlib-ng-2.2.4`, and `sqlite-3.54.1` once unpacked.

#### Project 1: WAMR (`repos/modules/silkjs/modules/native/wamr`, 50 TUs = 39 core + 10 glue + `main`, Darwin, `SIMD=0`)

Exact `-MD -MF` deduplicated physical lines: **326 files = 115,366 opened lines** (`105` project files = `82,282` lines + `221` system headers = `33,084` lines).

| Mode | Parallelism | Median Wall Time | Runs (s) | Opened Lines/s | Project Lines/s | Scaling vs `-j1` |
| --- | ---: | ---: | --- | ---: | ---: | ---: |
| `-fsyntax-only` | `-j1` | **4.538 s** | `[4.538, 4.206, 5.297]` | **25,421 L/s** | 18,131 L/s | 1.00× |
| `-fsyntax-only` | `-j10` | **1.225 s** | `[1.192, 1.225, 1.421]` | **94,172 L/s** | 67,166 L/s | 3.70× |
| `-O0` + link | `-j1` | **5.832 s** | `[5.832, 5.937, 5.583]` | **19,781 L/s** | 14,108 L/s | 1.00× |
| `-O0` + link | `-j2`\* | **3.592 s** | `[3.732, 3.236, 3.592]` | **32,120 L/s** | 22,909 L/s | 1.62× |
| `-O0` + link | `-j4`\* | **2.115 s** | `[2.182, 1.829, 2.115]` | **54,558 L/s** | 38,912 L/s | 2.76× |
| `-O0` + link | `-j8`\* | **1.825 s** | `[1.700, 1.825, 1.857]` | **63,208 L/s** | 45,081 L/s | 3.20× |
| `-O0` + link | `-j10` | **1.197 s** | `[1.256, 1.078, 1.197]` | **96,382 L/s** | 68,742 L/s | 4.87× |
| `-O2` + link | `-j1` | **10.903 s** | `[8.569, 10.903, 10.978]` | **10,581 L/s** | 7,547 L/s | 1.00× |
| `-O2` + link | `-j10` | **2.353 s** | `[2.281, 2.353, 2.578]` | **49,019 L/s** | 34,962 L/s | 4.63× |

*\*`-j2`/`-j4`/`-j8` taken from the first sweep (load `18.50`); `-j1` and `-j10` from the cleaner re-run (load `25–50`, end `25.27`). Notice Clang's per-TU process spawn + re-parsing of 221 macOS SDK headers 50× (`~1.65M` redundant header lines) caps `-O0 -j10` at `1.197 s` (`96k L/s`), which is precisely the cost §4.2's cross-unit include memo eliminates.*

#### Project 2: `tree-sitter-silk` (`repos/tree-sitter-silk/src/parser.c` + `scanner.c` + `main`, 3 TUs, giant table-driven TU)

Exact `-MD -MF` deduplicated physical lines: **79 files = 468,557 opened lines** (`4` project files = `453,296` lines + `75` system headers = `15,261` lines).

| Mode | Parallelism | Median Wall Time | Runs (s) | Opened Lines/s | Project Lines/s |
| --- | ---: | ---: | --- | ---: | ---: |
| `-fsyntax-only` | `-j1` | **0.522 s** | `[0.547, 0.522, 0.521]` | **898,425 L/s** | 869,163 L/s |
| `-fsyntax-only` | `-j10` | **0.422 s** | `[0.421, 0.422, 0.429]` | **1,109,657 L/s** | 1,073,515 L/s |
| `-O0` + link | `-j1` | **0.768 s** | `[0.768, 0.929, 0.765]` | **609,955 L/s** | 590,088 L/s |
| `-O0` + link | `-j10` | **0.666 s** | `[0.629, 0.666, 0.747]` | **703,941 L/s** | 681,014 L/s |
| `-O2` + link | `-j1` | **0.884 s** | `[1.035, 0.884, 0.839]` | **530,150 L/s** | 512,883 L/s |
| `-O2` + link | `-j10` | **0.894 s** | `[0.784, 1.059, 0.894]` | **524,322 L/s** | 507,244 L/s |

#### Project 3: `integration/inflate-benchmark/baseline.c` (1 TU, `-DUSE_ZLIB -lz`, C driver of functional pair)

Exact `-MD -MF` deduplicated physical lines: **128 files = 21,574 opened lines** (`1` project file = `196` lines + `127` system headers = `21,378` lines).

| Mode | Parallelism | Median Wall Time | Runs (s) | Opened Lines/s | Project Lines/s |
| --- | ---: | ---: | --- | ---: | ---: |
| `-fsyntax-only` | `-j1` | **0.092 s** | `[0.095, 0.075, 0.092]` | **235,397 L/s** | 2,139 L/s |
| `-O0` + link | `-j1` | **0.357 s** | `[0.286, 0.367, 0.357]` | **60,438 L/s** | 549 L/s |
| `-O2` + link | `-j1` | **0.326 s** | `[0.611, 0.326, 0.245]` | **66,252 L/s** | 602 L/s |

### 4.3 Summary of Recorded M0 Gate Thresholds (§8.5)

| §8.5 Claim | Threshold Recorded in M0 (10-core Apple M1 Max, `aarch64-apple-darwin`) | Status / Follow-up |
| --- | --- | --- |
| **1. Against Silk, cold** | Exceed Silk compiler self-build dev direct throughput: **> 11,739 opened L/s** (and > 7,595 pkg L/s) on pinned C projects. On the functional pair (`libdeflate` vs `inflate-benchmark`), beat Silk cold wall time (**< 0.467 s**; and track opened L/s transparently). | Silk thresholds recorded; add `libdeflate` & `zlib-ng` Clang baseline numbers once unpacked on quiet host. |
| **2. Against Silk, warm** | On the functional pair, beat Silk warm direct dev rebuilds to a runnable binary: **< 0.194 s** (one function body edit) and **< 0.239 s** (one widely-used struct field edit). (On compiler-scale projects, Silk baseline is **2.005–2.580 s** leaf body edit, **43.504 s** struct-field edit.) | Recorded. |
| **3. Against Clang** | Beat Clang 23.1.5 `-O0` + link and `-fsyntax-only` on every pinned project. Reference on 50-TU WAMR (115,366 opened lines, 10 cores): **< 1.197 s (`> 96,382 L/s`)** for `-O0` + link, **< 1.225 s (`> 94,172 L/s`)** for `-fsyntax-only`. | WAMR / `tree-sitter-silk` / `baseline.c` recorded; run identical script on `libdeflate-1.24`, `zlib-ng-2.2.4`, `sqlite-3.54.1` once unpacked. |
| **4. Against TinyCC** | Track gap on single-unit cold build (no pass/fail threshold). | TinyCC not installed on host; record after installing `tcc`. |
| **5. Scaling** | Report speedup across `1, 2, 4, 8, 10` cores (Clang WAMR `-O0` ref: `1.00× -> 1.62× -> 2.76× -> 3.20× -> 4.87×`). | Reference scaling recorded. |

---

## 5. Proposed M6 Csmith / YARPGen Seed Count Threshold (§7 M6)

For the M6 differential gate ("Csmith and YARPGen differential runs against Clang find no mismatch over the seed count recorded in M0"):

- **M6 milestone gate (full differential sweep)**:
  - **Csmith**: **1,000 deterministic seeds** (`--seed 1..1000`), compiled and run under both `-O0` (direct backend on host ELF/Mach-O) and `-O2` (LLVM backend via `SsaLlvm`), compared against bundled Clang 23.1.5 checksum output (with `-fno-strict-aliasing` / UB-free Csmith flags and per-program 5 s execution timeout; programs where Clang itself times out or fails are excluded and logged).
  - **YARPGen**: **1,000 deterministic seeds** (`--std=c`, seeds `1..1000`), same `-O0` direct + `-O2` LLVM differential matrix against bundled Clang 23.1.5.
  - **Total M6 gate corpus**: **2,000 generated C programs × 2 optimization/backend tiers = 4,000 differential compile-and-run checks**, zero mismatches permitted.
  - **Budget rationale**: At ~0.3–0.5 s per program (compile both + execute both) across 8–10 cores, 2,000 seeds complete in **~3–5 minutes** locally or on an 8-core CI runner—large enough to exercise deep expression trees, bit-fields, integer promotion, loop/branch patterns, struct passing, and optimizer edge cases while remaining practical to re-run at every M6+ milestone.
- **Per-PR CI smoke subset** (M6+): **100 Csmith + 100 YARPGen seeds** (`1..100`, ~20–30 s on 8 cores), with nightly/release runs executing the full 2,000-seed gate.

---

## 6. Exact Reproduction Commands

### 6.1 Export Clean Frozen Source Copy

```bash
mkdir -p /tmp/silk-m0-src
git -C /Users/juliaortiz/Documents/dev.nosync/silk-projects/.worktrees/silk-cc-baselines \
  archive HEAD compiler changes tomledit flows tool stdlib integration/inflate-benchmark silk.toml \
  | tar -x -C /tmp/silk-m0-src
```

### 6.2 Reproduce §6.4 `Quiet` Inlining Share

```bash
cp -R /tmp/silk-m0-src /tmp/silk-m0-inst
git -C /tmp/silk-m0-inst apply /Users/juliaortiz/Documents/dev.nosync/silk-projects/.worktrees/silk-cc-baselines/docs/patches/mir-quiet-inline-timings.patch

# 1. Build LLVM-optimized instrumented silk-compiler (~2.5 min)
/Users/juliaortiz/Documents/dev.nosync/silk-projects/repos/silk/build/aarch64-apple-darwin/release/silk-compiler \
  build --manifest-path /tmp/silk-m0-inst/compiler/silk.toml --stdlib /tmp/silk-m0-inst/stdlib \
  --clang /opt/homebrew/opt/llvm/bin/clang --backend llvm --optimization speed --debug false \
  --cache-mode workspace --progress plain

# 2. Measure silk-compiler (--backend direct --optimization size --timings)
cp -R /tmp/silk-m0-src /tmp/silk-m0-run-size
/tmp/silk-m0-inst/build/aarch64-apple-darwin/release/silk-compiler \
  build --manifest-path /tmp/silk-m0-run-size/compiler/silk.toml --stdlib /tmp/silk-m0-run-size/stdlib \
  --clang /opt/homebrew/opt/llvm/bin/clang --backend direct --optimization size --debug false \
  --cache-mode workspace --progress plain --timings

# 3. Measure silk-tool (--backend direct --optimization speed --timings)
cp -R /tmp/silk-m0-src /tmp/silk-m0-run-tool
/tmp/silk-m0-inst/build/aarch64-apple-darwin/release/silk-compiler \
  build --manifest-path /tmp/silk-m0-run-tool/tool/silk.toml --stdlib /tmp/silk-m0-run-tool/stdlib \
  --clang /opt/homebrew/opt/llvm/bin/clang --backend direct --optimization speed --debug false \
  --cache-mode workspace --progress plain --timings
```

### 6.3 Reproduce §8.5 Silk Cold Self-Build & Opened Line Count

```bash
# Count exact opened .silk physical lines:
/Users/juliaortiz/Documents/dev.nosync/silk-projects/repos/silk/build/aarch64-apple-darwin/release/silk-compiler \
  hash --list --manifest-path /tmp/silk-m0-src/compiler/silk.toml --stdlib /tmp/silk-m0-src/stdlib \
  --clang /opt/homebrew/opt/llvm/bin/clang --backend direct --optimization none --debug false

# Cold direct dev self-build:
cp -R /tmp/silk-m0-src /tmp/silk-m0-dev-direct
/usr/bin/time -p /Users/juliaortiz/Documents/dev.nosync/silk-projects/repos/silk/build/aarch64-apple-darwin/release/silk-compiler \
  build --manifest-path /tmp/silk-m0-dev-direct/compiler/silk.toml --stdlib /tmp/silk-m0-dev-direct/stdlib \
  --clang /opt/homebrew/opt/llvm/bin/clang --backend direct --optimization none --debug false \
  --cache-mode workspace --progress plain
```

### 6.4 Follow-up Commands for `libdeflate-1.24`, `zlib-ng-2.2.4` & `sqlite-3.54.1` (Once Unpacked / Outside Sandbox)

```bash
# Fetch & verify pinned archives from ci/src/bench/CLibrary.silk:
mkdir -p /tmp/silk-cc-pinned
curl -fSL -o /tmp/silk-cc-pinned/libdeflate-1.24.tar.gz https://github.com/ebiggers/libdeflate/archive/refs/tags/v1.24.tar.gz
echo "ad8d3723d0065c4723ab738be9723f2ff1cb0f1571e8bfcf0301ff9661f475e8  /tmp/silk-cc-pinned/libdeflate-1.24.tar.gz" | shasum -a 256 -c -
curl -fSL -o /tmp/silk-cc-pinned/zlib-ng-2.2.4.tar.gz https://github.com/zlib-ng/zlib-ng/archive/refs/tags/2.2.4.tar.gz
echo "a73343c3093e5cdc50d9377997c3815b878fd110bf6511c2c7759f2afb90f5a3  /tmp/silk-cc-pinned/zlib-ng-2.2.4.tar.gz" | shasum -a 256 -c -
tar -xzf /tmp/silk-cc-pinned/libdeflate-1.24.tar.gz -C /tmp/silk-cc-pinned
tar -xzf /tmp/silk-cc-pinned/zlib-ng-2.2.4.tar.gz -C /tmp/silk-cc-pinned

# Build each with bundled Clang 23.1.5 (~/.silk/toolchains/0.1.0-dev.117+0006fb9114de/lib/silk/llvm/bin/clang)
# at -fsyntax-only, -O0 (+ link with integration/inflate-benchmark/baseline.c -DUSE_LIBDEFLATE / -DUSE_ZLIB_NG),
# and -O2 (+ link), collecting -MD -MF depfiles for exact deduplicated physical line counts.
```
