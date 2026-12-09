# `vel` Language & Compiler — Session Handoff Report

**Date:** 2026-12-09  
**Repository:** `silk-lang/silk-lite` (`/Users/juliaortiz/Documents/dev.nosync/silk-projects/repos/silk-lite`)  
**Branch:** `main` (`origin/main` at `7155cfe`, backend Rounds 25–34)

---

## 1. Executive Summary & Current Git State

Milestones **S1 through S12** (`S12a`–`S12d`) of the `vel` language front end, compile-time static evaluation & CTFE, reflection & `static for`, reserved `stdlib/` modules (`mem`, `cli`, `schema`, `schema.json`, `machine`), `velc fmt` (`vel` & `C`) formatter, incremental module/interface/body caching pipeline, dual-backend lowering (`direct` AArch64/x86-64 + LLVM), runnable examples, and test/benchmark harness are complete and verified.

### Rebased `main` Commits & Working Tree
- `70835dd` — `vel: closures, fn(...) fat pointers, and Option/Result combinators (S9)`
- `127ec9f` — `vel: synchronous lazy effects, error trace, and explicit/Tag/ambient services (S10)`
- `8efe795` — `vel: static eval (S11a), std.* stdlib discovery, and GeneralAllocator`
- `7155cfe` — `vel: add Zig-style ArenaAllocator and allocator retention/preallocate utilities`
- *(Working tree)* — `S12` complete static eval (`S12a` slices/`const`/`const fn`/`StaticVec`/`StaticStr`/`static {}`/`static assert`/`VMIF v9`, `S12b` `FieldOf<T>`/`TagOf<E>`/progressive inference/`.rodata` tables, `S12c` `Type.*`/`TypeFieldInfo`/`TypeVariantInfo`/`static for` + `Format.silk` `S12` syntax updates, and `S12d` pure-library `std.cli`, `std.schema`, `std.schema.json`, `std.machine`) plus `velc fmt` / `velc format`.

*(Prior milestones on `main` include `S1`–`S5`, `S6` generics & `MonoCache`, `S7` prelude `Option`/`Result` & `try`, `S8` pipe `|>` & interfaces, `S9` closures, `S10` effects/services/brands, and `examples/`.)*

### Verification Baseline
- **`silk-compiler check`** (`compiler/`): exit `0` (`0` errors, `0` warnings).
- **`silk-compiler test --root src/lang/ModuleCases.silk`**: `21 passed, 0 failed` (`1` cached, `20` executed in `31,871 ms`; incl. `velAndCFormatter` `PASS 189 ms` across all 10 `stdlib/` files, `velStaticEvalCore` `PASS 1926 ms`, `velReflectionAndStaticFor` `PASS 1620 ms`, and `velStdStaticLibraries` `PASS 2569 ms` across `--backend=direct -O0`, `--backend=direct -O2`, and `--backend=llvm -O2`).
- **`silk-compiler build --release` & `velc fmt --check`**: `release/velc` builds cleanly (`exit 0`) and `./build/x86_64-unknown-linux-gnu/release/velc fmt --check` exits `0` on `stdlib/{cli/mod,schema/mod,schema/json,machine/mod}.vel`.
- **`silk-compiler task --stdlib ... bench-vel`** (`x86_64-unknown-linux-gnu`): `30/30 PASS`, `0` unnecessary misses, `61` modules (`213 ms` cold / `5 ms` warm no-op / `15–77 ms` feature & body edits; `-g` warm edit `66 ms`).
- **`compiler/src/c/` and `compiler/src/backend/` isolation:** Verified via `git diff --stat -- compiler/src/c/ compiler/src/backend/` (empty diff).

---

## 2. What Has Been Built (`S1`–`S12`)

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
| **S11a** | Static Eval, `stdlib/` Discovery & Allocators | Braced `static if` / `else static if` / `else` across 4 scopes (top-level, `struct`/`union`, `impl`/default `impl`, compound & statement scopes incl. generics), prelude `: u8` enums `TargetOs` & `TargetArch`, queries `Target.{os, arch, ptrSize, isLittleEndian, hosted}`, `Build.{optLevel, debugInfo, cfg("...")}`, `Type.{same, isInt, isSigned, isUnsigned, isFloat, isBool, isPtr, isStruct, isEnum}<...>()`, `compileError("...")`, cross-module `pub const` folding, `--stdlib` / `--cfg` flags (sorted & hashed into `modeHash`/`velNoOpKey`), reserved `std.*` namespace (`Config.STD_ROOT`) with auto-probing, `velMode = CStandard.C23`, and `std.os.mem`, `std.mem.{layout, allocator, system, general, arena}` |
| **S12** | Complete Static Eval, Reflection & Stdlib Libraries (`S12a`–`S12d`) | First-class 16B slices (`[]T`, `[]const T`, `str`, `[_]T`), range slicing (`s[lo..hi]`), coercions, `str ==`/`!=`, `.Variant`/`{...}` shorthands, `const fn` + `static {}` CTFE (`StaticVec<T>`, `StaticStr`, non-escaping `V0067`), `static assert`, dynamic `compileError`, `ModuleInterface` v9 (`P2` early cutoff on `pub const` values), checked meta-enums `FieldOf<T>`/`TagOf<E>` with progressive left-to-right generic call inference, `Type.tagOf` & `.rodata` `Type.fieldName`/`Type.variantName` tables, `static for` unrolling + `TypeFieldInfo`/`TypeVariantInfo` + `Type.{Elem, ErrType, fields, variants, field, isVariant, payload, initVariant}`, `Format.silk` `S12` formatting (`>`/`(` generic fns & `..` ranges), and pure-library `std.cli`, `std.schema`, `std.schema.json`, `std.machine` |

### Key Architectural Details (S8–S12)
- **Diagnostic Catalog (`compiler/src/lang/Diag.silk`):** `DiagCode` is `pub enum (u16) DiagCode` (avoiding Silk's default `u8` 256-variant cap). Catalog count is `288` (`V0001`–`V0068` for `vel`, adding `V0058` `CompileError`, `V0059` `InvalidStaticIfCond`, `V0060` `InvalidCompileQuery`, `V0061` `StdlibNotFound`, `V0062` `NonConstFnInStaticEval`, `V0063` `StaticEvalStepLimit`, `V0064` `StaticEvalRecursionLimit`, `V0065` `StaticEvalError`, `V0066` `VelStaticAssertFailed`, `V0067` `ComptimeOnlyTypeEscape`, `V0068` `InvalidStaticFor`; `C0001`–`C0220` for C).
- **C23 Default for `vel` (`compiler/src/lang/Driver.silk`):** `runVelCompileCommand` compiles `.vel` units using `velMode = LanguageMode { standard: CStandard.C23, gnuExtensions: opts.mode.gnuExtensions }` so `bool`, `true`, `false`, and `nullptr` are native without passing `-std=c23`, while `velc cc` and `Options.silk` remain untouched at GNU C17.
- **Module Interface & Cache Formats:** `MOD_IFACE_VERSION = 9` in `compiler/src/lang/ModuleInterface.silk` and `MAGIC_VEL_SCAN = 0x32534D56` (`VMS2`) in `compiler/src/lang/PersistCache.silk`. Serializes/hashes generics, interfaces/impls, `*dyn` and bounded-generic referenced `ExportedInterface` hashes (Step `4b-2`), closure fat-pointer provenance, `Effect` provenance, `ExportedTypeKind.Brand` wrapper types, `effect fn` metadata, ambient TLS slot / default method decls, file-scope `vel` `const` values/aggregates/slices for cross-module `pub const` folding & `P2` early cutoff, `const fn` template/dependency digests, and per-member namespace import usage (`ModuleGraph.silk`/`Driver.silk`); `CompileUnit.silk` records typedef/alias/interface identifier reads for `-O0` `BodyCache` soundness and qualifies TU-local ELF64 symbols via `qualifyX86LocalSymbols`.
- **Standard Library Discovery (`Config.STD_ROOT`, `ModuleGraph.silk`, `Driver.silk`):** `import std.<path>` routes exclusively to the configured `--stdlib <dir>` or auto-probed `stdlib/` directory (`lib/vel/stdlib`, ancestor `stdlib`, or CWD `stdlib`), never falling back to a project-local `std/` folder (`V0061` when stdlib root cannot be located; `V0002` when a submodule is missing inside an existing stdlib root).
- **Allocator Architecture (`stdlib/`):**
  - `std.os.mem`: OS `mmap`/`munmap`/`madvise` selected at compile time via `static if (Target.os / Target.arch)` (`4096` vs `16384` `PAGE_SIZE`).
  - `std.mem.layout` & `std.mem.allocator`: `Layout`, `AllocError`, `Allocator` interface (`alloc`, `allocZeroed`, `realloc`, `resizeInPlace`, `free`), and `pub` ZST-safe generic helpers (`create`, `createInit`, `destroy`, `allocArray`, `allocArrayZeroed`, `reallocArray`, `freeArray`).
  - `std.mem.system` & `std.mem.general`: `SystemAllocator` (`malloc`/`calloc`/`realloc`/`posix_memalign`/`free`) and `GeneralAllocator` (`2 MiB` aligned segments, `64 KiB` pages, `40` small size classes `8..=8192` with `129`-entry LUT, lock-free CAS `threadFree` remote free + `collectRemoteFrees`, contiguous `1..=8`-page medium runs with `freePageMask` bitmap `resizeInPlace`, `HugeHeader` doubly-linked list, `adviseFree`/`unmap` 1-segment hysteresis, `preallocate`/`releaseUnused`, and `--cfg allocChecks` `0xCD`/`0xDD` poisoning & live stats).
  - `std.mem.arena`: Zig-style `ArenaAllocator` backed by `*dyn Allocator` (`makeArena`, `makeArenaWithCapacity`, `reserve`), geometric chunk growth (`4096` default min chunk, arbitrary alignment slack handling), LIFO top `free`, top/shrink `resizeInPlace`, `reset` (`ResetMode.{FreeAll, RetainCapacity, RetainWithLimit(usize)}`, `resetRetainingCapacity`, `resetRetainingLimit`, `resetFreeAll`), `saveMark`/`restoreMark` (`ArenaMark`), introspection (`queryCapacity`, `queryUsed`, `queryRemaining`, `queryChunkCount`), `deinitArena`, and `--cfg allocChecks` `0xCD`/`0xDD` poisoning & live/reset counters.
- **Static-Eval Libraries (`stdlib/`):** Pure-library `std.cli` (`CliBuilder`/`CliSpec`, `--flag`, `--opt=val`, `-s`, positional args, auto `--help`, compile-time conflict/help checks), `std.schema` (`SchemaBuilder`/`Schema`, min/max int/len, required, wire alias, optional unwrapping), `std.schema.json` (zero-alloc reflection JSON serializer/deserializer with optional schema rules & validation errors), and `std.machine` (compile-time validated O(1) dense state-transition matrix + runtime transition/error helpers).
- **Zero-Cost Services Design:**
  - Explicit (`? Allocator`) and branded (`? Brand<.scratch, Allocator>`) services lower to hidden `*dyn` parameters in canonical sorted order.
  - `ambient interface Logger` + stateless `impl Logger { ... }` avoids dummy structs and avoids Silk's whole-program `AmbientTable` (`Intrinsic.ambientCount()`), keeping one module-owned 16-byte `SC_THREAD_LOCAL` slot (`__vel_ambient__<mod>__<Iface>`) per ambient interface so unrelated modules never recompile when new ambient interfaces are added.
  - `Effect.provide(&impl)` handles explicit, branded (`brand(.scratch, &arena)`), and ambient (`&memLog`) uniformly.
- **Cold-Path Error Trace:** Single error type `! E` with one `Effect.mapErr` combinator. Happy path (`Ok`) never touches TLS; `fail` resets and pushes frame `(file, line, kind=0)` and `Effect.mapErr` pushes `(file, line, kind=1)` to a fixed 16-frame (`264`-byte) TLS buffer `__vel_error_trace` defined in the `main` TU (`SC_EXTERN | SC_THREAD_LOCAL` in library TUs).
- **Darwin ARM64 Direct Backend TLS Fix:** In `compiler/src/backend/AArch64Emit.silk` (`ConstantForm.ThreadLocal`), `blr x17` (`_tlv_get_addr`) preserves `x1..x15`/`x19..x28` but clobbers `x0`, `x16` (`scratchGpCycle()`), and `x17`. Preserving `x16` alongside `x0` across the TLV call fixed paired `stp x15, x16, [x17]` stores when restoring ambient TLS slots.
- **Lossless `vel` + `C` Formatter (`compiler/src/lang/Format.silk`, `compiler/src/main.silk`):** Wired `velc fmt` and `velc format` (documented in `Driver.helpText()`) prior to toolchain probing. Tokenizes and formats `.vel`, `.c`, `.h`, and `.i` source files while preserving comments, string/char literals, numeric formats, and C preprocessor directives (`#include`/`#define`/conditionals), splitting `vel` nested `>>`/`>=`/`>>=` generic closers cleanly, formatting generic `fn` headers `fn foo<T>(...)` and slice/range `..` glues accurately, guaranteeing strict idempotence (`fmt(fmt(x)) == fmt(x)`), and supporting `--check`, `--stdout`, `--stdin` / `-`, `--lang=<vel|c|auto>` / `-x <vel|c>`, `--indent <N>`, `--tabs`, `--width <N>`, and `-h` / `--help`.

---

## 3. Repository & Key File Map

- **Compiler (`vel` + shared C23 core):** `compiler/src/lang/`
  - `Driver.silk`, `Format.silk`, `TokenStream.silk`, `ProjectSession.silk`, `ModuleGraph.silk`, `ModuleInterface.silk`, `BodyCache.silk`, `PersistCache.silk` — CLI orchestration, `velc fmt` formatter, token stream, graph, caching.
  - `Parser.silk`, `Stmt.silk`, `Scope.silk`, `Type.silk`, `ConstVal.silk`, `ConstEval.silk`, `StaticEval.silk`, `TypedTree.silk`, `Diag.silk` — frontend, CTFE evaluator, scoping, type arena, typed IR, diagnostics.
  - `Generics.silk`, `Interfaces.silk`, `Closures.silk`, `Effects.silk`, `Slices.silk` — `S6`/`S8`/`S9`/`S10`/`S12` semantic, reflection, slice, & canonical mangling subsystems.
  - `LowerSsa.silk`, `LowerData.silk`, `TargetLink.silk`, `CompileUnit.silk` — SSA/data lowering, synthetic lambda/effect thunks, direct/LLVM emission.
  - `ModuleCases.silk` — end-to-end multi-module compiler test suite (21 tests, `S1`–`S12`, `Brand`, realistic cache invalidation, `std.*`, `GeneralAllocator`, `ArenaAllocator`, `velAndCFormatter`, `velStaticEvalCore`, `velReflectionAndStaticFor`, `velStdStaticLibraries`).
  - `BenchVel.silk` — 30-scenario / 61-module incremental build benchmark (`vel` vs `velc cc` vs `clang+ninja`).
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

1. **NEVER modify `compiler/src/c/`** — `velc cc` is the C baseline and regression reference.
2. **Keep `vel` features gated (`self.velEnabled` / `velMode`):** plain C (`velc cc`) must keep treating `fn`, `match`, `try`, `interface`, `impl`, `dyn`, `move`, `ambient`, `effect`, `run`, `fail` as normal identifiers.
3. **Preserve incremental invariants (`P1`–`P7`, `M1`–`M6`, `I1`–`I7`, `V1`–`V5`, `N1`, `D1`):** never introduce whole-program recompilation triggers (such as whole-program ambient tables).
4. **`vel` code style:** `camelCase` for functions, locals, and struct fields (keep C ABI exceptions like `main` / `extern fn printf`).
5. **Dual-backend parity:** every feature and test must pass under `--backend=direct -O0`, `--backend=direct -O2`, and `--backend=llvm -O2`.

---

## 5. Build, Test, Benchmark & Example Commands

Run from `compiler/` inside `silk-lite` (adjust `silk` compiler & `--stdlib` paths if running in a cloud container):

```sh
# 1. Type & borrow check the compiler
silk-compiler check

# 2. Run all 21 vel language/compiler end-to-end tests
silk-compiler test --root src/lang/ModuleCases.silk

# 3. Build release velc binary
silk-compiler build --release

# 4. Run the 30-scenario / 61-module vel incremental benchmark
silk-compiler task --stdlib <silk-stdlib> bench-vel
```

Format `vel` and `C` files via `velc fmt` (`velc format`):
```sh
./build/<target>/release/velc fmt --check path/to/src
./build/<target>/release/velc fmt path/to/src
printf 'fn add(a:i32,b:i32)->i32{return a+b;}\n' | ./build/<target>/release/velc fmt --stdin --lang=vel
printf 'int add(int*a,int b){return *a+b;}\n' | ./build/<target>/release/velc fmt --stdin --lang=c
```

Run the examples with `velc` from the repository root (`stdlib/` auto-discovered):
```sh
./build/<target>/release/velc -O2 -o /tmp/vel-hello examples/hello/main.vel && /tmp/vel-hello
./build/<target>/release/velc --root examples/shapes -O2 -o /tmp/vel-shapes examples/shapes/main.vel && /tmp/vel-shapes
./build/<target>/release/velc --root examples/pipeline -O2 -o /tmp/vel-pipe examples/pipeline/main.vel && /tmp/vel-pipe
./build/<target>/release/velc --root examples/effects -O2 -o /tmp/vel-eff examples/effects/main.vel && /tmp/vel-eff
./build/<target>/release/velc -O2 -o /tmp/vel-alloc examples/allocator/main.vel && /tmp/vel-alloc
./build/<target>/release/velc -O2 --cfg allocChecks -o /tmp/vel-alloc-chk examples/allocator/main.vel && /tmp/vel-alloc-chk
```

---

## 6. Known Limitations & Minor Edges (`S10`–`S12`)

1. **Multi-word `Effect` / closure env lifetime:** Effect/closure envs `<= 8` bytes are passed by value inside the `env` pointer word; larger envs (multi-arg calls, large capture structs, combinator chains) currently reside on the creator's stack frame and must not outlive that frame (note when returning combinator-wrapped effects from helpers or `Effect.flatMap` closures).
2. **Out-of-scope explicit service method syntax (`Iface.m()`):** Currently reports `V0034` (`InvalidInterfaceReceiver`) instead of `V0056` (`ServiceNotInScope`); `Service.get<Iface>()` reports `V0056`.
3. **Implicit integer narrowing on `fail`:** `fail (i32)3` inside `! u8` narrows silently like C `return`.
4. **Block-scope string literal `:=` inference:** While file-scope `const S = "lit"` and `static {}` infer `str`, unannotated block-scope `s := "lit"` still infers C array/pointer decay unless annotated (`s: str = "lit"`).

---

## 7. Roadmap & Next Plans

- **Completed:** `S1`–`S10`, `S11a` (`static if`, `Target`/`Build`/`Type` queries, `std.os.mem`, `std.mem.*`), `velc fmt`/`format`, and `S12a`–`S12d` (slices, `const fn` CTFE, `FieldOf`/`TagOf`, `static for` reflection, `std.cli`, `std.schema`, `std.schema.json`, `std.machine`).

### Next Up: `S11b` — Cooperative Suspension & Fibers
- Keep `S10` non-suspending effects **100% zero-overhead** (no suspension state machine unless needed).
- Decide between:
  - **Stackful fibers** vs **per-module stackless coroutine state machines**, and
  - **Explicit vs inferred suspension** (e.g., `async` / `? Suspend` in signatures & interface methods so callers/interfaces know whether a call can suspend).
- **Fiber-safe ambient overrides (without a whole-program table):** Each `Effect.provide(&ambientImpl)` pushes a tiny stack-resident node `{ slotAddr, savedVal, prev }` onto the active fiber's intrusive override list; suspending/resuming a fiber only swaps active overrides (0 nodes = 0 work).

### Upcoming Language & Compiler Work
- **Future Borrow Checker & `unsafe` Gating:** Evolve `*Self`/`*const Self`, `*dyn`, closure ref captures, and stack `Effect` / closure envs toward checked references (`&T`/`&mut T`) and lifetime safety (with explicit allocator-backed escaping closures/effects), while moving raw C pointers/casts behind `unsafe`.
- **Incremental Fixups & Stdlib Growth:**
  - Emit `V0056` diagnostic for out-of-scope `Iface.m()`.
  - Expand `stdlib/` further on top of `S11a`/`S12` (`std.os.mem`, `std.mem.*`, `std.cli`, `std.schema`, `std.schema.json`, `std.machine`): collections, formatted I/O, and `Logger`.
