# Historical Silk compiler handoff

This document records the state before self-hosting. For current source
locations, build commands and test gates, use the [compiler guide](../compiler/README.md).
The Silk implementation is available in Git history at `bootstrap-314876d`.

# `vel` Language & Compiler — Session Handoff Report

**Date:** 2026-12-09  
**Repository:** `silk-lang/silk-lite` (`/Users/juliaortiz/Documents/dev.nosync/silk-projects/repos/silk-lite`)  
**Branch:** `main` (`origin/main` at `7155cfe`, backend Rounds 25–34)

---

## 1. Executive Summary & Current Git State

Milestones **S1 through S12** (`S12a`–`S12d`) and the complete **Borrow Checker (`B1`–`B5` / `S13`)** of the `vel` language front end — checked references & lifetimes, partial-field borrows, auto-`Copy`/`owned`, NLL borrow checking, deterministic `Drop` elaboration, strict `unsafe` boundary, allocator-backed escaping closures & effects (`Closure.alloc`/`Effect.alloc`/`Effect.allocIn`), compile-time static evaluation & CTFE, reflection & `static for`, migrated `stdlib/` (`mem`, `cli`, `schema`, `schema.json`, `machine`) and `examples/`, `vel fmt` (`vel` & `C`) formatter, `ModuleInterface` v10 incremental caching pipeline, dual-backend lowering (`direct` AArch64/x86-64 + LLVM), and test/benchmark harness — are complete and verified.

### Rebased `main` Commits & Working Tree
- `70835dd` — `vel: closures, fn(...) fat pointers, and Option/Result combinators (S9)`
- `127ec9f` — `vel: synchronous lazy effects, error trace, and explicit/Tag/ambient services (S10)`
- `8efe795` — `vel: static eval (S11a), std.* stdlib discovery, and GeneralAllocator`
- `7155cfe` — `vel: add Zig-style ArenaAllocator and allocator retention/preallocate utilities`
- *(Working tree)* — `S12` complete static eval (`S12a`–`S12d`) + `vel fmt` / `vel format` + **`B1`–`B5` Borrow Checker (`S13`)**: single-pass `.vel` lexer (`TK_VEL_LIFETIME` `'a` lifetimes & C23 `1'000` digit separators), `TypeKind.Ref`/`TypeKind.LifetimeApp`/`BorrowSigSummary` (zero lifetime monomorphization), `BorrowCheck.silk` (bitset NLL, Polonius early-return, two-phase & auto-reborrow, cursor loops, multi-lifetime structs, `Self.{...}` partial borrows, `L_env` escape check), `LowerSsa.silk` `Drop` elaboration & `__vel_drop__<T>` glue + escaping `Closure.alloc`/`Effect.alloc`/`Effect.allocIn`, `ModuleInterface` v10 + `BodyIfaceRead` + transitive tag reads, strict `unsafe` default (`V0069`–`V0084`), and full `stdlib/` + `examples/` + `BenchVel` + `ModuleCases` migration.

*(Prior milestones on `main` include `S1`–`S5`, `S6` generics & `MonoCache`, `S7` prelude `Option`/`Result` & `try`, `S8` pipe `|>` & interfaces, `S9` closures, `S10` effects/services/brands, and `examples/`.)*

### Verification Baseline
- **`silk check`** (`compiler/`): exit `0` (`0` errors, `0` warnings across all `169` modules).
- **`silk test --root src/lang/ModuleCases.silk`**: `24 passed, 0 failed` under strict `unsafe` across `--backend=direct -O0`, `--backend=direct -O2`, and `--backend=llvm -O2` (including `velBorrowCheckCore`, `velDropElaboration`, and `velBorrowIncrementalSoundness`).
- **`silk build --release` & `vel fmt --check`**: `release/vel` builds cleanly (`exit 0`), all 5 `examples/` build and exit `0` across `direct -O0`/`-O2` & `llvm -O2`, and `vel fmt --check` exits `0` on all 10 `stdlib/` and all 13 `examples/` `.vel` files.
- **`silk task bench-vel`** (`x86_64-unknown-linux-gnu`): `30/30 PASS` under strict `unsafe`, `0` unnecessary misses, `61` modules.
- **`compiler/src/c/` and `compiler/src/backend/` isolation:** Verified via `git diff --stat -- compiler/src/c/ compiler/src/backend/` (empty diff).

---

## 2. What Has Been Built (`S1`–`S13` / `B1`–`B5`)

| Milestone | Scope | Key Highlights |
|---|---|---|
| **S1–S3** | Module Graph, Visibility, `vel` Scalars | Extensionless `.vel` imports (`import a`, `pub import a { B }`), `ModuleInterface` binary cache, `P1`–`P7` early-cutoff hashing, modern scalars (`u8`..`u64`, `i8`..`i64`, `f32`, `f64`, `usize`, `isize`, `bool`), `-x vel`/`.vel` gating |
| **S4** | Modern Declarations & Types | `fn name(x: T) -> R`, `name: Type`, `:=` inference, `const`, prefix types (`*T`, `*const T`, `[N]T`, `[]T`, `*fn(...) -> R`), `pub struct`/`pub union` fields |
| **S5** | Tagged Enums & Exhaustive `match` | `enum E { Unit, Tuple(T), Struct { a: T } }`, explicit backing `: u8`, exhaustive `match` expression/statement, `.Variant` shorthand, `\|` patterns, `..` rest patterns |
| **S6** | Generics & `MonoCache` | `<T, ...>` on structs/unions/enums/typedefs/fns, structural monomorphization, diamond import unification, `MonoCache` reuse |
| **S7** | Prelude `Option`/`Result` & Prefix `try` | Built-in `Option<T>` & `Result<T, E>` injected under `Config.PRELUDE_MODULE`, prefix `try expr` unwrapping/early-return |
| **S8** | Pipe Operator `\|>` & Interfaces | Left-associative `x \|> f \|> g(a)`, `[pub] interface` (`&mut Self` / `&Self` / `&mut Self.{...}` receivers), `impl Iface for Type`, `<T: Bound + ...>` generic bounds, `&mut dyn Iface` / `&dyn Iface` fat-pointer dispatch |
| **S9** | First-Class Closures & Combinators | `fn(A) -> R` / `mut fn(A) -> R` 16B closure fat pointers (`{ env, call }`), `\|...\|`, `\|\|`, contextual `move \|...\|`, checked ref capture (`&T`/`&mut T`) + `move` snapshot capture + nested bubbling, plain `fn`/`*fn` thunks, captureless `-> *fn`, progressive generic lambda inference, 9 prelude combinators (`Option.{map, flatMap, unwrapOr, unwrapOrElse}`, `Result.{map, flatMap, mapErr, unwrapOr, unwrapOrElse}`) |
| **S10** | Synchronous Lazy Effects & Services | `effect fn` (incl. generic), `effect { ... }`, direct `run` fast path + `run ... \|> Effect.*`, `fail`, single `! E` backed by `Result` + cold-path TLS `__vel_error_trace` (`Effect.traceLen/Line/Kind/File`), explicit services (`? Svc`), `Brand<.label, T>` + `brand(.label, e)` / `brand<T>(e)` (general zero-cost brands usable on any type & services), `ambient interface` + stateless `impl Iface { ... }` default + per-module TLS slot, unified `Effect.{provide, map, flatMap, mapErr, result}`, Darwin ARM64 `_tlv_get_addr` `x16` preservation fix in `AArch64Emit.silk` |
| **S11a** | Static Eval, `stdlib/` Discovery & Allocators | Braced `static if` / `else static if` / `else` across 4 scopes (top-level, `struct`/`union`, `impl`/default `impl`, compound & statement scopes incl. generics), prelude `: u8` enums `TargetOs` & `TargetArch`, queries `Target.{os, arch, ptrSize, isLittleEndian, hosted}`, `Build.{optLevel, debugInfo, cfg("...")}`, `Type.*` queries, `compileError("...")`, cross-module `pub const` folding, `--stdlib` / `--cfg` flags (sorted & hashed into `modeHash`/`velNoOpKey`), reserved `std.*` namespace (`Config.STD_ROOT`) with auto-probing, `velMode = CStandard.C23`, and `std.os.mem`, `std.mem.{layout, allocator, system, general, arena}` |
| **S12** | Complete Static Eval, Reflection & Stdlib Libraries (`S12a`–`S12d`) | First-class 16B slices (`[]T`, `[]const T`, `str`, `[_]T`), range slicing (`s[lo..hi]`), coercions, `str ==`/`!=`, `.Variant`/`{...}` shorthands, `const fn` + `static {}` CTFE (`StaticVec<T>`, `StaticStr`, non-escaping `V0067`), `static assert`, dynamic `compileError`, `ModuleInterface` `pub const` `P2` early cutoff, checked meta-enums `FieldOf<T>`/`TagOf<E>` with progressive left-to-right generic call inference, `Type.tagOf` & `.rodata` `Type.fieldName`/`Type.variantName` tables, `static for` unrolling + `TypeFieldInfo`/`TypeVariantInfo` + `Type.{Elem, ErrType, fields, variants, field, isVariant, payload, initVariant}`, `Format.silk` `S12` formatting, and pure-library `std.cli`, `std.schema`, `std.schema.json`, `std.machine` |
| **S13 (`B1`–`B5`)** | Borrow Checker, Lifetimes, `Drop`, Strict `unsafe` & Escaping Closures/Effects | Single-pass `.vel` lexer (`TK_VEL_LIFETIME` `'a` lifetimes, C23 `1'000` digit seps, zero `c/` edits); checked `&['a] [mut] T`, `&&T`, `&['a] [mut] [T]`, `str<'a>`, `&['a] [mut] dyn`, `&mut Self.{...}`, `Effect<'b, ...>`, `mut fn`; cycle-safe auto-`Copy`/`owned`/`Drop`/`isZeroable`; zero lifetime monomorphization (`TypeKind.LifetimeApp`); `BorrowCheck.silk` 3-pass bitset NLL (Polonius early-return, two-phase & auto-reborrow, cursor loops, multi-lifetime structs, `**pp = &local`, `mayInit` drop-guard liveness, loop back-edge conflict, `L_env` escape check, O(1) trivial-fn fast path, `BodyCache`-miss only); `LowerSsa` deduplicated `__vel_drop__<T>` LIFO drop glue, dynamic flags, partial-move field drops, overwrite drops (never on raw `*T`), `unsafe Mem.dropInPlace<T>`, inline 8B `move` envs, and `Closure.alloc`/`Effect.alloc`/`Effect.allocIn` (`HeapClosure`/`HeapEffect`); `ModuleInterface` v10 + `BodyIfaceRead` + transitive tag reads; `V0069`–`V0084`; strict `unsafe` default with 100% migrated `stdlib/` (incl. `ArenaAllocator<'a>.allocSlice`), `examples/`, `BenchVel`, and `ModuleCases` |

### Key Architectural Details (S8–S13)
- **Diagnostic Catalog (`compiler/src/lang/Diag.silk`):** `DiagCode` is `pub enum (u16) DiagCode` (avoiding Silk's default `u8` 256-variant cap). Catalog count is `304` (`V0001`–`V0084` for `vel`, adding `V0069`–`V0084` `VEL-B` borrow/lifetime/drop/unsafe diagnostics; `C0001`–`C0220` for C).
- **C23 Default & Strict `unsafe` for `vel` (`compiler/src/lang/Driver.silk`, `compiler/src/lang/Options.silk`):** `runVelCompileCommand` compiles `.vel` units using `velMode = LanguageMode { standard: CStandard.C23, gnuExtensions: opts.mode.gnuExtensions }` with checked references and strict `unsafe` gating, while `vel cc` remains untouched at GNU C17.
- **Module Interface & Cache Formats:** `MOD_IFACE_VERSION = 10` in `compiler/src/lang/ModuleInterface.silk`, `MAGIC_L4 = "CCL5"`, `MAGIC_VEL_SCAN = "VMS3"`, `vel-frag-v2:` in `compiler/src/lang/PersistCache.silk`, and `vel-body-v2` in `compiler/src/lang/CompileUnit.silk` (C baseline `c-body-tokens-v1` untouched). Serializes/hashes `ExportedTypeKind.{Ref, LifetimeApp}`, `BorrowSigSummary`, `isUnsafe`, `isOwned`, `hasOwnDropImpl`, `dropMethodLinkSymbol`, `isCopy`/`hasDrop`/`isZeroable`, `lifetimeParamCount`, `fieldLifetimeParams`, `dynIsRef`, `isClosureMut`, `BodyIfaceRead` (invalidating `&dyn` interface signature changes), transitive struct/enum tag reads, and `ScopeTable.updateTagContentDigest` for late `impl Drop`.
- **Standard Library Discovery (`Config.STD_ROOT`, `ModuleGraph.silk`, `Driver.silk`):** `import std.<path>` routes exclusively to the configured `--stdlib <dir>` or auto-probed `stdlib/` directory (`lib/vel/stdlib`, ancestor `stdlib`, or CWD `stdlib`), never falling back to a project-local `std/` folder (`V0061` when stdlib root cannot be located; `V0002` when a submodule is missing inside an existing stdlib root).
- **Allocator Architecture (`stdlib/`):**
  - `std.os.mem`: OS `mmap`/`munmap`/`madvise` (`pub unsafe fn`) selected at compile time via `static if (Target.os / Target.arch)` (`4096` vs `16384` `PAGE_SIZE`).
  - `std.mem.layout` & `std.mem.allocator`: `Layout`, `AllocError`, `Allocator` interface (`self: &mut Self`; safe `alloc`/`allocZeroed`, `unsafe fn` `realloc`/`resizeInPlace`/`free`), and `pub` ZST-safe generic helpers (`create`, `createInit`, `unsafe destroy` calling `Mem.dropInPlace<T>`, `allocArray`, `allocArrayZeroed`, `unsafe reallocArray`, `unsafe freeArray`) taking `&mut dyn Allocator`.
  - `std.mem.system` & `std.mem.general`: `SystemAllocator` and `pub owned struct GeneralAllocator` (with idempotent `impl Drop`, internal `unsafe` slab/segment/page/huge management, `preallocate`/`releaseUnused`, and `--cfg allocChecks` poisoning & live stats).
  - `std.mem.arena`: `pub owned struct ArenaAllocator<'a>` backed by `&'a mut dyn Allocator` with idempotent `impl<'a> Drop`, geometric chunk growth, LIFO top `free`, `resizeInPlace`, `reset` (`ResetMode.{FreeAll, RetainCapacity, RetainWithLimit(usize)}`), `saveMark`/`restoreMark`, borrow-safe `allocSlice<'a, 'b, T>(self: &'b mut ArenaAllocator<'a>, ...)` tying slice lifetime `'b` to the arena, and `--cfg allocChecks`.
- **Static-Eval Libraries (`stdlib/`):** 100% safe (zero `unsafe`) pure-library `std.cli`, `std.schema`, `std.schema.json` (`JsonWriter<'a>`, `JsonParser<'a>`), and `std.machine`.
- **Zero-Cost Services Design:**
  - Explicit (`? Allocator`) and branded (`? Brand<.scratch, Allocator>`) services lower to hidden `&mut dyn` / `&dyn` parameters in canonical sorted order.
  - `ambient interface Logger` + stateless `impl Logger { ... }` avoids dummy structs and avoids Silk's whole-program `AmbientTable` (`Intrinsic.ambientCount()`), keeping one module-owned 16-byte `SC_THREAD_LOCAL` slot (`__vel_ambient__<mod>__<Iface>`) per ambient interface so unrelated modules never recompile when new ambient interfaces are added.
  - `Effect.provide(&mut impl)` handles explicit, branded (`brand(.scratch, &mut arena)`), and ambient (`&mut memLog`) uniformly, with NLL releasing `&mut impl` right after `run`.
- **Cold-Path Error Trace:** Single error type `! E` with one `Effect.mapErr` combinator. Happy path (`Ok`) never touches TLS; `fail` resets and pushes frame `(file, line, kind=0)` and `Effect.mapErr` pushes `(file, line, kind=1)` to a fixed 16-frame (`264`-byte) TLS buffer `__vel_error_trace` defined in the `main` TU (`SC_EXTERN | SC_THREAD_LOCAL` in library TUs).
- **Darwin ARM64 Direct Backend TLS Fix:** In `compiler/src/backend/AArch64Emit.silk` (`ConstantForm.ThreadLocal`), `blr x17` (`_tlv_get_addr`) preserves `x1..x15`/`x19..x28` but clobbers `x0`, `x16` (`scratchGpCycle()`), and `x17`. Preserving `x16` alongside `x0` across the TLV call fixed paired `stp x15, x16, [x17]` stores when restoring ambient TLS slots.
- **Lossless `vel` + `C` Formatter (`compiler/src/lang/Format.silk`, `compiler/src/main.silk`):** Wired `vel fmt` and `vel format` (documented in `Driver.helpText()`) prior to toolchain probing. Tokenizes and formats `.vel`, `.c`, `.h`, and `.i` source files while preserving comments, string/char literals, numeric formats, C23 digit separators, `'a` lifetimes, `&&T`/`&'a [u8]`/`&mut Self.{a, b}`/`unsafe`/`owned`/`Effect<'b, ...>` syntax, and C preprocessor directives, guaranteeing strict idempotence (`fmt(fmt(x)) == fmt(x)`), and supporting `--check`, `--stdout`, `--stdin` / `-`, `--lang=<vel|c|auto>` / `-x <vel|c>`, `--indent <N>`, `--tabs`, `--width <N>`, and `-h` / `--help`.

---

## 3. Repository & Key File Map

- **Compiler (`vel` + shared C23 core):** `compiler/src/lang/`
  - `Driver.silk`, `Format.silk`, `TokenStream.silk`, `ProjectSession.silk`, `ModuleGraph.silk`, `ModuleInterface.silk`, `BodyCache.silk`, `PersistCache.silk` — CLI orchestration, `vel fmt` formatter, single-pass `.vel` token stream, graph, v10 caching.
  - `Parser.silk`, `Stmt.silk`, `Scope.silk`, `Type.silk`, `BorrowCheck.silk`, `ConstVal.silk`, `ConstEval.silk`, `StaticEval.silk`, `TypedTree.silk`, `Diag.silk` — frontend, borrow checker (`B1`–`B5`), CTFE evaluator, scoping, type arena, typed IR, `V0001`–`V0084` diagnostics.
  - `Generics.silk`, `Interfaces.silk`, `Closures.silk`, `Effects.silk`, `Slices.silk` — `S6`/`S8`/`S9`/`S10`/`S12`/`S13` semantic, reflection, slice, & canonical mangling subsystems.
  - `LowerSsa.silk`, `LowerData.silk`, `TargetLink.silk`, `CompileUnit.silk` — SSA/data lowering, `Drop` glue & escaping heap closure/effect lowering, direct/LLVM emission.
  - `ModuleCases.silk` — end-to-end multi-module compiler test suite (24 tests, `S1`–`S13` / `B1`–`B5`, `Brand`, realistic cache invalidation, `std.*`, `GeneralAllocator`, `ArenaAllocator`, `velAndCFormatter`, `velStaticEvalCore`, `velReflectionAndStaticFor`, `velStdStaticLibraries`, `velBorrowCheckCore`, `velDropElaboration`, `velBorrowIncrementalSoundness`).
  - `BenchVel.silk` — 30-scenario / 61-module incremental build benchmark (`vel` vs `vel cc` vs `clang+ninja`).
- **Standard Library (`stdlib/`):**
  - `stdlib/os/mem.vel` (`std.os.mem`), `stdlib/mem/layout.vel` (`std.mem.layout`), `stdlib/mem/allocator.vel` (`std.mem.allocator`), `stdlib/mem/system.vel` (`std.mem.system`), `stdlib/mem/general.vel` (`std.mem.general`), `stdlib/mem/arena.vel` (`std.mem.arena`), `stdlib/cli/mod.vel` (`std.cli`), `stdlib/schema/mod.vel` (`std.schema`), `stdlib/schema/json.vel` (`std.schema.json`), `stdlib/machine/mod.vel` (`std.machine`).
- **Backend fix:** `compiler/src/backend/AArch64Emit.silk` (lines ~2129–2172; clean relative to HEAD).
- **Documentation:** `docs/invariants.md`, `docs/vel-handoff.md` (this file).
- **Runnable Examples (camelCase):** `examples/`
  - `examples/README.md`
  - `examples/hello/main.vel`
  - `examples/shapes/{geo,shapes,main}.vel`
  - `examples/pipeline/{errors,stats,transforms,main}.vel`
  - `examples/effects/{log,alloc,config,main}.vel`
  - `examples/allocator/main.vel`

---

## 4. Hard Constraints & Conventions

1. **NEVER modify `compiler/src/c/`** — `vel cc` is the C baseline and regression reference.
2. **Keep `vel` features gated (`self.velEnabled` / `velMode`):** plain C (`vel cc`) must keep treating `fn`, `match`, `try`, `interface`, `impl`, `dyn`, `move`, `ambient`, `effect`, `run`, `fail`, `unsafe`, `mut`, `owned` as normal identifiers.
3. **Preserve incremental invariants (`P1`–`P7`, `M1`–`M6`, `I1`–`I7`, `V1`–`V5`, `N1`, `D1`):** never introduce whole-program recompilation triggers (such as whole-program ambient tables).
4. **`vel` code style:** `camelCase` for functions, locals, and struct fields (keep C ABI exceptions like `main` / `extern fn printf`).
5. **Dual-backend parity:** every feature and test must pass under `--backend=direct -O0`, `--backend=direct -O2`, and `--backend=llvm -O2`.

---

## 5. Build, Test, Benchmark & Example Commands

Run from `compiler/` inside `silk-lite` (adjust `silk` compiler & `--stdlib` paths if running in a cloud container):

```sh
# 1. Type & borrow check the compiler
silk check

# 2. Run all 24 vel language/compiler end-to-end tests
silk test --root src/lang/ModuleCases.silk

# 3. Build release vel binary
silk build --release

# 4. Run the 30-scenario / 61-module vel incremental benchmark
silk task bench-vel
```

Format `vel` and `C` files via `vel fmt` (`vel format`):
```sh
./build/<target>/release/vel fmt --check path/to/src
./build/<target>/release/vel fmt path/to/src
printf 'fn add(a:i32,b:i32)->i32{return a+b;}\n' | ./build/<target>/release/vel fmt --stdin --lang=vel
printf 'int add(int*a,int b){return *a+b;}\n' | ./build/<target>/release/vel fmt --stdin --lang=c
```

Run the examples with `vel` from the repository root (`stdlib/` auto-discovered):
```sh
./build/<target>/release/vel -O2 -o /tmp/vel-hello examples/hello/main.vel && /tmp/vel-hello
./build/<target>/release/vel --root examples/shapes -O2 -o /tmp/vel-shapes examples/shapes/main.vel && /tmp/vel-shapes
./build/<target>/release/vel --root examples/pipeline -O2 -o /tmp/vel-pipe examples/pipeline/main.vel && /tmp/vel-pipe
./build/<target>/release/vel --root examples/effects -O2 -o /tmp/vel-eff examples/effects/main.vel && /tmp/vel-eff
./build/<target>/release/vel -O2 -o /tmp/vel-alloc examples/allocator/main.vel && /tmp/vel-alloc
./build/<target>/release/vel -O2 --cfg allocChecks -o /tmp/vel-alloc-chk examples/allocator/main.vel && /tmp/vel-alloc-chk
```

---

## 6. Known Limitations & Minor Edges (`S10`–`S13`)

1. **Out-of-scope explicit service method syntax (`Iface.m()`):** Currently reports `V0034` (`InvalidInterfaceReceiver`) instead of `V0056` (`ServiceNotInScope`); `Service.get<Iface>()` reports `V0056`.
2. **Implicit integer narrowing on `fail`:** `fail (i32)3` inside `! u8` narrows silently like C `return`.
3. **Block-scope string literal `:=` inference:** While file-scope `const S = "lit"` and `static {}` infer `str`, unannotated block-scope `s := "lit"` still infers C array/pointer decay unless annotated (`s: str = "lit"`).
4. **Single-active-slice safe `ArenaAllocator.allocSlice`:** `allocSlice` ties the returned slice lifetime `'b` to `&'b mut ArenaAllocator<'a>`, preventing concurrent safe `allocSlice` calls without interior mutability (`UnsafeCell`); callers can split slices or use `allocArray` inside `unsafe`.

*(Previously Known Limitation #1 — multi-word `Effect`/closure stack-env escape — is now statically enforced via `L_env` (`V0077`) and solved with `Closure.alloc` / `Effect.alloc` / `Effect.allocIn`.)*

---

## 7. Roadmap & Next Plans

- **Completed:** `S1`–`S10`, `S11a` (`static if`, `Target`/`Build`/`Type` queries, `std.os.mem`, `std.mem.*`), `vel fmt`/`format`, `S12a`–`S12d` (slices, `const fn` CTFE, `FieldOf`/`TagOf`, `static for` reflection, `std.cli`, `std.schema`, `std.schema.json`, `std.machine`), and **`S13` / `B1`–`B5`** (checked references, lifetimes, partial borrows, auto-`Copy`/`owned`, NLL borrow checker, deterministic `Drop` elaboration, strict `unsafe` boundary, escaping `Closure.alloc`/`Effect.alloc`/`Effect.allocIn`, and full `stdlib/`/`examples/`/`BenchVel`/`ModuleCases` migration).

### Next Up: `S11b` — Cooperative Suspension & Fibers
- Keep `S10` non-suspending effects **100% zero-overhead** (no suspension state machine unless needed).
- Decide between:
  - **Stackful fibers** vs **per-module stackless coroutine state machines**, and
  - **Explicit vs inferred suspension** (e.g., `async` / `? Suspend` in signatures & interface methods so callers/interfaces know whether a call can suspend).
- **Fiber-safe ambient overrides (without a whole-program table):** Each `Effect.provide(&mut ambientImpl)` pushes a tiny stack-resident node `{ slotAddr, savedVal, prev }` onto the active fiber's intrusive override list; suspending/resuming a fiber only swaps active overrides (0 nodes = 0 work).

### Upcoming Language & Compiler Work
- **Incremental Fixups & Stdlib Growth:**
  - Emit `V0056` diagnostic for out-of-scope `Iface.m()`.
  - Expand `stdlib/` further on top of `S11a`/`S12`/`S13`: collections (`Vec<T>`, `HashMap<K, V>` with `Drop`), formatted I/O, and `Logger`.
