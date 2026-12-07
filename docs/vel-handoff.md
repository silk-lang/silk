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
- **`silk-compiler check`** (`165 modules`): exit `0` (`0` errors, `0` warnings; re-run post-rebase on `127ec9f`).
- **`silk-compiler test --root src/lang/ModuleCases.silk`**: `13 passed, 0 failed` (`velClosuresAndCombinators` `PASS 2370 ms`, `velEffectsAndServices` `PASS 2245 ms`; re-run post-rebase on `127ec9f`).
- **`silk-compiler task bench-vel --release`** (verified right before final backend Round 25–34 rebase on identical S1–S10 compiler): `22/22 PASS`, `0` unnecessary misses, `57` modules in `31 ms` cold / `0 ms` warm no-op / `5–6 ms` body-only edits.
- **`examples/{hello,shapes,pipeline,effects}/main.vel`** at both `-O0` and `-O2` with `release/silkc`: all 8 runs exit `0`.
- **`compiler/src/c/` diff vs `origin/main`:** empty (`0` changes; C baseline `silkc cc` remains strictly isolated).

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
| **S10** | Synchronous Lazy Effects & Services | `effect fn` (incl. generic), `effect { ... }`, direct `run` fast path + `run ... \|> Effect.*`, `fail`, single `! E` backed by `Result` + cold-path TLS `__vel_error_trace` (`Effect.traceLen/Line/Kind/File`), explicit services (`? Svc`), `Tag<.label, Iface>` + `withTag(.label, &impl)`, `ambient interface` + stateless `impl Iface { ... }` default + per-module TLS slot, unified `Effect.{provide, map, flatMap, mapErr, result}`, Darwin ARM64 `_tlv_get_addr` `x16` preservation fix in `AArch64Emit.silk` |

### Key Architectural Details (S8–S10)
- **Diagnostic Catalog (`compiler/src/lang/Diag.silk`):** `DiagCode` is `pub enum (u16) DiagCode` (avoiding Silk's default `u8` 256-variant cap). Catalog count is `276` (`V0001`–`V0056` for `vel`; `C0001`–`C0220` for C).
- **Module Interface Version:** `MOD_IFACE_VERSION = 6` in `compiler/src/lang/ModuleInterface.silk`. Serializes/hashes generics, interfaces/impls, closure fat-pointer provenance, `Effect` & `Tag<.label, Iface>` tags, `effect fn` metadata, and ambient TLS slot / default method decls.
- **Zero-Cost Services Design:**
  - Explicit (`? Allocator`) and tagged (`? Tag<.scratch, Allocator>`) services lower to hidden `*dyn` parameters in canonical sorted order.
  - `ambient interface Logger` + stateless `impl Logger { ... }` avoids dummy structs and avoids Silk's whole-program `AmbientTable` (`Intrinsic.ambientCount()`), keeping one module-owned 16-byte `SC_THREAD_LOCAL` slot (`__vel_ambient__<mod>__<Iface>`) per ambient interface so unrelated modules never recompile when new ambient interfaces are added.
  - `Effect.provide(&impl)` handles explicit, tagged (`withTag(.scratch, &arena)`), and ambient (`&memLog`) uniformly.
- **Cold-Path Error Trace:** Single error type `! E` with one `Effect.mapErr` combinator. Happy path (`Ok`) never touches TLS; `fail` resets and pushes frame `(file, line, kind=0)` and `Effect.mapErr` pushes `(file, line, kind=1)` to a fixed 16-frame (`264`-byte) TLS buffer `__vel_error_trace` defined in the `main` TU (`SC_EXTERN | SC_THREAD_LOCAL` in library TUs).
- **Darwin ARM64 Direct Backend TLS Fix:** In `compiler/src/backend/AArch64Emit.silk` (`ConstantForm.ThreadLocal`), `blr x17` (`_tlv_get_addr`) preserves `x1..x15`/`x19..x28` but clobbers `x0`, `x16` (`scratchGpCycle()`), and `x17`. Preserving `x16` alongside `x0` across the TLV call fixed paired `stp x15, x16, [x17]` stores when restoring ambient TLS slots.

---

## 3. Repository & Key File Map

- **Compiler (`vel` + shared C23 core):** `compiler/src/lang/`
  - `Driver.silk`, `ProjectSession.silk`, `ModuleGraph.silk`, `ModuleInterface.silk`, `BodyCache.silk`, `PersistCache.silk` — orchestration, graph, caching.
  - `Parser.silk`, `Stmt.silk`, `Scope.silk`, `Type.silk`, `TypedTree.silk`, `Diag.silk` — frontend, scoping, type arena, typed IR, diagnostics.
  - `Generics.silk`, `Interfaces.silk`, `Closures.silk`, `Effects.silk` — `S6`/`S8`/`S9`/`S10` semantic & canonical mangling subsystems.
  - `LowerSsa.silk`, `LowerData.silk`, `CompileUnit.silk` — SSA/data lowering, synthetic lambda/effect thunks, direct/LLVM emission.
  - `ModuleCases.silk` — end-to-end multi-module compiler test suite (13 tests, `S1`–`S10`).
  - `BenchVel.silk` — 22-scenario / 57-module incremental build benchmark (`vel` vs `silkc cc` vs `clang+ninja`).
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

# 2. Run all 13 vel language/compiler end-to-end tests
silk-compiler test --root src/lang/ModuleCases.silk

# 3. Build release silkc binary
silk-compiler build --release

# 4. Run the 22-scenario / 57-module vel incremental benchmark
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
2. **Module-qualified `typedef` to `Tag` call (`alloc.ScratchAlloc.alloc()`):** Currently fails lookup with `V0014`; selective import (`import alloc { ScratchAlloc }` then `ScratchAlloc.alloc()`) works cleanly.
3. **Out-of-scope explicit service method syntax (`Iface.m()`):** Currently reports `V0034` (`InvalidInterfaceReceiver`) instead of `V0056` (`ServiceNotInScope`); `Service.get<Iface>()` reports `V0056`.
4. **Implicit integer narrowing on `fail`:** `fail (i32)3` inside `! u8` narrows silently like C `return`.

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
  - Fix `alloc.ScratchAlloc.alloc()` qualified `Tag` typedef lookup and `V0056` diagnostic for out-of-scope `Iface.m()`.
  - Add `S8`/`S9`/`S10` modules/scenarios into `BenchVel.silk` to guard cold/warm incremental latency on interfaces, closures, and effects.
  - Standard library building blocks in `.vel`: slices (`[]T`), strings, standard `Allocator`/`Arena`, and `Logger`.
