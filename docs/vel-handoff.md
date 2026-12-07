# `vel` Language & Compiler — Session Handoff Report

**Date:** 2026-12-07  
**Repository:** `silk-lang/silk-lite` (`/Users/juliaortiz/Documents/dev.nosync/silk-projects/repos/silk-lite`)  
**Branch:** `main` (rebased cleanly onto `origin/main` `3d66684`, backend Rounds 25–34)

---

## 1. Executive Summary & Current Git State

Milestones **S1 through S10** of the `vel` language front end, incremental module/interface/body caching pipeline, dual-backend lowering (`direct` AArch64/x86-64 + LLVM), runnable examples, and test/benchmark harness are complete and verified.

### Rebased `main` Commits
- `70835dd` — `vel: closures, fn(...) fat pointers, and Option/Result combinators (S9)`
- `127ec9f` — `vel: synchronous lazy effects, error trace, and explicit/Tag/ambient services (S10)`
- *(Next commit)* — `docs: add vel S1-S10 handoff report and roadmap` (`docs/vel-handoff.md`)

*(Prior milestones on `main` include `S1`–`S5`, `S6` generics & `MonoCache`, `S7` prelude `Option`/`Result` & `try`, `S8` pipe `|>` & interfaces, and `examples/`.)*

### Verification Baseline
- **`silk-compiler check`** (`165 modules`): exit `0` (`0` errors, `0` warnings).
- **`silk-compiler test --root src/lang/ModuleCases.silk`**: `15 passed, 0 failed` (`velBrandTypes` `PASS 1234 ms`, `velClosuresAndCombinators` `PASS 1698 ms`, `velEffectsAndServices` `PASS 1565 ms`, `velRealisticFeatureCacheInvalidation` `PASS 1474 ms`).
- **`silk-compiler task bench-vel`** (dev `vel-bench` on `x86_64-unknown-linux-gnu`): `30/30 PASS`, `0` unnecessary misses, `61` modules (`152 ms` cold / `2 ms` warm no-op / `19–34 ms` body and single-module feature edits; `-g` warm edit `52 ms`).
- **`examples/{hello,shapes,pipeline,effects}/main.vel`** with `release/silkc` across `--backend=direct -O0`, `--backend=direct -O2`, and `--backend=llvm -O2`: all `12/12` runs exit `0`.
- **`compiler/src/c/` and `compiler/src/backend/` isolation:** `compiler/src/backend/` has `0` changes vs `HEAD`; `compiler/src/c/` touches only `CompileUnit.silk` for pure-C multi-TU ELF64 local-symbol qualification (`qualifyX86LocalSymbols`, mirroring `qualifyA64LocalSymbols`, per `AGENTS.md`; zero `vel`-specific features).

---

## 2. What Has Been Built (`S1`–`S10`)

| Milestone | Scope | Key Highlights |
|---|---|---|
| **S1–S3** | Module Graph, Visibility, `vel` Scalars | Extensionless `.vel` imports (`import a`, `pub import a { B }`), `ModuleInterface` binary cache, `P1`–`P7` early-cutoff hashing, modern scalars (`u8`..`u64`, `i8`..`i64`, `f32`, `f64`, `usize`, `isize`, `bool`), `-x vel`/`.vel` gating |
| **S4** | Modern Declarations & Types | `fn name(x: T) -> R`, `name: Type`, `:=` inference, `const`, prefix types (`*T`, `*const T`, `[N]T`, `[]T`, `*fn(...) -> R`), `pub struct`/`pub union` fields |
| **S5** | Tagged Enums & Exhaustive `match` | `enum E { Unit, Tuple(T), Struct { a: T } }`, explicit backing `: u8`, exhaustive `match` expression/statement, `.Variant` shorthand, `\|` patterns, `..` rest patterns |
| **S6** | Generics & `MonoCache` | `<T, ...>` on structs/unions/enums/typedefs/fns, structural monomorphization, diamond import unification, `MonoCache` reuse |
| **S7** | Prelude `Option`/`Result` & Prefix `try` | Built-in `Option<T>` & `Result<T, E>` injected under `Config.PRELUDE_MODULE`, prefix `try expr` unwrapping/early-return |
| **S8** | Pipe Operator `\|>` & Interfaces | Left-associative `x \|> f \|> g(a)`, `[pub] interface` (`*Self` / `*const Self` receivers), `impl Iface for Type`, `<T: Bound + ...>` generic bounds, `*dyn Iface` / `*const dyn Iface` fat-pointer dispatch |
| **S9** | First-Class Closures & Combinators | `fn(A) -> R` 16B closure fat pointers (`{ env, call }`), `\|...\|`, `\|\|`, contextual `move \|...\|`, ref capture default + `move` snapshot capture + nested bubbling, plain `fn`/`*fn` thunks, captureless `-> *fn`, progressive generic lambda inference, 9 prelude combinators (`Option.{map, flatMap, unwrapOr, unwrapOrElse}`, `Result.{map, flatMap, mapErr, unwrapOr, unwrapOrElse}`) |
| **S10** | Synchronous Lazy Effects & Services | `effect fn` (incl. generic), `effect { ... }`, direct `run` fast path + `run ... \|> Effect.*`, `fail`, single `! E` backed by `Result` + cold-path TLS `__vel_error_trace` (`Effect.traceLen/Line/Kind/File`), explicit services (`? Svc`), `Brand<.label, T>` + `brand(.label, e)` / `brand<T>(e)` (general zero-cost brands usable on any type & services), `ambient interface` + stateless `impl Iface { ... }` default + per-module TLS slot, unified `Effect.{provide, map, flatMap, mapErr, result}`, Darwin ARM64 `_tlv_get_addr` `x16` preservation fix in `AArch64Emit.silk` |

### Key Architectural Details (S8–S10)
- **Diagnostic Catalog (`compiler/src/lang/Diag.silk`):** `DiagCode` is `pub enum (u16) DiagCode` (avoiding Silk's default `u8` 256-variant cap). Catalog count is `277` (`V0001`–`V0057` for `vel`; `C0001`–`C0220` for C).
- **Module Interface & Cache Formats:** `MOD_IFACE_VERSION = 8` in `compiler/src/lang/ModuleInterface.silk` and `MAGIC_VEL_SCAN = 0x32534D56` (`VMS2`) in `compiler/src/lang/PersistCache.silk`. Serializes/hashes generics, interfaces/impls, `*dyn` and bounded-generic referenced `ExportedInterface` hashes (Step `4b-2`), closure fat-pointer provenance, `Effect` provenance, `ExportedTypeKind.Brand` wrapper types, `effect fn` metadata, ambient TLS slot / default method decls, and per-member namespace import usage (`ModuleGraph.silk`/`Driver.silk`); `CompileUnit.silk` records typedef/alias/interface identifier reads for `-O0` `BodyCache` soundness and qualifies TU-local ELF64 symbols via `qualifyX86LocalSymbols`.
- **Zero-Cost Services Design:**
  - Explicit (`? Allocator`) and branded (`? Brand<.scratch, Allocator>`) services lower to hidden `*dyn` parameters in canonical sorted order.
  - `ambient interface Logger` + stateless `impl Logger { ... }` avoids dummy structs and avoids Silk's whole-program `AmbientTable` (`Intrinsic.ambientCount()`), keeping one module-owned 16-byte `SC_THREAD_LOCAL` slot (`__vel_ambient__<mod>__<Iface>`) per ambient interface so unrelated modules never recompile when new ambient interfaces are added.
  - `Effect.provide(&impl)` handles explicit, branded (`brand(.scratch, &arena)`), and ambient (`&memLog`) uniformly.
- **Cold-Path Error Trace:** Single error type `! E` with one `Effect.mapErr` combinator. Happy path (`Ok`) never touches TLS; `fail` resets and pushes frame `(file, line, kind=0)` and `Effect.mapErr` pushes `(file, line, kind=1)` to a fixed 16-frame (`264`-byte) TLS buffer `__vel_error_trace` defined in the `main` TU (`SC_EXTERN | SC_THREAD_LOCAL` in library TUs).
- **Darwin ARM64 Direct Backend TLS Fix:** In `compiler/src/backend/AArch64Emit.silk` (`ConstantForm.ThreadLocal`), `blr x17` (`_tlv_get_addr`) preserves `x1..x15`/`x19..x28` but clobbers `x0`, `x16` (`scratchGpCycle()`), and `x17`. Preserving `x16` alongside `x0` across the TLV call fixed paired `stp x15, x16, [x17]` stores when restoring ambient TLS slots.

---

## 3. Repository & Key File Map

- **Compiler (`vel` + shared C23 core):** `compiler/src/lang/`
  - `Driver.silk`, `ProjectSession.silk`, `ModuleGraph.silk`, `ModuleInterface.silk`, `BodyCache.silk`, `PersistCache.silk` — orchestration, graph, caching.
  - `Parser.silk`, `Stmt.silk`, `Scope.silk`, `Type.silk`, `TypedTree.silk`, `Diag.silk` — frontend, scoping, type arena, typed IR, diagnostics.
  - `Generics.silk`, `Interfaces.silk`, `Closures.silk`, `Effects.silk` — `S6`/`S8`/`S9`/`S10` semantic & canonical mangling subsystems.
  - `LowerSsa.silk`, `LowerData.silk`, `CompileUnit.silk` — SSA/data lowering, synthetic lambda/effect thunks, direct/LLVM emission.
  - `ModuleCases.silk` — end-to-end multi-module compiler test suite (15 tests, `S1`–`S10`, `Brand`, realistic cache invalidation).
  - `BenchVel.silk` — 30-scenario / 61-module incremental build benchmark (`vel` vs `silkc cc` vs `clang+ninja`).
- **Backend fix:** `compiler/src/backend/AArch64Emit.silk` (lines ~2129–2172).
- **Documentation:** `docs/invariants.md`, `docs/vel-handoff.md` (this file).
- **Runnable Examples (camelCase):** `examples/`
  - `examples/README.md`
  - `examples/hello/main.vel`
  - `examples/shapes/{geo,shapes,main}.vel`
  - `examples/pipeline/{errors,stats,transforms,main}.vel`
  - `examples/effects/{log,alloc,config,main}.vel`

---

## 4. Hard Constraints & Conventions

1. **NEVER modify `compiler/src/c/`** — `silkc cc` is the C baseline and regression reference.
2. **Keep `vel` features gated (`self.velEnabled` / `velMode`):** plain C (`silkc cc`) must keep treating `fn`, `match`, `try`, `interface`, `impl`, `dyn`, `move`, `ambient`, `effect`, `run`, `fail` as normal identifiers.
3. **Preserve incremental invariants (`P1`–`P7`, `M1`–`M6`, `I1`–`I7`, `V1`–`V5`, `N1`, `D1`):** never introduce whole-program recompilation triggers (such as whole-program ambient tables).
4. **`vel` code style:** `camelCase` for functions, locals, and struct fields (keep C ABI exceptions like `main` / `extern fn printf`).
5. **Dual-backend parity:** every feature and test must pass under `--backend=direct -O0`, `--backend=direct -O2`, and `--backend=llvm -O2`.

---

## 5. Build, Test, Benchmark & Example Commands

Run from `compiler/` inside `silk-lite` (adjust `silk` compiler & `--stdlib` paths if running in a cloud container):

```sh
# 1. Type & borrow check the compiler
silk-compiler check

# 2. Run all 15 vel language/compiler end-to-end tests
silk-compiler test --root src/lang/ModuleCases.silk

# 3. Build release silkc binary
silk-compiler build --release

# 4. Run the 30-scenario / 61-module vel incremental benchmark
silk-compiler task bench-vel --release
```

*(Note: in this local workspace, commands use `/Users/juliaortiz/Documents/dev.nosync/silk-projects/repos/silk/build/aarch64-apple-darwin/release/silk-compiler --stdlib /Users/juliaortiz/Documents/dev.nosync/silk-projects/repos/silk/stdlib ...`.)*

Run the examples with `silkc`:
```sh
../build/<target>/release/silkc -O2 -o /tmp/vel-hello ../examples/hello/main.vel && /tmp/vel-hello
../build/<target>/release/silkc --root ../examples/shapes -O2 -o /tmp/vel-shapes ../examples/shapes/main.vel && /tmp/vel-shapes
../build/<target>/release/silkc --root ../examples/pipeline -O2 -o /tmp/vel-pipe ../examples/pipeline/main.vel && /tmp/vel-pipe
../build/<target>/release/silkc --root ../examples/effects -O2 -o /tmp/vel-eff ../examples/effects/main.vel && /tmp/vel-eff
```

---

## 6. Known Limitations & Minor Edges (`S10`)

1. **Multi-word `Effect` / closure env lifetime:** Effect/closure envs `<= 8` bytes are passed by value inside the `env` pointer word; larger envs (multi-arg calls, large capture structs, combinator chains) currently reside on the creator's stack frame and must not outlive that frame (note when returning combinator-wrapped effects from helpers or `Effect.flatMap` closures).
2. **Out-of-scope explicit service method syntax (`Iface.m()`):** Currently reports `V0034` (`InvalidInterfaceReceiver`) instead of `V0056` (`ServiceNotInScope`); `Service.get<Iface>()` reports `V0056`.
3. **Implicit integer narrowing on `fail`:** `fail (i32)3` inside `! u8` narrows silently like C `return`.

---

## 7. Roadmap & Next Plans

### Next Up: `S11` — Cooperative Suspension & Fibers
- Keep `S10` non-suspending effects **100% zero-overhead** (no suspension state machine unless needed).
- Decide between:
  - **Stackful fibers** vs **per-module stackless coroutine state machines**, and
  - **Explicit vs inferred suspension** (e.g., `async` / `? Suspend` in signatures & interface methods so callers/interfaces know whether a call can suspend).
- **Fiber-safe ambient overrides (without a whole-program table):** Each `Effect.provide(&ambientImpl)` pushes a tiny stack-resident node `{ slotAddr, savedVal, prev }` onto the active fiber's intrusive override list; suspending/resuming a fiber only swaps active overrides (0 nodes = 0 work).

### Upcoming Language & Compiler Work
- **Future Borrow Checker & `unsafe` Gating:** Evolve `*Self`/`*const Self`, `*dyn`, closure ref captures, and stack `Effect` / closure envs toward checked references (`&T`/`&mut T`) and lifetime safety (with explicit allocator-backed escaping closures/effects), while moving raw C pointers/casts behind `unsafe`.
- **Incremental Fixups & Polish:**
  - Emit `V0056` diagnostic for out-of-scope `Iface.m()`.
  - Standard library building blocks in `.vel`: slices (`[]T`), strings, standard `Allocator`/`Arena`, and `Logger`.
