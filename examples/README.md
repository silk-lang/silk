# silk Examples

Runnable examples showcasing the `silk` language (`S1`–`S14`, including `S12` CTFE/reflection/stdlib libraries, `S13`/`B1`–`B5` borrow checking, `Drop` RAII, strict `unsafe` isolation, and `S14` first-class `test` blocks, inferred inline `effect { ... }`, custom runners, and surgical per-test caching) built with `silk`.

## Prerequisites

Follow the [build instructions](../README.md#building-silk) at the repository
root. These examples use `build/release/silk`.

## Examples

[HTTP servers and shared contracts](http/README.md) covers routing, static files, WebSockets, schemas, a typed client, OpenAPI, streaming, workers and TLS.

### 1. [`hello/main.silk`](hello/main.silk)
Single-file starter program:
- `fn` declarations, `var` and `const` with type inference, modern scalars (`i32`, `i64`, `usize`)
- `for` loops and C interop (`extern fn printf` called inside `unsafe { ... }`)

```sh
./build/release/silk -O2 -o /tmp/silk-hello examples/hello/main.silk && /tmp/silk-hello
```

### 2. [`shapes/`](shapes/main.silk) (`geo.silk`, `shapes.silk`, `main.silk`)
Multi-module project without header files (`import` + `pub`), demonstrating:
- `pub struct`, private helpers, checked `&Vec2` references, `.` auto-deref field access (`geo.silk`)
- Tagged `enum` (unit, tuple, and struct-payload variants), `: u8` enum, exhaustive `match` with qualified/shorthand variants and `..` partial struct patterns (`shapes.silk`)
- Fixed-size arrays `[N]T` and zero-`#include` module compilation (`main.silk`)

```sh
./build/release/silk --root examples/shapes --cache-dir /tmp/silk-shapes-cache -O2 -o /tmp/silk-shapes examples/shapes/main.silk && /tmp/silk-shapes
```

### 3. [`pipeline/`](pipeline/main.silk) (`errors.silk`, `stats.silk`, `transforms.silk`, `main.silk`)
Multi-module pipeline showcasing generics, prelude error handling, pipes, interfaces, and `S9`/`S13` closures & combinators:
- Generic structs and generic functions with `MonoCache` (`Pair<A, B>`, `makePair<A, B>`)
- Built-in prelude `Option<T>` / `Result<T, E>` and combinators (`Result.flatMap`, `Result.map`, `Option.unwrapOrElse`)
- Pipe operator `|>` chaining (`raw |> checkedPositive |> Result.flatMap(|x| checkedScale(x, 3)) |> Result.map(|x| addBias(x, 5))`)
- Mutable closures (`mut fn(i32) -> i32`) and read-only closures (`|| ...`) with borrow-checked capture (`trackAccepted`, `|| defaultFallback`)
- Interfaces (`interface Metric`), `impl Metric for Type`, static generic bounds (`<T: Metric>`), and checked dynamic dispatch (`&mut dyn Metric`, `&dyn Metric`, `[2]&mut dyn Metric`)

```sh
./build/release/silk --root examples/pipeline --cache-dir /tmp/silk-pipeline-cache -O2 --trace -o /tmp/silk-pipeline examples/pipeline/main.silk && /tmp/silk-pipeline
```

### 4. [`effects/`](effects/main.silk) (`log.silk`, `alloc.silk`, `config.silk`, `main.silk`)
Multi-module example of `S10` synchronous effects and services (zero-overhead lowering, no allocation):
- Lazy `effect fn` with a single `! E` error and `? Svc` service requirements; `run` executes, `fail` raises (`config.silk`)
- Explicit services (`interface Allocator`, `Effect.provide(&mut impl)`) and branded services (`Brand<.scratch, Allocator>`, `brand(.scratch, &mut impl)`): two instances of one interface in the same effect (`alloc.silk`)
- Ambient services (`ambient interface Logger` + stateless `impl Logger { ... }`): callable from plain `fn` with no provider, overridden and restored by `Effect.provide(&mut memLog)` (`log.silk`, `main.silk`)
- `|> Effect.map`, `Effect.mapErr`, `Effect.result` and the cold-path error trace (`Effect.traceLen()`, `Effect.traceKind(i)`)

```sh
./build/release/silk --root examples/effects --cache-dir /tmp/silk-effects-cache -O2 -o /tmp/silk-effects examples/effects/main.silk && /tmp/silk-effects
```

### 5. [`allocator/`](allocator/main.silk) (`std.mem.{layout, allocator, system, general, arena}`)
Standard library allocator benchmark and verifier built with auto-discovered `stdlib/` (`--stdlib <dir>` optional when invoked from the repo root or next to `stdlib/`):
- Polymorphic `&mut dyn Allocator` workload comparing `owned GeneralAllocator`, `SystemAllocator`, and Zig-style `owned ArenaAllocator<'a>` (cold chunk growth + warm `resetRetainingCapacity` reuse, backed by `&mut ga`) across small churn, a mixed-size rolling pool, over-aligned allocations (`4 KiB`–`64 KiB`), medium page runs + `resizeInPlace`, `1 MiB` huge `mmap` allocations, and ZST / generic typed helpers (`create`, `createInit`, `allocArrayZeroed`, `reallocArray`, `freeArray`)
- Compile-time clock selection via `static if (Target.os == TargetOs.Darwin)` and optional poisoning / leak-balance assertions gated on `static if (Build.cfg("allocChecks"))`

```sh
./build/release/silk -O2 -o /tmp/silk-alloc examples/allocator/main.silk && /tmp/silk-alloc
./build/release/silk -O2 --cfg allocChecks -o /tmp/silk-alloc-chk examples/allocator/main.silk && /tmp/silk-alloc-chk
```

### 6. [`cli_app/main.silk`](cli_app/main.silk) (`std.cli`)
Single-file example of declarative compile-time CLI definition and runtime argument parsing:
- Progressive `FieldOf<AppArgs>` inference via `cli.builder<AppArgs>(...) |> cli.opt(.host, ...) |> cli.pos(.target, ...) |> cli.build()` evaluated at compile time into `.rodata`
- Compile-time generated `cli.helpText(CLI)` and runtime `cli.parse<AppArgs>(CLI, argv[..])` error handling (`UnknownFlag`, `MissingRequired`)

```sh
./build/release/silk -O2 -o /tmp/silk-cli examples/cli_app/main.silk && /tmp/silk-cli
```

### 7. [`json_schema/`](json_schema/main.silk) (`model.silk`, `main.silk`) (`std.schema`, `std.schema.json`)
Multi-module compile-time schema + zero-allocation reflection JSON serializer/deserializer:
- [`Schema.Struct<ServiceConfig>`](../stdlib/schema/README.md) with reusable rules, wire aliases, a filter, and a cross-field check ([`model.silk`](json_schema/model.silk))
- `json.encodeWithSchemaInto`, `json.decodeWithSchema`, compile-time `static for (f in Type.fields<ServiceConfig>())` field reflection, and validation rejection on out-of-range JSON (`main.silk`)

```sh
./build/release/silk --root examples/json_schema --cache-dir /tmp/silk-json-cache -O2 -o /tmp/silk-json examples/json_schema/main.silk && /tmp/silk-json
```

### 8. [`state_machine/`](state_machine/main.silk) (`protocol.silk`, `main.silk`, `checkpoint.silk`, `actors.silk`) (`std.machine`)
A server connection as a statechart:
- `machine.define` with nested states, state data, timers and tasks, checked at compile time (`protocol.silk`)
- `start`, `can`, `send`, `advance` and `nextAction`, then the diagram in Mermaid (`main.silk`)
- Saving a connection in the middle of its handshake and continuing it with `std.machine.store` (`checkpoint.silk`)
- A machine that spawns others, hears from them and draws the run as a sequence diagram (`actors.silk`)

```sh
./build/release/silk --root examples/state_machine --cache-dir /tmp/silk-fsm-cache -O2 -o /tmp/silk-fsm examples/state_machine/main.silk && /tmp/silk-fsm
```

### 9. [`borrow_lifetimes/`](borrow_lifetimes/main.silk) (`context.silk`, `main.silk`) (`S13`/`B1`–`B5`, `std.mem.*`)
Multi-module showcase of `silk`'s fast NLL borrow checker:
- Multi-lifetime struct `RequestCtx<'cfg, 'req>` allowing `&'cfg` extraction (`extractHost`) past an inner request buffer scope (`context.silk`, `main.silk`)
- Partial-field method borrow (`self: &mut SplitLedger.{tail, sum}`) concurrent with `&ledger.head`, NLL release after last use, two-phase receiver borrows (`bag.push(bag.len() + 10)`), Polonius early-return (`getOrInsert`), and borrow-safe `ArenaAllocator.allocSlice` + `resetRetainingCapacity` + automatic `Drop` cleanup

```sh
./build/release/silk --root examples/borrow_lifetimes --cache-dir /tmp/silk-borrow-cache -O2 -o /tmp/silk-borrow examples/borrow_lifetimes/main.silk && /tmp/silk-borrow
```

### 10. [`drop_and_closures/`](drop_and_closures/main.silk) (`guards.silk`, `main.silk`) (`B3`–`B4`, `std.mem.*`)
Multi-module showcase of deterministic `Drop` elaboration and allocator-backed escaping closures & effects:
- `impl Drop for ScopeGuard` verifying exact LIFO destruction order across nested blocks, early `return`, `try`, `fail`, and conditional-move dynamic drop flags (`guards.silk`, `main.silk`)
- Heap-allocated escaping multi-word closures (`Closure.alloc` / `HeapClosure`) and effect combinators (`Effect.alloc` / `HeapEffect`), which free their memory when they are dropped, and arena-backed escaping effects (`Effect.allocIn(&mut arena, ...) -> Effect<'b, i32>`), verified leak-free with `--cfg allocChecks`

```sh
./build/release/silk --root examples/drop_and_closures --cache-dir /tmp/silk-drop-cache -O2 -o /tmp/silk-drop examples/drop_and_closures/main.silk && /tmp/silk-drop
./build/release/silk --root examples/drop_and_closures -O2 --cfg allocChecks -o /tmp/silk-drop-chk examples/drop_and_closures/main.silk && /tmp/silk-drop-chk
```

### 11. [`tasks_app/`](tasks_app/tasks.silk) (`tasks.silk`, `src/main.silk`, `data/greeting.txt`) (`std.build`, `std.cli`)
Root-level `tasks.silk` task runner, two-tier cached codegen step, and `BuildRequest` v1 build:
- `std.build.Build.step` generating `src/generated_greeting.silk` from `data/greeting.txt` with Tier-1 `stat` caching and Tier-2 128-bit `std.hash` early cutoff (`.silk-cache/steps/gen_greeting.stamp`)
- Custom `b.task` (`info`) and compile-time typed `b.taskCli` (`greet --name Silk --repeat 2`) plus `silk plan` / `silk build` / `silk run`

```sh
cd examples/tasks_app
../../build/release/silk task --list
../../build/release/silk plan
../../build/release/silk build --trace
../../build/release/silk run
../../build/release/silk task greet --name Silk --repeat 2
```

### 12. [`fibers_and_io/`](fibers_and_io/main.silk) (`workloads.silk`, `part_local.silk`, `part_parallel.silk`, `part_io_panic.silk`, `main.silk`) (`std.runtime`, `std.io`, `std.sync`, `std.panic`, `std.testing`)
Multi-module showcase of Silk's unified Effect-style fibers, explicit `Io` services, and ambient `Panic`:
- **Part 1 (`LocalScheduler`, `part_local.silk`):** deterministic beat-by-beat stepping (`step()`, `advanceMs()`, `advanceAndRun()`), virtual `TestClock`, `Deferred` / `Latch` / `Queue` / `Semaphore`, `Fiber.poll()`, `Fiber.interrupt()`, `Exit<T, E>` (`Success | Fail | Interrupted`), `Effect.catchAll` bypassing interruption, uninterruptible `Effect.onExit` / `Effect.ensuring` cleanup, and never-polled fiber interruption
- **Part 2 (`WorkStealingScheduler`, `part_parallel.silk`):** running the same `? Runtime` workload (`workloads.silk`) across 4 OS worker threads, `forkLocal` OS-thread-pinned `!Send` work, `FiberScope` structured LIFO cancellation, and `Arc<Mutex<T>>`
- **Part 3 (Explicit `Io` + Ambient `Panic`, `part_io_panic.silk`):** running the same `? Io` effect with zero-syscall `MockIo` (chunk limits + scripted error injection) and real non-blocking POSIX pipe `EventedIo` (both deterministic `pollOnce` on `LocalScheduler` + interruptible `readFdAsync` and background reactor thread on `WorkStealingScheduler`), plus `std.testing.expectPanic` / `expectPanicWithArena` overriding the ambient `Panic` service cleanly, verified leak-free with `--cfg allocChecks`

```sh
./build/release/silk --root examples/fibers_and_io --cache-dir /tmp/silk-fio-cache -O2 -o /tmp/silk-fio examples/fibers_and_io/main.silk && /tmp/silk-fio
./build/release/silk --root examples/fibers_and_io --backend=llvm -O2 --cfg allocChecks -o /tmp/silk-fio-chk examples/fibers_and_io/main.silk && /tmp/silk-fio-chk
```

### 13. [`c_interop/`](c_interop/main.silk) (`mylib.h`, `mylib.c`, `main.silk`) (`import c`, `unsafe export fn`, `--emit-header`, `std.io`, `std.log`)
Preprocessor-free bidirectional C ↔ Silk interop built directly in one command (mixed `.silk` + `.c` compilation):
- Cached namespaced C header import (`import c "mylib.h" as clib;`) bringing C structs (`clib.Vec2`), constant macros (`clib.MYLIB_BIAS`), and `unsafe`-gated C functions (`clib.vec2_dot`, `clib.call_silk_hook`) into Silk with zero `#include` directives
- Silk-to-C callback export (`pub unsafe export fn silk_double(x: i32) -> i32`) called directly from `mylib.c` (`call_silk_hook`), plus `--emit-header` generation of a C header for exported Silk symbols
- Structured logging via `std.log` (`StderrLogger` + `log.infoWith`) and zero-allocation formatted stdout via `std.io.StackBufWriter` + `std.fmt.writeTemplate`

```sh
./build/release/silk --root examples/c_interop --cache-dir /tmp/silk-cinterop-cache -O2 --emit-header /tmp/silk_exports.h -o /tmp/silk-cinterop examples/c_interop/main.silk examples/c_interop/mylib.c && /tmp/silk-cinterop
./build/release/silk --root examples/c_interop --backend=llvm -O2 -o /tmp/silk-cinterop-llvm examples/c_interop/main.silk examples/c_interop/mylib.c && /tmp/silk-cinterop-llvm
```

### 14. [`testing/`](testing/main.silk) (`math.silk`, `main.silk`, `custom_runner.silk`, `tasks.silk`) (`S14`, `std.testing`, `std.build`)
Multi-module showcase of Silk's first-class `test` blocks, inferred inline `effect { ... }` blocks, ambient `TestRunner`, custom userland runners, and surgical per-test caching:
- **Tests & inline effect provisioning (`math.silk`):** plain `test "..."` assertions (`expectEq`, `expectEqual`, `expectDeepEq` on structs and tagged enums, `TestRunner.note`), zero-boilerplate inline `run effect { ... } |> Effect.provide(&mut mock) |> Effect.provide(&mut logs)` inside fallible `test "..." ! ConfigError` and `|> Effect.result()`, leak-checked `testAlloc()`, cacheable `tempDir()` + `fs.readFile` I/O, and `expectPanic` capture
- **Co-located tests & entry `main()` (`main.silk`):** `silk run` runs the normal `main()`, while `silk test` mangles `main()` and discovers tests across all reachable modules
- **Custom userland runner (`custom_runner.silk`):** concise Zig-style `TestRunner` implementation iterating `Build.tests()` and providing itself inline via `Effect.provide`
- **Project targets (`tasks.silk`):** `std.build` registering `testing_demo` (`addExe`), default `"unit"` (`addTest`), and custom `"custom"` (`addTest` with `.testRunner = "custom_runner.silk"`)

```sh
# Direct file testing (second run hits per-test cache across all 6 tests)
./build/release/silk test examples/testing/main.silk -v
./build/release/silk test examples/testing/main.silk -v

# Pluggable custom userland runner
./build/release/silk test examples/testing/main.silk --test-runner examples/testing/custom_runner.silk

# Via tasks.silk (silk run + default & custom test targets)
cd examples/testing
../../build/release/silk run
../../build/release/silk test --target unit -v
../../build/release/silk test --target custom
```

Pass `--dump=cache` to inspect per-module `ModuleInterface` cache hits on warm rebuilds.

### 15. [`bench/main.silk`](bench/main.silk) (`std.bench`, `std.text.edit_distance`)

Measure a batch of Levenshtein distances, validate the checksum and emit JSON Lines. See the [benchmark guide](../stdlib/bench/README.md) for running the example and comparing samples.

Use [history.silk](bench/history.silk) to compare labelled runs.

### 16. [WebAssembly bridge](wasm_bridge/README.md)

Compile a Silk guest with LLVM, link its exports and drive it from Node.

### 17. [WebAssembly threads](wasm_threads/README.md)

Share one memory between workers of Node.js or a browser, with locks, a queue, thread-local objects and the allocator.

### 18. [Perfetto trace](trace/perfetto.silk)

Write a native binary trace with two tracks, structured fields and a W3C trace context. See the [recording guide](../stdlib/trace/README.md).

```sh
silk --stdlib "$PWD/stdlib" -o /tmp/silk-trace examples/trace/perfetto.silk
/tmp/silk-trace > /tmp/example.pftrace
```
