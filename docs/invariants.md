# `vel` Language & Compiler Invariants

`vel` evolves from C toward a modern language without sacrificing compilation speed or incrementality. Every invariant below is a normative contract checked against the untouched baseline C compiler (`compiler/src/c/`, invoked via `silkc cc`).

> **Zero preprocessor in `.vel` code:** Because the C preprocessor will be replaced by the module system and static evaluation, all `.vel` source files, tests, and benchmarks avoid preprocessor directives (`#include`, `#define`, `#if`).

---

## Naming (`N1`)

- **`N1` — Single source of naming constants.** All language-identity strings live in one constants module (`lang.Config`) and are never hardcoded elsewhere in `compiler/src/lang/`:
  - Codename: `"vel"`
  - Source file extension: `".vel"`
  - Directory module entry file: `"mod.vel"`
  - Cache namespace: `"vel"`
  - Symbol mangling prefix: `"vel_"`

---

## Discovery, Identity & Resolution (`M1`–`M6`)

- **`M1` — Reachability-only discovery.** The compiler discovers source files strictly by following `import` statements starting from the entry module. Unreachable files are never `stat`'d, read, parsed, cached, or watched; directory globbing is forbidden. Creating, editing, or deleting an unreachable file has zero observable effect on build output, diagnostics, or cache keys.
- **`M2` — Canonical module identity.** Every module has a unique dot-separated canonical path `a.b.c` anchored to a single root (`--root`, defaulting to the entry file's directory; later package roots). Each segment must be a valid identifier. Relative imports (`.` / `..`) and path traversal are forbidden.
- **`M3` — Unambiguous file mapping.** A canonical module path `a.b` maps to either `<root>/a/b.vel` or `<root>/a/b/mod.vel`:
  - If both exist → hard compile error.
  - If neither exists → hard compile error.
  - Exact on-disk filename casing must match the module path even on case-insensitive filesystems (e.g. macOS APFS).
- **`M4` — Strict DAG.** The module import graph must be acyclic. Any import cycle (`A -> ... -> A`) is a hard compile error reporting the cycle.
- **`M5` — Compile once, emit once.** Each reachable module is parsed, checked, lowered, and emitted at most once per build, regardless of how many modules import it.
- **`M6` — Entry module ownership.** Compiling an entry `.vel` file discovers, compiles, and links the entire reachable module graph. Only the entry module owns the unmangled executable entry point `main`; any `main` defined in an imported module is an ordinary module-mangled function.

---

## Import Grammar, Scoping & Re-exports (`I1`–`I7`)

- **`I1` — Top-of-file imports only.** All `import` and `pub import` declarations must appear in a single contiguous header block at the top of the file before any non-import declaration. Imports are banned inside functions, blocks, or preprocessor conditionals (`#if`), ensuring the full reachable graph can be discovered via a prefix scan without parsing function bodies or type-checking declarations.
- **`I2` — Explicit Silk-style import forms.** Supported forms are:
  - `import a.b` — binds the module namespace as `b`.
  - `import a.b as B` — binds the module namespace as `B`.
  - `import a.b { x, y as z }` — binds the named members directly in file scope.
  - `import a.b as B { x, y as z }` — binds both namespace `B` and the named members.
  - Wildcard imports (`*`) are forbidden.
- **`I3` — Explicit visibility only.** External declarations are visible only when explicitly imported, and only `pub` members of a module may be imported or accessed via `B.member`.
- **`I4` — Non-transitive imports & explicit re-exports (`pub import`).**
  - Regular `import` bindings are file-local and non-transitive (importers of `M` do not see `M`'s private imports).
  - `pub import a.b { Foo, Bar as Baz }` and `pub import a.b [as B] [{ ... }]` (never wildcards) explicitly re-export named `pub` members or namespaces into the current module's public export table.
  - Re-exports preserve the defining module's canonical symbol and type identity (no duplicate types and no duplicate codegen).
  - Only the specifically re-exported items participate in the re-exporting module's `interface_hash` — never unrelated `pub` or private items of `a.b`.
- **`I5` — Duplicate module imports merge; local collisions fail.** Multiple `import` statements targeting the same module in one file merge cleanly (e.g. `import a.b { x }` + `import a.b { y }`). Any local name collision — across imports, aliases, top-level declarations, or duplicate binding of the same member name — is a hard compile error (resolved explicitly via `as`).
- **`I6` — Closed namespace lookup.** Qualified lookup `B.x` inspects strictly `B`'s public export table, with no fallback to enclosing scopes or non-re-exported transitive imports.
- **`I7` — Unused imports are non-semantic.** Target module existence and validity are still verified, but unused imports never affect codegen, linking, or downstream `interface_hash` values.

---

## Visibility, Types & C-Transition Boundary (`V1`–`V5`)

- **`V1` — Private by default.** Unmarked top-level declarations are file-private (internal linkage) and are excluded from both the module's public export table and its `interface_hash`.
- **`V2` — Private-in-public soundness.** A `pub` declaration's signature (parameters, return type, public struct/union fields, public typedef target) cannot expose a private type, unless that type is explicitly opaque behind a pointer.
- **`V3` — Composite-type & tag invariants.**
  - `pub struct`, `pub union`, `pub enum`, and `pub typedef` are importable and usable by plain name (`import a.b { Foo }`, `B.Foo`), with no `struct B.Foo` tag prefix required.
  - Field visibility is explicit and unambiguous: `pub` fields are publicly accessible; non-`pub` fields are module-private (accessible only inside the defining module).
  - `pub enum` variants are public as part of the enum's value domain.
  - The by-value memory layout (size, alignment, field offsets) of any `pub` composite type is part of the defining module's `interface_hash`.
- **`V4` — File-local preprocessor isolation during transition.** While `vel` temporarily reuses `c.Preprocessor`, `#define` macros and local `#include`s never leak across `import` boundaries. Every `.vel` file preprocesses from a clean initial state.
- **`V5` — Collision-free mangling & C ABI boundary.** Every `.vel` symbol receives a deterministic module-qualified mangled name (`<MANGLE_PREFIX><module_path>__<name>`, e.g. `vel_a_b__foo`). Only the entry module's `main` and explicit C-interop (`extern` / C-header) symbols remain unmangled.

---

## Modernized Scalar Types (`S1`–`S9`)

- **`S1` — Built-in scalar type names without `<stdint.h>`.** `vel` recognizes `u<N>`, `i<N>`, `usize`, `isize`, `f32`, and `f64` directly as built-in scalar types in all type contexts (declarations, parameters, struct/union fields, `typedef`, `enum E : u8`, casts, compound literals, `sizeof`/`alignof`/`typeof`/`_Atomic`/`_Generic`, and abstract declarators), requiring zero preprocessor includes. Legacy C type names (`int`, `long`, `unsigned`, `float`, `double`, `char`, `bool`, `void`, etc.) remain valid during transition, and `compiler/src/c/` (`silkc cc`) is completely unaffected.
- **`S2` — Exact C-ABI mapping & arbitrary-bit integer widths.**
  - `usize` / `isize` map to target pointer-sized unsigned/signed integers matching C `size_t` / `ptrdiff_t`.
  - `f32` / `f64` map to 32-bit IEEE binary32 (`ScalarKind.Float`) and 64-bit IEEE binary64 (`ScalarKind.Double`).
  - Standard exact widths `8`/`16`/`32`/`64`/`128` (`u8`..`u128`, `i8`..`i128`) map to the exact C-ABI scalar integer types (`i8` is explicit signed 8-bit `SignedChar`, `64` is 64-bit `LongLong`/`UnsignedLongLong` across LP64/LLP64/ILP32, and `128` uses `Int128`/`UnsignedInt128` on 64-bit targets or `_BitInt(128)` on ILP32).
  - Non-standard widths (`u1`..`u2048`, `i2`..`i2048`) map to arbitrary-bit integers (`TypeKind.BitInt`) with exact modular wrapping; `u0`, `i0`, signed `i1`, and widths `> 2048` are compile errors, while multi-digit leading-zero spellings (`u08`, `i01`) remain ordinary identifiers.
- **`S3` — Reserved type-name discipline.** In `.vel` code, built-in `vel` scalar type names cannot mix with C specifiers (`unsigned u8`, `u8 int`, `u32 u16`), cannot appear in value expressions (`return u8;`), and cannot be shadowed as variable, function, parameter, field, tag (`struct u8`), or enumerator names.
- **`S4` — Modern declaration & prefix type syntax.** Alongside legacy C declarations during transition, `.vel` supports `[pub] [extern|static|inline]* fn name(params) [-> ReturnType]` (omitted `->` means `void`; params accept `name: Type`, anonymous `Type`, `()`, `(void)`, `...`, array/function parameter decay), mutable-by-default `name: Type [= expr]`, `name := expr`, and `const name[: Type] [= expr]` at file scope, block scope, `for`-init, and statement-expressions (with `AssignToConst` diagnostics on writes to `const` values), prefix type expressions (`*T`, `*const T`, `const *T`, `[N]T`, `[]T`, `fn(params) -> R`) in declarations/casts/`sizeof`/compound literals, and modern struct/union fields (`field: Type` separated by `;` or `,` with optional trailing `,`). `fn` is reserved in `.vel` and `compiler/src/c/` remains unaffected.
- **`S5` — Tagged `enum`s & exhaustive `match`.** `vel` `enum` definitions with tuple `Variant(T, ...)` or struct `Variant { f: T, ... }` payloads lower directly to `{ __tag, __payload }` C-ABI structs with direct field access rejected (`TaggedEnumFieldAccess`, `V0019`), optional trailing `;` after `enum { ... }`, type-scoped construction (`Enum.Variant(...)`, `mod.Enum.Variant { ... }`), and constant file-scope lowering. `match` works as both an expression and a statement on tagged enums, plain enums, `bool`, and integers with exhaustiveness checks (`NonExhaustiveMatch`), unreachable/duplicate arm checks (`UnreachableMatchArm`), arm type unification (`MatchArmTypeMismatch`), tuple/struct destructuring (including `_`, `..` rest, `const` bindings, and field renaming), OR-patterns, and diverging block arms (`return`/`break`/`continue`). `match` is reserved in `.vel` and `compiler/src/c/` remains unaffected.
- **`S6` — Parametric generics & `MonoCache`.** `vel` supports type-parameter lists `<T, U, ...>` on `struct`, `union`, `enum` (plain & tagged), `typedef`, and `fn` via pure parametric monomorphization (no traits/bounds), including nested `>>` right-shift splitting (`Box<Pair<A, B>>`), call-site type inference from argument expressions for generic functions (with explicit `fn<T>(...)` / `Type<T>` required for return-only or constructor positions), recursive generic pointers (`*Node<T>`), and structural canonicalization (`typedef MyInt = i32; Box<MyInt>` == `Box<i32>`). Public generic templates serialize position-independently in `ModuleInterface` v3 with captured defining-module environment bindings (and transitive helper templates), reject private symbols leaking into public generic templates (`PrivateSymbolInPublicGeneric`), intern monomorphized nominal tags canonically for diamond-import unification, and lower monomorphized function instantiations via per-unit demand-driven `MONO_DECL_FLAG` worklists keyed in `BodyCache`/`PersistCache` (`MonoCache`) by `(definingModule, tokensHash, envDigests, canonicalArgTypes, paramNames)`. `compiler/src/c/` remains unaffected.
- **`S7` — Built-in prelude `Option<T>` / `Result<T, E>` & prefix `try expr`.** Every `.vel` module automatically injects built-in generic tagged enums `Option<T> { Some(T), None }` and `Result<T, E> { Ok(T), Err(E) }` under synthetic `Config.PRELUDE_MODULE` (`__prelude`) before processing explicit imports (omitted from transitive module interface exports), supporting full generic construction, `match`, generics, and `PrivateTypeInPublicApi` checks without `#include` or imports. Prefix `try <expr>` unwraps `Some(v)`/`Ok(v)` or early-returns `None`/`Err(e)` matching the enclosing function's return `Option<U>` or `Result<U, E>` (`TryOutsideFunction`, `TryInvalidOperand`, `TryReturnTypeMismatch`). `try` is reserved in `.vel` and `compiler/src/c/` remains unaffected.
- **`S8` — Pipe operator `|>` & Interfaces (`interface`, `impl`, `<T: Bound>`, `*dyn Iface`).** `.vel` supports left-associative pipe expressions `lhs |> rhs` rewriting `lhs |> f` → `f(lhs)` and `lhs |> f(a, b)` → `f(lhs, a, b)` across local, module-qualified, and generic functions (with explicit type arguments or call-site inference including `lhs`, plus `InvalidPipeTarget` `V0033` for non-callables). `[pub] interface Name { fn m(self: *Self | *const Self, ...) [-> R]; ... }` declares method contracts (requiring a `*Self`/`*const Self` first parameter, `InvalidInterfaceReceiver` `V0034`) and `impl Iface for Type { ... }` implements them under orphan/coherence rules (`UnknownInterface` `V0035`, `OrphanInterfaceImpl` `V0036`, `DuplicateInterfaceImpl` `V0037`, `InterfaceMethodMismatch` `V0038`) with `Self` bound to `Type` inside signatures and bodies, static generic bounds `<T: IfaceA + mod.IfaceB>` (`InterfaceNotImplemented` `V0039`), and object-safe dynamic dispatch fat pointers `*dyn Iface` / `*const dyn Iface` (`{ data, vtable }`, `InterfaceNotObjectSafe` `V0040`, `DynRequiresPointer` `V0041`) with implicit coercion/widening, qualified calls `Iface.m(&x, ...)`, and `ModuleInterface` v4 serialization preserving `P2` early cutoff on `impl` method body edits. `interface`, `impl`, and `dyn` are reserved in `.vel` and `compiler/src/c/` remains unaffected.
- **`S9` — First-class closures (`fn(A, B) -> R`, `|...| ...`, `move`) & `Option`/`Result` combinators.** `.vel` distinguishes first-class 16-byte closure fat pointers `fn(A, B) -> R` (materialized canonically under `Config.PRELUDE_MODULE` as `struct __vel_closure__<hash16> { env: *void, call: *fn(*void, A, B) -> R }` with structural hashing and `ModuleInterface` v5 cross-module canonical unification) from 8-byte C function pointers `*fn(A, B) -> R`. Closure literals (`|x| expr`, `|x: i32| -> i32 { ... }`, `|| expr`, `move |...| ...`, `move || ...`) support bidirectional parameter/return type inference (`ClosureParamTypeRequired` `V0042`, `ClosureArityMismatch` `V0043`), default reference capture (`*const T` / `*T` with `AssignToConst` protection for `const` outer bindings), `move` by-value capture, nested capture bubbling across enclosing lambdas, captureless lambda coercion to `*fn`, plain named function / `*fn` coercion to `fn` via internal thunks (`__vel_fn_thunk__`, `__vel_fp_thunk__`), and diagnostics `CapturingClosureToFnPtr` (`V0044`), `ClosureControlFlowEscape` (`V0045`), and `ClosureAtFileScope` (`V0046`). Nine prelude combinators — `Option.{map, flatMap, unwrapOr, unwrapOrElse}` and `Result.{map, flatMap, mapErr, unwrapOr, unwrapOrElse}` — compose with `|>` and closures without imports, and `compiler/src/c/` remains unaffected.

---

## Performance, Incrementality & Baseline Gate (`P1`–`P7`)

- **`P1` — Interface vs. body separation.** Every module hashes its public API surface (`interface_hash`: exported signatures, `pub` by-value layouts, and specifically re-exported items) separately from its implementation (`body_hash`).
- **`P2` — Early cutoff on body edits.** Editing a function body or private declaration without changing a module's `interface_hash` causes zero re-parsing, zero re-checking, and zero re-lowering of any importing module.
- **`P3` — Pure cache keys.** A module's cache key is a pure function of its own source (plus local `#include`s while the preprocessor remains) and the exported hashes of its direct imports (including only re-exported items across `pub import`). Cache keys never depend on unreachable files, directory mtimes, or private internals of dependencies.
- **`P4` — Parallel-safe pipeline.** Prefix import scanning runs in `O(reachable files)`. Independent modules at the same topological level share no mutable state and compile safely in parallel.
- **`P5` — Cache isolation from C baseline.** `vel` and `silkc cc` use strictly separate on-disk persistent caches and unit cache directories so A/B builds never share or contaminate each other's cache state.
- **`P6` — Baseline C benchmark gate.** `compiler/src/c/` remains untouched as the reference baseline. Every `vel` language or frontend change is benchmarked head-to-head against `silkc cc` on cold build time, warm incremental rebuild time, and instruction/memory cost; any regression requires explicit justification.
- **`P7` — Semantic & position-insensitive invalidation.**
  - Whole-module caching hashes comment- and whitespace-stripped tokens (`moduleTokensHash`) rather than raw file bytes, so comment edits, blank lines, and formatting changes never cause false rebuilds.
  - Per-function caching (`BodyCache`) and DWARF debug info (`-g`) store line offsets relative to each function's `baseLine` and patch DWARF line tables on cache hit (Zig-style), so shifting a function's line position never triggers re-checking, re-lowering, or re-codegen.
  - `ModuleInterface` (`interfaceHash` and per-item `itemHash`) contains zero source line or column numbers; shifting a `pub` declaration's position never invalidates any importer.

---

## Pipeline Observability (`D1`)

- **`D1` — Zero-overhead-when-off tracing and stage dumps.**
  - `--trace` emits chronological pipeline progress (`[1/discover]`, `[2/compile]`, `[3/link]`), per-phase timings, cache hits, and early-cutoff skips. When `--trace` is off, tracing performs zero allocations and zero I/O.
  - `--dump=<stage>` (comma-separated: `graph`, `interface`, `cache`, `ssa`, `llvm`, `all`) prints deterministic human-readable representations of the module dependency graph, exported module interfaces, cache key/hit decisions, SSA IR, or LLVM bitcode.

---

## Verification Strategy

Each invariant group is enforced by targeted compiler tests and benchmark gates:

| Group | Verification |
| --- | --- |
| **`N1`** | Static check confirming no hardcoded `".vel"`, `"mod.vel"`, or `"vel_"` literals exist outside `lang.Config`. |
| **`M1`–`M6`** | Resolution & graph tests: unreachable-file poison test (syntax-broken sibling file ignored), dual `a/b.vel` + `a/b/mod.vel` ambiguity rejection, APFS case-mismatch rejection, 2-node and 3-node import cycle rejection, diamond-DAG single-emission symbol check, and imported-`main` mangling vs. entry `main` execution test. |
| **`I1`–`I7`** | Parser & resolver tests: reject mid-file / block-local / `#if`-gated imports and wildcards; test all 4 import forms, `pub import` re-export identity (same type/symbol across diamond paths), `pub import` interface-hash isolation (editing unrelated `pub` item in `a.b` does not change re-exporter's `interface_hash`), duplicate-import merging vs. local-collision rejection, closed `B.x` lookup, and unused-import stability. |
| **`V1`–`V5`** | Semantic & codegen tests: private-access rejection, private-in-public rejection (and opaque-pointer allowance), plain-name `pub struct`/`enum`/`union`/`typedef` imports and field visibility checks, macro/include non-leakage across `import` boundaries, and object symbol-table verification (`nm`/`llvm-objdump`) for `vel_<mod>__<sym>` mangling vs. unmangled `main` / `extern`. |
| **`S1`–`S3`** | Modern scalar tests (`velModernScalarTypes`): multi-module builds across both direct and LLVM backends using `u1`/`u7`/`i7`/`u8`..`u128`/`i8`..`i128`/`u24`/`i24`/`u48`/`u256`/`i2048`/`usize`/`isize`/`f32`/`f64` with zero includes; layout, wrapping arithmetic, fixed-underlying enums, casts, compound literals, `_Generic`, leading-zero identifiers (`u08`), interface cache hits, negative diagnostics (`u0`/`i0`/`i1`/`u2049`/`u99999999999`, specifier mixing, value-use, shadowing), and `silkc cc` C isolation check. |
| **`S4`** | Modern declaration & type syntax tests (`velModernDeclAndFnSyntax`): multi-module builds using `pub fn`, omitted `-> void`, `name: Type`, `name := expr`, `const` mutability checks (`AssignToConst`), `*T` / `*const T` / `const *T` / `[N]T` / `[]T` / `fn(...) -> R`, modern struct/union `field: Type` (`;` and `,`), `sizeof`/casts/compound literals, `goto` label disambiguation, warm rebuild & early cutoff (`iface=HIT`/`MISS`), reserved `fn` & private member/field diagnostics, and `silkc cc` C isolation (`int fn = 7;`). |
| **`S5`** | Tagged `enum` & `match` tests (`velTaggedEnumsAndMatch`): multi-module tagged enums (`Unit`, 1-field & multi-field `Tuple`, `Struct` payloads), file-scope `pub const` variant initializers, plain & tagged enum construction, value-returning & statement `match` with `.Variant`/qualified/OR/`..`/`_`/nested/diverging arms, warm rebuild & body-edit early cutoff + variant-change invalidation, negative diagnostics (`NonExhaustiveMatch`, `UnreachableMatchArm`, `MatchArmTypeMismatch`, `UnknownEnumVariant`, `InvalidVariantPayload`, `TaggedEnumFieldAccess`, `PrivateTypeInPublicApi`, `InvalidMatchScrutinee`, reserved `match`), and `silkc cc` C isolation (`int match = 9;`). |
| **`S6`** | Generics & `MonoCache` tests (`velGenericsAndMonoCache`): generic `struct`/`union`/plain+tagged `enum`/`typedef`/`fn` across modules with diamond `pub import` unification (`mid.Opt<i32>` == `types.Opt<i32>`), nested `>>` right-shift splitting, explicit type args (`id<i32>`, `make_none<i32>()`), call-site type inference (`unwrap_or(opt, fallback)`), `match` on generic tagged enums, recursive `*Node<T>`, transitive template helpers, Direct `-O0`/`-O2` + LLVM parity, warm rebuild & private-edit early cutoff, negative `VEL-S6` + recursive value-cycle diagnostics, and `silkc cc` C isolation. |
| **`S7`** | Prelude `Option<T>` / `Result<T, E>` & prefix `try` tests (`velPreludeOptionResultAndTry`): zero-import cross-module `Option<T>` / `Result<T, E>`, aggregate `Ok` and `Err` payloads, `match`, generic `try`, `try a() + try b()`, nested `try try`, `(try expr).field`, `try` inside `match` arms, Direct `-O0`/`-O2` + LLVM parity, warm rebuild & body-only early cutoff, negative `VEL-S7` + soundness + reserved `try` diagnostics, and `silkc cc` C isolation (`try`/`Option`/`Result` as plain identifiers). |
| **`S8`** | Pipe `|>` & Interfaces tests (`velPipeAndInterfaces`): pipe chaining, module-qualified, generic inference/explicit, and `try`/`Option`/`Result` pipes; cross-module `pub interface` + `impl` (type's module, interface's module, scalar `i32`, `Self` in method bodies); static generic bounds `<T: Counter>` & `<T: Reader + Counter>` with call-site inference and pipes; dynamic dispatch `*dyn` / `*const dyn` (var init, assignment, call arg, `return`, explicit cast, `*dyn` → `*const dyn` widening, heterogeneous `[2]*dyn`, `Option<*dyn>`, aggregate return, qualified `Counter.add(&c, 5)`); Direct `-O0`/`-O2` + LLVM parity; warm rebuild, `impl` method body early cutoff (`iface=HIT`), and signature-edit invalidation; negative `V0033`–`V0041` + `AssignToConst` + reserved `interface`/`impl`/`dyn` diagnostics; and `silkc cc` C isolation. |
| **`S9`** | First-class closures & combinators tests (`velClosuresAndCombinators`): `fn(A, B) -> R` 16-byte fat pointers vs 8-byte `*fn(A, B) -> R` across modules (`ModuleInterface` v5 canonical unification); lambdas (`|x| expr`, typed/block lambdas, `|| expr`, `move |...| ...`, `move || ...`); default reference capture (`*const T` / `*T`), `move` value capture, nested capture bubbling, and `AssignToConst` protection; bidirectional type inference, plain function/`*fn` → `fn` thunk coercion (`__vel_fn_thunk__`, `__vel_fp_thunk__`), and captureless lambda → `*fn` coercion; 9 prelude `Option`/`Result` combinators (`Option.{map, flatMap, unwrapOr, unwrapOrElse}`, `Result.{map, flatMap, mapErr, unwrapOr, unwrapOrElse}`) with `|>`; Direct `-O0`/`-O2` + LLVM parity, warm rebuild & early cutoff; negative `V0042`–`V0046` + `AssignToConst` diagnostics; and `silkc cc` C isolation. |
| **`P1`–`P7`** | Incremental & benchmark harness (`--replay` + `silkc` vs. `silkc cc` A/B runs): assert 0 importer re-parses/re-lowers on body-only edits (`P2`), assert identical cache keys when unreachable files or dependency private bodies change (`P3`), assert deterministic output across parallel worker counts (`P4`), assert disjoint `SILK_HOME` cache trees (`P5`), assert 0 re-compiles on comment/whitespace/blank-line shifts including under `-g` (`P7`), and record cold/warm/instruction-count deltas against `silkc cc` (`P6`). |
| **`D1`** | Verify `--trace` reports discover/compile/link phases and early-cutoff hits, `--dump=graph,interface,cache,ssa,llvm` emits deterministic output, and default builds emit no trace/dump noise. |
