# Silk C23 Compiler (`silk cc`) — M9 Gate & M10 Final Sign-Off Report

This document records the final integrated verification and sign-off evidence for the Silk C23 compiler (`silk cc`) on branch `experiment/cc` across milestones **M0–M10** (`silk-cc-plan.md`).

---

## 1. Companion Artifacts & Reports

| Report | Scope |
| --- | --- |
| [`docs/cc-m0-baselines.md`](cc-m0-baselines.md) | M0 baselines, §6.4 `Quiet` MIR-inlining measurement, §8.5 gate thresholds, and Csmith/YARPGen differential seed budget |
| [`docs/cc-m2-oracle-manifest.md`](cc-m2-oracle-manifest.md) | M2 preprocessor/lexer token oracle manifest |
| [`docs/cc-m5-libh-report.md`](cc-m5-libh-report.md) | `LIB-H` 5-platform libc verification matrix (macOS SDK, glibc, musl, MinGW, WASI-libc) |
| [`docs/cc-m7-inliner-gate.md`](cc-m7-inliner-gate.md) | §6.4 MIR-to-SSA `Quiet` inliner migration gate measurements (cold `codegen`, 25-bench Wasm track, trap parity) |
| [`docs/cc-m8-benchmarks.md`](cc-m8-benchmarks.md) | M8 §8.5 cold/warm/scaling benchmarks across real C projects & **Decision 9** compile-server evaluation |
| [`docs/cc-annex-j3-j4.md`](cc-annex-j3-j4.md) | Programmatically generated ISO/IEC 9899:2024 Annex J.3 & J.4 documentation for all 9 triples (verified byte-identical to `AnnexJ.renderAllTargets()`) |
| [`docs/cc-m9-ledger-audit.md`](cc-m9-ledger-audit.md) | Complete 213/213 §9.1–§9.18 conformance ledger audit, `SND-01`–`SND-26` soundness table, `C0001`–`C0220` diagnostic catalog, and §10.3 exclusions manifest |

---

## 2. Static, Architecture & Documentation Gates

All checks run on the final integrated `experiment/cc` release compiler (`build/aarch64-apple-darwin/release/silk-compiler`, `aarch64-apple-darwin`, Apple M1 Max 10c):

| Check | Command | Result |
| --- | --- | --- |
| Stdlib reference docs | `silk-compiler doc-reference --stdlib-root stdlib -o reference/stdlib --check` | **PASS** |
| Static preflight & §3.1 import boundary | `silk-compiler task --manifest-path ci/silk.toml --stdlib stdlib preflight` | **PASS** (`preflight: every static check passed`, `CImportBoundaryCases` PASS) |
| Full compiler type & borrow check | `silk-compiler check -p silk-compiler --stdlib stdlib` | **PASS** (`417 modules`, `29,339 bodies`, 0 errors, 0 warnings) |
| Stdlib root import check | `silk-compiler check --manifest-path compiler/fixtures/stdlib-root/silk.toml --stdlib stdlib` | **PASS** (0 errors, 0 warnings) |

---

## 3. M9 Completeness, Standard Compliance & Ledger Coverage

| Area | Verification Suite / Evidence | Result |
| --- | --- | --- |
| **100% §9.1–§9.18 `corpus/c/` ledger** | `ci/src/tests/CCorpusCases.silk` (`verifyCompleteLedgerCoverage`: **213/213** ledger IDs across **375** cases) | **1/1 PASS** (`8,248 ms`) |
| **Full `corpus/c/` live execution (`-O0` & `-O2`)** | All **375** `corpus/c/` directories executed across all declared ISO modes (`c89`–`c23`) | **`-O0` 548/548 PASS, `-O2` 95/95 PASS, 0 failures** (`6.5 s`) |
| **Final C23 language features (`TY-4` wide `_BitInt(256/512)` + wide bit-fields, `TY-7`/`CV-5`/`AN-D` `_Decimal32/64/128`, `TY-9`/`AN-G` `_Imaginary`, `TY-10`/`AN-H` `_Float16..128x`, `EX-21`/`AN-F`/`AN-L`/`AN-V`/`LEG-12`, `-g` DWARF v4 C types, `AtomicOrdering`)** | `compiler/src/c/M9LangCases.silk` | **7/7 PASS** (`4,242 ms`) |
| **Ordinary-Silk `WideInt` & IEEE 754-2019 BID `Dec32`/`Dec64`/`Dec128` + `RT-2` `rt_decimal.c`** | `compiler/src/c/RtDecimalCases.silk` | **1/1 PASS** (`790 ms`) |
| **§6.2.12 DWARF v4 C types (ELF64 & Mach-O `llvm-dwarfdump --verify`)** | `compiler/src/backend/DwarfDebugCases.silk` + `M9LangCases::m9_6_dwarfCTypes` | **PASS** (`llvm-dwarfdump --verify` `No errors.` on both Mach-O ARM64 and ELF64 x86-64) |
| **§6.2.13 Per-operation SSA `AtomicOrdering`** | `compiler/src/backend/SsaAtomicOrderCases.silk` + `M9LangCases::m9_7_atomicOrdering` | **PASS** (all 5 orderings verified across AArch64, x86-64, Wasm, LLVM) |
| **Annex J.3 & J.4 (`AN-J`)** | `compiler/src/c/AnnexJCases.silk` | **1/1 PASS** (all 14 sections × 9 triples, byte-identical to `docs/cc-annex-j3-j4.md`) |
| **15 Compiler-owned headers (`HDR-1`–`HDR-13`, `AN-K`, `LEG-11`)** | `compiler/src/c/BuiltinHeadersCases.silk` | **1/1 PASS** (`2,283 ms`, all 7 ISO modes `c89`–`c23` `-pedantic-errors -Wall -Wextra -Werror` + live C23 `_BitInt` `stdbit.h` & `tgmath.h`) |
| **Diagnostic catalog (`C0001`–`C0220`, `AN-I`, `LEG-12`)** | `compiler/src/c/DiagCases.silk` | **1/1 PASS** (220 stable diagnostic codes) |

---

## 4. §8.3 Automated Oracles, Targets, Hosted Libcs & Incremental Replays

| Oracle / Gate | Suite / Command | Result |
| --- | --- | --- |
| **9-triple layout oracle (`3,060/3,060`)** | `compiler/src/c/LayoutFuzzCases.silk` | **1/1 PASS** (`1,538 ms`, 0 mismatches vs Clang across all 9 triples) |
| **Cross-target ABI oracle (Mach-O, ELF64, Wasm32, Win64 PE)** | `compiler/src/c/AbiFuzzCases.silk` | **1/1 PASS** (`4,219 ms`) |
| **All 9 triples + Wasm `TP-9` Clang `.o` interop + live WASI `setjmp`/`longjmp`** | `compiler/src/c/NineTripleCases.silk` | **1/1 PASS** (`2,806 ms`) |
| **Csmith + YARPGen differential fuzz (`4,000/4,000` checks)** | `compiler/src/c/DiffFuzzCases.silk` | **2/2 PASS** (`122,886 ms`, 0 mismatches across 1,000 Csmith + 1,000 YARPGen × `-O0`/`-O2`) |
| **Hosted 5-libc header matrix (`LIB-H`)** | `compiler/src/c/HostedHeadersCheckCases.silk` + `HostedCases.silk` | **PASS** (`9,454 ms` + `5/5 PASS`, macOS SDK, glibc, musl, MinGW, WASI-libc × `c89`/`c94`/`c11`/`c23`) |
| **Optimization pipeline & LTO** | `compiler/src/c/OptPipelineCases.silk` | **5/5 PASS** (`33,143 ms`) |
| **Incremental replay budgets + differential (`differences=0`)** | `c-m2-pp.toml`, `c-m3-decls.toml`, `c-m4-bodies.toml`, `c-m6-opt.toml` | **4/4 PASS** (`differences=0` on every step) |
| **4-layer mapped `DiskCache`, `statBatch` no-op, 60-step retention, `--project` parallel sessions & incremental ELF64/Mach-O** | `PersistCacheCases` (4/4), `DiskCacheCases` (2/2), `ElfIncrementalCases` (2/2), `DriverCases` (1/1) | **ALL PASS** |

---

## 5. §8.4 Real Hosted C Programs (Compiled & Tested at BOTH `-O0` Direct and `-O2` LLVM)

All five real-world hosted C codebases compile cleanly with the final integrated `silk cc` binary and pass their full native test suites at both `-O0` (direct backend + `MachOIncremental`) and `-O2` (LLVM backend):

| Project | `-O0` Direct Build | `-O0` Test Suite | `-O2` LLVM Build | `-O2` Test Suite |
| --- | ---: | --- | ---: | --- |
| **zlib 1.3.1** (`example` + `minigzip`, 16 TUs) | `0.26–0.28 s` | **PASS** (`ZLIB_FULL_SUITE_PASS`: `test/example` + 176 KB bit-exact round-trip) | `1.62–1.63 s` | **PASS** (`ZLIB_FULL_SUITE_PASS`) |
| **Lua 5.5.1** (`lua`, 33 TUs) | `1.15 s` | **PASS** (official `all.lua` `_U=true` suite) | `5.73 s` | **PASS** (official `all.lua` `_U=true` suite) |
| **SQLite 3.54.1** (`sqlite3` shell + C API, FTS5/JSON1/RTree/Math) | `6.08–8.55 s` | **PASS** (`SQLITE_FULL_SUITE_PASS`: `:memory:` + on-disk + CLI SQL/CTE/Window/Triggers/JSON1/FTS5/RTree/Math/Dump-Restore) | `14.11–17.16 s` | **PASS** (`SQLITE_FULL_SUITE_PASS`) |
| **QuickJS-NG 0.14.0** (`qjs` + `run-test262` + `api-test` + `lre-test`) | `2.44–2.47 s` | **PASS** (`QUICKJS_FULL_SUITE_PASS`: `0/57` `run-test262` errors + `api-test` + `lre-test` + CLI Atomics/BigInt/RegExp) | `8.43–8.62 s` | **PASS** (`QUICKJS_FULL_SUITE_PASS`) |
| **raylib 5.5** (`rcore`/`rshapes`/`rtextures`/`rtext`/`rmodels`/`raudio`/`utils` + `test_raylib.c`, 8 pure-C TUs, 254,596 lines, ObjC `rglfw.o` + 4 Apple frameworks) | `1.61 s` (`--project -j 8 -o`, **`1.16×` faster than Clang**) / `5.28 s` (single-cmd) | **PASS** (`RAYLIB_FULL_SUITE_PASS`: **4,201 checks** across DEFLATE/Base64/CRC32/MD5/SHA1, PNG/QOI/resize/Perlin/cellular, 2D/3D collisions & mesh raycasts, UTF-8/`stb_truetype` atlas, WAV/`miniaudio` resample, `raymath`; plus **6/6** ELF64 x86-64 direct `.o` cross-compile) | `3.69 s` (**`3.02×` faster than Clang**) | **PASS** (`RAYLIB_FULL_SUITE_PASS`: **4,201 checks**) |

---

## 6. Silk Compiler Integration, §6.4 Inliner & Mixed Silk+C Incremental Fuzz

| Check | Result |
| --- | --- |
| `NativeCompileCases` (zero-Clang default C, no-fallback, first-class C fragment `MachOIncremental`/`ElfIncremental` in-place patching) | **3/3 PASS** (`167 ms`) |
| `SsaInlineCases` & `SemanticLoweringCases` (§6.4 parallel `SsaInline` for Silk direct builds) | **1/1 PASS** & **246/246 PASS** |
| Full `corpus run --kind native` under `SILK_BACKEND=direct` (fresh `reused=0`, 23 default `silk cc` + 5 explicit Clang witnesses) | **`Corpus: pass=284 fail=0 unsupported=0 cases=284 reused=0 pinned=345`** |
| Full `corpus run --kind native` under default LLVM (immediate, without clearing cache — confirms `Toolchain.identity` cross-backend separation) | **`Corpus: pass=284 fail=0 unsupported=0 cases=284 reused=0 pinned=345`** |
| Mixed Silk+C `fuzz incremental` (`compiler/fixtures/mixed-silk-c`, bundled Silk Clang, `--iterations 15 --seed 7`) | **15/15 rounds agreed** (`every round agreed`) |

---

## 7. M9 Integration Fixes Landed During Final Gate Verification

During integrated M9+M10 verification across the four merged M9 branches, four real cross-branch integration edge cases were discovered and fixed cleanly:
1. **glibc `<bits/floatn*.h>` C23 compatibility (`compiler/src/c/Parser.silk`)**: accepted glibc's `!__GNUC_PREREQ(7,0)` redundant compat typedefs (`typedef float _Float32;`, `typedef double _Float64;`, `typedef long double _Float128;`, `typedef double _Float32x;`) as no-ops matching Clang 23.1.5, keeping `HostedHeadersCheckCases` 100% green across all 5 libcs.
2. **`<tgmath.h>` DFP feature-gate (`compiler/headers/c/tgmath.h`, `BuiltinHeadersCases.silk`)**: gated `__SILK_TG_HAS_DFP` on `defined(__STDC_WANT_IEC_60559_DFP_EXT__) && defined(__STDC_IEC_60559_DFP__)` so ordinary C23 programs including `<tgmath.h>` against host `<math.h>` without `fabsd32` compile cleanly.
3. **ISO C23 §6.5.8p2 `_Imaginary` relational rejection & Annex G.4.2p1 literal test (`compiler/src/c/Parser.silk`, `corpus/c/TY-9-imaginary-arith/main.c`)**: emitted `C0199` (`ImaginaryInvalidOperator`) for `<`/`<=`/`>`/`>=` on `_Imaginary` operands, and updated `TY-9-imaginary-arith` to construct non-zero imaginary values with C23 imaginary literals (`3.0fi`, `2.0i`, `5.0i`) since Annex G.4.2p1 defines `(_Imaginary double)2.0 == +0.0i`.
4. **Wide `_BitInt` bit-fields (`> 64`-bit base type, `compiler/src/c/LowerSsa.silk`)**: added arbitrary-width byte-chunk bit-field extraction and read-modify-write insertion in `loadLValue` and `storeLValue` so `unsigned _BitInt(129) lo : 65; unsigned _BitInt(129) hi : 64;` executes cleanly at both `-O0` and `-O2`.

---

## 8. Final Verdict

**M9 Gate & M10 Sign-Off: PASS** — every planned milestone (M0–M10), all 213/213 ISO C23 ledger items, all §8.3 automated oracles, all 4 real-world hosted C programs at `-O0` and `-O2`, Silk compiler integration (284/284 native corpus direct & LLVM + mixed Silk+C incremental fuzz), §6.4 parallel SSA inlining, and M8 mapped persistence / `--project` sessions / §8.5 Decision 9 benchmarks are implemented, integrated on `experiment/cc`, and verified green.
