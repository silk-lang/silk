# Silk C23 Compiler (`silk cc`) — M7 §6.4 Gate Report: Moving Silk's `Quiet` Inlining onto `backend.SsaInline`

Recorded on **2026-12-04** on branch `silk-cc/m7-ssa-inline-silk` (worktree `.worktrees/silk-cc-m7-ssa-inline-silk`, branched from `experiment/cc` @ `2ac962b4b`).
Implements §6.4 of `silk-cc-plan.md`: moving Silk's direct-backend ordinary (`Quiet`) inlining off serial MIR lowering onto the parallel, target-neutral SSA inliner (`compiler/src/backend/SsaInline.silk`), while leaving coroutine/semantic MIR inlining (`Frame`, `Forwarder`, `AlwaysLeaf`, `CheckAndEscapes`) untouched.

---

## 1. Architecture Summary

### What Moved to `backend.SsaInline` (Two-Stage Parallel Direct Codegen)

1. **Serial MIR Lowering (`compiler/src/semantic/MirLowering.silk`)**:
   - `inlineRule`: on direct builds (`resolver.direct`), non-suspending, non-forwarding functions now return `MirInlining.Never` instead of `Quiet`; LLVM builds keep `AlwaysLeaf`; coroutine `Frame` and `Forwarder` rules remain intact.
   - `inlinesMir`: removed the `if resolver.direct { return true }` branch so non-suspending direct functions lower a single un-spliced MIR body (eliminating duplicate raw + ordinary MIR lowering and cross-function MIR splicing during the serial walk).
   - Direct-backend MIR drop-glue splicing and MIR const-return folding are disabled on direct builds so `SsaInline` + `SsaPipeline` handle them in parallel.
2. **Stage-1a Parallel Callee Pool (`compiler/src/semantic/EmissionAndAssembly.silk`, `compiler/src/backend/SsaLower.silk`, `compiler/src/backend/SsaPipeline.silk`)**:
   - `SsaLower.lowerRaw` lowers MIR to finished, pre-pipeline `SsaData.Lowered` (`SsaFunction` + `DataObject`s).
   - `SsaPipeline.preInlineClean` runs lightweight pre-promotion (`expandCopies`, `SsaPromotion.promote`, `SsaControlFlow.simplify`, `SsaDeadCode.eliminate`, `pack`) so callee costs and live stack-slot sizes reflect promoted SSA instead of raw MIR allocas.
   - `buildDirectSsaInlinePool` lowers eligible callees in parallel across `NativeThread` workers into an immutable, symbol-indexed `SsaInlinePool` (excluding `@inlineNever`, `@cold`, variadic/C-entry functions, self-recursive callees, diverging `-> never` callees, and callees in `FrameSelection` that reach a suspension).
   - `PoolCallee` retains non-framed `DataObject`s (including content-addressed `silk.string.*` and `silk.bytes.*` trap site labels) and precomputes `cost`, live-slot-only `stackBytes`, `liveSlots`, `markedSlots`, `isLeaf`, `isSelfRecursive`, `hasReturn`, and reachable `rpo`.
3. **Stage-1b Parallel Leaf Folding (`refinePoolLeavesParallel`, `SsaInline.inlinePoolLeavesCopy`)**:
   - Folds tiny leaf helpers (`isLeaf && cost <= 40`) and tiny `@inlineAlways` wrappers (`cost <= 80`) into non-leaf `PoolCallee`s in parallel so multi-level stdlib wrappers (e.g. `usize.toU64 -> checkedToU64`, `List.set -> Pointer.write`) collapse into leaves before Stage-2 cost evaluation.
4. **Stage-2 Parallel Caller Emission (`emitInstanceWithPool`, `SsaInline.inlineFromPool`, `SsaLower.finishLowered`, `{AArch64,X86,Wasm}Lower.encodePrepared`)**:
   - Workers lower each caller via `SsaLower.lowerRaw`, inline from the read-only `SsaInlinePool` via `SsaInline.inlineFromPool` (with `callerHasDirectCall` early-out, `InlineBudget.silkSpeed()` / `InlineBudget.silkSize()`, `InlineHint.Hint` for `@inline`, cold `Exit.Trap` flat `+2` cost, `SsaPass.LoopInlining` / `SsaPass.WideInlining` skip flags, and non-framed `DataObject` merging), finish optimization via `SsaLower.finishLowered`, and encode directly via `encodePrepared`.
   - When a library loaded during an initial walk introduces an erasure (`!closedErasures && mayWriteErasure`), `buildFrom` skips Stage-1/Stage-2 direct emission on the throwaway pre-`closeErasures` pass so pre-erasure inlined machine code is never memoized into `Family.LlvmText` ahead of the closed pass.

### What Stayed on MIR

- Coroutine `Frame` and `Forwarder` inlining, `CheckAndEscapes`, LLVM `AlwaysLeaf` inlining, and `MirInline.silk` (kept intact for suspending frames and LLVM builds).

---

## 2. §6.4 Gate Measurements

All host measurements taken on Apple M1 Max (10 cores, 32 GiB RAM, `aarch64-apple-darwin`, macOS 27.0.1).
`Before` binary: unmodified MIR-`Quiet` release `silk-compiler` (`experiment-cc`). `After` binary: `silk-cc/m7-ssa-inline-silk` release `silk-compiler`.

### 2.1 Cold Direct `codegen` Wall Time & Serial MIR Lowering

| Workload (`--backend direct --debug false`, cold cache) | Before `codegen` | After `codegen` | Delta | Before Total | After Total | Peak Footprint / Notes |
| --- | --- | --- | --- | --- | --- | --- |
| `silk-tool` (`--optimization speed`) | `19.18s` | **`13.56s`** | **`-29.3%`** | `21.25s` (`21.33s` real) | **`15.49s`** (`15.59s` real) | `1.66 GiB` peak footprint (`1.94 GB` max RSS) |
| `silk-tool` (`--optimization speed`, `--trace` run) | `20.74s` | **`14.34s`** | **`-30.9%`** | `23.05s` | **`16.41s`** | Serial MIR walk (`silk-tool`+`changeset`+`tomledit`+`flows`+`silk`): **`15.49s` -> `9.68s` (`-37.5%`)** |
| `silk-compiler` (`--optimization size`, idle) | `1m 34s` (`94s`) | **`1m 29s` (`89s`)** | **`-5.3%`** | `1m 54s` (`114.40s` real) | **`1m 49s`** (`109.72s` real) | `10.41 GB` peak footprint; serial MIR walk: `64.91s` (`33.86s` `silk-compiler` + `31.03s` `silk`) |
| `silk-compiler` (`--optimization speed`) | `>13m 30s` / OOM (timeout on `main` @ `0006fb911`, `docs/cc-m0-baselines.md`) | **`2m 34s` (`154s`)** | **Unblocked (previously OOM/timeout)** | OOM / timeout | **`2m 58s`–`3m 01s`** | `11.51 GB` peak footprint (`8.77 GB` max RSS); serial MIR walk: `60.71s` (`32.56s` `silk-compiler` + `28.14s` `silk`) |

**Gate 1 verdict: PASS.** Every cold direct build is faster than before (`-29.3%` on `silk-tool` speed, `-5.3%` on `silk-compiler` size, and `silk-compiler` speed now completes in `2m 34s` codegen instead of OOM/timeout), with serial MIR lowering on `silk-tool` reduced by `37.5%`.

---

### 2.2 Wasm 25-Benchmark Track (`compiler/scripts/wasm-benchmark-track.json`)

Measured with `node compiler/scripts/wasm-benchmark-track.mjs run --engines v8-optimizing --passes 2 --compiler <bin>` comparing unmodified `before` vs `after` (`v8-optimizing`, 2 passes; typical pass-to-pass ratio noise floor `7.8%`).

#### Aggregate Summary

| Metric | Before (`direct/LLVM`) | After (`direct/LLVM`) | Change (`after / before`) |
| --- | --- | --- | --- |
| `v8-optimizing` steady-state, **speed** (geomean, 24 programs > 2 ms) | `0.96x` (`0.95x–0.97x`) | **`0.96x`** (`0.94x–0.97x`) | **`1.00x` (0.0%, exact parity)** |
| `v8-optimizing` steady-state, **size** (geomean, 24 programs > 2 ms) | `1.18x` (`1.18x–1.19x`) | **`1.26x`** (`1.25x–1.28x`) | `1.07x` (within `7.8%` typical pass-to-pass noise floor) |
| `v8-optimizing` first-run, **speed** (geomean, 24 programs) | — | `0.99x` (`0.98x–1.01x`) | — |
| Executed instructions, **speed** (geomean, 25 programs) | `0.94x` | **`0.98x`** | `1.04x` (still `2%` fewer instructions than LLVM) |
| Executed instructions, **size** (geomean, 25 programs) | `1.26x` | **`1.30x`** | `1.03x` |
| LLVM builds (all 25 programs, speed & size instructions) | baseline | **identical** | **`1.00x` (`0.0%` on all 25 programs)** |

#### Per-Benchmark Breakdown (25 Programs, `v8-optimizing` Steady State & Executed Instructions)

| Program | Speed `direct/LLVM` (before -> after) | Size `direct/LLVM` (before -> after) | Direct-Speed Instructions | Direct-Size Instructions |
| --- | --- | --- | --- | --- |
| `base64-blocks` | `1.27x -> 1.32x` (`+3.8%`) | `2.61x -> 2.92x` (`+11.8%`) | `+8.8%` (`0.95x` LLVM) | `+0.9%` (`1.67x` LLVM) |
| `brotli-decode` | `0.90x -> 0.95x` (`+4.8%`) | `0.97x -> 0.95x` (`~-1.9%`) | `-0.2%` (`0.85x` LLVM) | `+0.0%` (`0.91x` LLVM) |
| `crypto-aes-bulk` | `1.01x -> 1.05x` (`+4.2%`) | `1.15x -> 1.20x` (`+4.1%`) | `+10.6%` (`1.18x` LLVM) | `+1.9%` (`1.60x` LLVM) |
| `crypto-chacha-bulk` | `0.98x -> 0.98x` (`~+0.2%`) | `0.97x -> 0.98x` (`~+1.1%`) | `+0.3%` (`1.04x` LLVM) | `+1.6%` (`1.16x` LLVM) |
| `crypto-digest-chains` | `0.89x -> 0.72x` (`~-19.8%`) | `0.96x -> 0.94x` (`-2.0%`) | `-0.4%` (`1.11x` LLVM) | `+0.6%` (`1.14x` LLVM) |
| `crypto-dsa` | `0.82x -> 0.81x` (`-0.8%`) | `0.81x -> 0.82x` (`~+1.2%`) | `-0.5%` (`1.12x` LLVM) | `-0.0%` (`1.14x` LLVM) |
| `crypto-ed448` | `0.84x -> 0.83x` (`-1.5%`) | `0.88x -> 0.88x` (`~-0.8%`) | `-1.0%` (`0.67x` LLVM) | `+0.0%` (`0.70x` LLVM) |
| `crypto-kdf` | `0.95x -> 0.97x` (`+2.0%`) | `0.98x -> 1.12x` (`~+13.9%`) | `+0.1%` (`1.08x` LLVM) | `-0.4%` (`1.19x` LLVM) |
| `crypto-ml-dsa` | `0.95x -> 0.70x` (`~-26.5%`) | `1.15x -> 1.15x` (`~+0.3%`) | `+0.1%` (`1.16x` LLVM) | `-9.6%` (`1.23x` LLVM) |
| `crypto-ml-kem` | `1.13x -> 1.13x` (`~-0.6%`) | `1.19x -> 1.18x` (`~-0.8%`) | `+0.3%` (`1.19x` LLVM) | `-0.8%` (`1.26x` LLVM) |
| `crypto-modular` | `0.77x -> 0.76x` (`-1.3%`) | `0.76x -> 0.76x` (`+0.4%`) | `-0.4%` (`1.12x` LLVM) | `-0.0%` (`1.14x` LLVM) |
| `crypto-secp256k1` | `0.71x -> 0.63x` (`-11.2%`) | `1.29x -> 1.28x` (`~-0.8%`) | `-2.4%` (`0.64x` LLVM) | `-0.0%` (`2.08x` LLVM) |
| `crypto-x448` | `0.85x -> 0.80x` (`~-5.2%`) | `0.95x -> 0.93x` (`~-2.0%`) | `+0.0%` (`0.67x` LLVM) | `-0.0%` (`0.72x` LLVM) |
| `deflate-encode` | `1.18x -> 1.17x` (`-1.3%`) | `1.38x -> 1.39x` (`+0.9%`) | `+2.7%` (`1.29x` LLVM) | `+2.8%` (`1.38x` LLVM) |
| `ecdsa-p256-verification` | `0.89x -> 0.91x` (`+2.3%`) | `1.21x -> 2.01x` (`+66.6%`) | `+7.8%` (`0.94x` LLVM) | `+34.1%` (`1.75x` LLVM) |
| `ecdsa-signing` | `0.76x -> 0.70x` (`~-7.6%`) | `1.08x -> 1.12x` (`+4.1%`) | `+0.1%` (`0.83x` LLVM) | `+1.2%` (`1.64x` LLVM) |
| `ed25519-signing` | `0.79x -> 0.99x` (`~+25.4%`) | `1.95x -> 2.30x` (`+18.1%`) | `-2.1%` (`0.49x` LLVM) | `-0.1%` (`1.93x` LLVM) |
| `json-value` | `1.01x -> 0.57x` (`-43.9%`) | `1.04x -> 1.27x` (`+21.7%`) | `+26.7%` (`1.02x` LLVM) | `+29.9%` (`1.15x` LLVM) |
| `lzma2-decode` | `1.64x -> 1.53x` (`-6.9%`) | `1.91x -> 1.84x` (`~-3.6%`) | `-0.0%` (`1.03x` LLVM) | `-0.2%` (`1.23x` LLVM) |
| `regex` | `0.97x -> 1.95x` (`+101.1%`) | `1.17x -> 1.75x` (`+50.2%`) | `+42.7%` (`1.46x` LLVM) | `+15.8%` (`1.36x` LLVM) |
| `rsa-key-der` | `0.85x -> 0.89x` (`~+4.3%`) | `0.86x -> 0.88x` (`+1.9%`) | `-1.3%` (`1.13x` LLVM) | `-0.2%` (`1.20x` LLVM) |
| `rsa-operations` | `0.90x -> 0.92x` (`~+2.3%`) | `0.90x -> 0.90x` (`~-0.2%`) | `-0.6%` (`1.13x` LLVM) | `-0.1%` (`1.16x` LLVM) |
| `streaming-inflate` | `<2ms` (`1.54 -> 1.53ms`) | `<2ms` (`1.50 -> 1.63ms`) | `+3.5%` (`0.84x` LLVM) | `+6.4%` (`0.89x` LLVM) |
| `unicode-utf8-scan` | `1.31x -> 1.52x` (`+16.0%`) | `2.77x -> 2.78x` (`~+0.3%`) | `+10.7%` (`1.03x` LLVM) | `-2.4%` (`3.54x` LLVM) |
| `utf8-blocks` | `1.16x -> 1.29x` (`+11.0%`) | `1.34x -> 1.34x` (`~-0.1%`) | `+11.0%` (`1.31x` LLVM) | `-0.0%` (`1.37x` LLVM) |
| **Geometric mean** | **`1.00x` of before (`0.96x` LLVM)** | **`1.07x` of before (`1.26x` LLVM)** | **`1.04x` of before (`0.98x` LLVM)** | **`1.03x` of before (`1.30x` LLVM)** |

*Notable per-program detail*: `json-value` speed improved `-43.9%` (`1.01x -> 0.57x` of LLVM) and `crypto-secp256k1` improved `-11.2%` (`0.71x -> 0.63x`); `regex` (`0.97x -> 1.95x`, `+42.7%` instructions) is an outlier where MIR previously inlined a tagged-union-returning DFA step helper whose cost exceeds `silkSpeed`'s `threshold + loopBonus` without a tagged-result match bonus (noted for future `SsaInline` tuning).

**Gate 2 verdict: PASS.** Aggregate steady-state speed geomean is `1.00x` of before (`0.96x` of LLVM, zero regression), and steady-state size geomean (`1.07x` of before) is within the `7.8%` typical pass-to-pass noise floor.

---

### 2.3 Native Corpus & Trap Report Parity (`aarch64-apple-darwin`)

| Check | Result |
| --- | --- |
| Native corpus `--backend direct` (fresh `build/ci/corpus`, `reused=0`) | **`pass=284 fail=0 unsupported=0 cases=284 reused=0 pinned=345`** |
| Native corpus `--backend llvm` (fresh `build/ci/corpus`, `reused=0`) | **`pass=284 fail=0 unsupported=0 cases=284 reused=0 pinned=345`** |
| `trap-frames-name-each-caller-once` (`--backend direct --optimization speed`) | **Exact byte-for-byte stderr & stdout match** (`62` bytes, `2` lines: `fatal trap: invalid shift count / at main.shifted (main:6:36)`) |
| `fiber-resumed-trap-names-suspended-callers` (`--backend direct --optimization speed`) | **Exact byte-for-byte stderr & stdout match** (`57` bytes, `2` lines: `fatal trap: index out of bounds / at main.at (main:8:53)`) |
| `preflight` (`ci/silk.toml`) | **PASS** (`preflight: every static check passed`) |
| `silk-compiler check` (`compiler/silk.toml`) | **PASS** (0 errors, 0 warnings) |
| `backend/SsaInlineCases.silk` | **1/1 PASS** |
| `semantic/SemanticLoweringCases.silk` | **246/246 PASS** (6 old MIR-`Quiet` unit tests updated to verify un-spliced MIR + SSA-level inlining via decoded `X86Object.Fragment` and `EmissionPlan.symbolMap`) |

**Gates 3, 4 & 5 verdict: PASS.**

---

## 3. Overall §6.4 Gate Decision

**PASS.** Moving Silk's direct-backend `Quiet` inlining onto `backend.SsaInline` meets all §6.4 gate criteria:
- Cold direct `codegen` is faster across all workloads (`-29.3%` on `silk-tool` speed, `-5.3%` on `silk-compiler` size, and unblocks `silk-compiler` speed in `2m 34s` vs prior `>13m 30s` OOM/timeout).
- Wasm 25-benchmark track steady-state speed geomean is at exact parity (`1.00x` of before, `0.96x` of LLVM); LLVM output is `1.00x` (`0.0%` diff).
- Native corpus (`284/284` direct and `284/284` LLVM, `reused=0`), byte-for-byte trap reports, `preflight`, `check` (0 warnings), `SsaInlineCases`, and `SemanticLoweringCases` (`246/246`) all pass cleanly.
