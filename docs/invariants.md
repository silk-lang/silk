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
| **`P1`–`P7`** | Incremental & benchmark harness (`--replay` + `silkc` vs. `silkc cc` A/B runs): assert 0 importer re-parses/re-lowers on body-only edits (`P2`), assert identical cache keys when unreachable files or dependency private bodies change (`P3`), assert deterministic output across parallel worker counts (`P4`), assert disjoint `SILK_HOME` cache trees (`P5`), assert 0 re-compiles on comment/whitespace/blank-line shifts including under `-g` (`P7`), and record cold/warm/instruction-count deltas against `silkc cc` (`P6`). |
| **`D1`** | Verify `--trace` reports discover/compile/link phases and early-cutoff hits, `--dump=graph,interface,cache,ssa,llvm` emits deterministic output, and default builds emit no trace/dump noise. |
