# vel Examples

Runnable examples showcasing the `vel` language (`S1`–`S11a`) built with `silkc`.

## Prerequisites

Build `silkc` from `compiler/`:

```sh
silk-compiler build --release
```

(Or use the built binary at `build/<target>/release/silkc`.)

## Examples

### 1. [`hello/main.vel`](hello/main.vel)
Single-file starter program:
- `fn` declarations, `:=` type inference, `const`, modern scalars (`i32`, `i64`, `usize`)
- `for` loops and C interop (`extern fn printf`)

```sh
./build/aarch64-apple-darwin/release/silkc -O2 -o /tmp/vel-hello examples/hello/main.vel && /tmp/vel-hello
```

### 2. [`shapes/`](shapes/main.vel) (`geo.vel`, `shapes.vel`, `main.vel`)
Multi-module project without header files (`import` + `pub`), demonstrating:
- `pub struct`, private helpers, `*const Vec2` pointers, `->` field access (`geo.vel`)
- Tagged `enum` (unit, tuple, and struct-payload variants), `: u8` enum, exhaustive `match` with qualified/shorthand variants and `..` partial struct patterns (`shapes.vel`)
- Fixed-size arrays `[N]T` and zero-`#include` module compilation (`main.vel`)

```sh
./build/aarch64-apple-darwin/release/silkc --root examples/shapes --cache-dir /tmp/vel-shapes-cache -O2 -o /tmp/vel-shapes examples/shapes/main.vel && /tmp/vel-shapes
```

### 3. [`pipeline/`](pipeline/main.vel) (`errors.vel`, `stats.vel`, `transforms.vel`, `main.vel`)
Multi-module pipeline showcasing generics, prelude error handling, pipes, interfaces, and `S9` closures & combinators:
- Generic structs and generic functions with `MonoCache` (`Pair<A, B>`, `makePair<A, B>`)
- Built-in prelude `Option<T>` / `Result<T, E>` and combinators (`Result.flatMap`, `Result.map`, `Option.unwrapOrElse`)
- Pipe operator `|>` chaining (`raw |> checkedPositive |> Result.flatMap(|x| checkedScale(x, 3)) |> Result.map(|x| addBias(x, 5))`)
- Closures (`|x| ...`, `|| ...`) with automatic reference capture (`trackAccepted`, `|| defaultFallback`)
- Interfaces (`interface Metric`), `impl Metric for Type`, static generic bounds (`<T: Metric>`), and dynamic dispatch (`*dyn Metric`, `*const dyn Metric`, `[2]*dyn Metric`)

```sh
./build/aarch64-apple-darwin/release/silkc --root examples/pipeline --cache-dir /tmp/vel-pipeline-cache -O2 --trace -o /tmp/vel-pipeline examples/pipeline/main.vel && /tmp/vel-pipeline
```

### 4. [`effects/`](effects/main.vel) (`log.vel`, `alloc.vel`, `config.vel`, `main.vel`)
Multi-module example of `S10` synchronous effects and services (zero-overhead lowering, no allocation):
- Lazy `effect fn` with a single `! E` error and `? Svc` service requirements; `run` executes, `fail` raises (`config.vel`)
- Explicit services (`interface Allocator`, `Effect.provide(&impl)`) and branded services (`Brand<.scratch, Allocator>`, `brand(.scratch, &impl)`): two instances of one interface in the same effect (`alloc.vel`)
- Ambient services (`ambient interface Logger` + stateless `impl Logger { ... }`): callable from plain `fn` with no provider, overridden and restored by `Effect.provide(&memLog)` (`log.vel`, `main.vel`)
- `|> Effect.map`, `Effect.mapErr`, `Effect.result` and the cold-path error trace (`Effect.traceLen()`, `Effect.traceKind(i)`)

```sh
./build/aarch64-apple-darwin/release/silkc --root examples/effects --cache-dir /tmp/vel-effects-cache -O2 -o /tmp/vel-effects examples/effects/main.vel && /tmp/vel-effects
```

### 5. [`allocator/`](allocator/main.vel) (`std.mem.{layout, allocator, system, general, arena}`)
Standard library allocator benchmark and verifier built with auto-discovered `stdlib/` (`--stdlib <dir>` optional when invoked from the repo root or next to `stdlib/`):
- Polymorphic `*dyn Allocator` workload comparing `GeneralAllocator`, `SystemAllocator`, and Zig-style `ArenaAllocator` (cold chunk growth + warm `resetRetainingCapacity` reuse, backed by `GeneralAllocator`) across small churn, a mixed-size rolling pool, over-aligned allocations (`4 KiB`–`64 KiB`), medium page runs + `resizeInPlace`, `1 MiB` huge `mmap` allocations, and ZST / generic typed helpers (`create`, `createInit`, `allocArrayZeroed`, `reallocArray`, `freeArray`)
- Compile-time clock selection via `static if (Target.os == TargetOs.Darwin)` and optional poisoning / leak-balance assertions gated on `static if (Build.cfg("allocChecks"))`

```sh
./build/<target>/release/silkc -O2 -o /tmp/vel-alloc examples/allocator/main.vel && /tmp/vel-alloc
./build/<target>/release/silkc -O2 --cfg allocChecks -o /tmp/vel-alloc-chk examples/allocator/main.vel && /tmp/vel-alloc-chk
```

Pass `--dump=cache` to inspect per-module `ModuleInterface` cache hits on warm rebuilds.
