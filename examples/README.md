# vel Examples

Runnable examples showcasing the `vel` language (`S1`–`S14`, including `S12` CTFE/reflection/stdlib libraries, `S13`/`B1`–`B5` borrow checking, `Drop` RAII, strict `unsafe` isolation, and `S14` first-class `test` blocks, inferred inline `effect { ... }`, custom runners, and surgical per-test caching) built with `vel`.

## Prerequisites

Build `vel` from `compiler/`:

```sh
silk-compiler build --release
```

(Or use the built binary at `build/<target>/release/vel`.)

## Examples

### 1. [`hello/main.vel`](hello/main.vel)
Single-file starter program:
- `fn` declarations, `:=` type inference, `const`, modern scalars (`i32`, `i64`, `usize`)
- `for` loops and C interop (`extern fn printf` called inside `unsafe { ... }`)

```sh
./build/<target>/release/vel -O2 -o /tmp/vel-hello examples/hello/main.vel && /tmp/vel-hello
```

### 2. [`shapes/`](shapes/main.vel) (`geo.vel`, `shapes.vel`, `main.vel`)
Multi-module project without header files (`import` + `pub`), demonstrating:
- `pub struct`, private helpers, checked `&Vec2` references, `.` auto-deref field access (`geo.vel`)
- Tagged `enum` (unit, tuple, and struct-payload variants), `: u8` enum, exhaustive `match` with qualified/shorthand variants and `..` partial struct patterns (`shapes.vel`)
- Fixed-size arrays `[N]T` and zero-`#include` module compilation (`main.vel`)

```sh
./build/<target>/release/vel --root examples/shapes --cache-dir /tmp/vel-shapes-cache -O2 -o /tmp/vel-shapes examples/shapes/main.vel && /tmp/vel-shapes
```

### 3. [`pipeline/`](pipeline/main.vel) (`errors.vel`, `stats.vel`, `transforms.vel`, `main.vel`)
Multi-module pipeline showcasing generics, prelude error handling, pipes, interfaces, and `S9`/`S13` closures & combinators:
- Generic structs and generic functions with `MonoCache` (`Pair<A, B>`, `makePair<A, B>`)
- Built-in prelude `Option<T>` / `Result<T, E>` and combinators (`Result.flatMap`, `Result.map`, `Option.unwrapOrElse`)
- Pipe operator `|>` chaining (`raw |> checkedPositive |> Result.flatMap(|x| checkedScale(x, 3)) |> Result.map(|x| addBias(x, 5))`)
- Mutable closures (`mut fn(i32) -> i32`) and read-only closures (`|| ...`) with borrow-checked capture (`trackAccepted`, `|| defaultFallback`)
- Interfaces (`interface Metric`), `impl Metric for Type`, static generic bounds (`<T: Metric>`), and checked dynamic dispatch (`&mut dyn Metric`, `&dyn Metric`, `[2]&mut dyn Metric`)

```sh
./build/<target>/release/vel --root examples/pipeline --cache-dir /tmp/vel-pipeline-cache -O2 --trace -o /tmp/vel-pipeline examples/pipeline/main.vel && /tmp/vel-pipeline
```

### 4. [`effects/`](effects/main.vel) (`log.vel`, `alloc.vel`, `config.vel`, `main.vel`)
Multi-module example of `S10` synchronous effects and services (zero-overhead lowering, no allocation):
- Lazy `effect fn` with a single `! E` error and `? Svc` service requirements; `run` executes, `fail` raises (`config.vel`)
- Explicit services (`interface Allocator`, `Effect.provide(&mut impl)`) and branded services (`Brand<.scratch, Allocator>`, `brand(.scratch, &mut impl)`): two instances of one interface in the same effect (`alloc.vel`)
- Ambient services (`ambient interface Logger` + stateless `impl Logger { ... }`): callable from plain `fn` with no provider, overridden and restored by `Effect.provide(&mut memLog)` (`log.vel`, `main.vel`)
- `|> Effect.map`, `Effect.mapErr`, `Effect.result` and the cold-path error trace (`Effect.traceLen()`, `Effect.traceKind(i)`)

```sh
./build/<target>/release/vel --root examples/effects --cache-dir /tmp/vel-effects-cache -O2 -o /tmp/vel-effects examples/effects/main.vel && /tmp/vel-effects
```

### 5. [`allocator/`](allocator/main.vel) (`std.mem.{layout, allocator, system, general, arena}`)
Standard library allocator benchmark and verifier built with auto-discovered `stdlib/` (`--stdlib <dir>` optional when invoked from the repo root or next to `stdlib/`):
- Polymorphic `&mut dyn Allocator` workload comparing `owned GeneralAllocator`, `SystemAllocator`, and Zig-style `owned ArenaAllocator<'a>` (cold chunk growth + warm `resetRetainingCapacity` reuse, backed by `&mut ga`) across small churn, a mixed-size rolling pool, over-aligned allocations (`4 KiB`–`64 KiB`), medium page runs + `resizeInPlace`, `1 MiB` huge `mmap` allocations, and ZST / generic typed helpers (`create`, `createInit`, `allocArrayZeroed`, `reallocArray`, `freeArray`)
- Compile-time clock selection via `static if (Target.os == TargetOs.Darwin)` and optional poisoning / leak-balance assertions gated on `static if (Build.cfg("allocChecks"))`

```sh
./build/<target>/release/vel -O2 -o /tmp/vel-alloc examples/allocator/main.vel && /tmp/vel-alloc
./build/<target>/release/vel -O2 --cfg allocChecks -o /tmp/vel-alloc-chk examples/allocator/main.vel && /tmp/vel-alloc-chk
```

### 6. [`cli_app/main.vel`](cli_app/main.vel) (`std.cli`)
Single-file example of declarative compile-time CLI definition and runtime argument parsing:
- Progressive `FieldOf<AppArgs>` inference via `cli.builder<AppArgs>(...) |> cli.opt(.host, ...) |> cli.pos(.target, ...) |> cli.build()` evaluated at compile time into `.rodata`
- Compile-time generated `cli.helpText(CLI)` and runtime `cli.parse<AppArgs>(CLI, argv[..])` error handling (`UnknownFlag`, `MissingRequired`)

```sh
./build/<target>/release/vel -O2 -o /tmp/vel-cli examples/cli_app/main.vel && /tmp/vel-cli
```

### 7. [`json_schema/`](json_schema/main.vel) (`model.vel`, `main.vel`) (`std.schema`, `std.schema.json`)
Multi-module compile-time schema + zero-allocation reflection JSON serializer/deserializer:
- `schema.builder<ServiceConfig>() |> schema.field(...) |> schema.build()` with wire aliases, integer bounds, and string length constraints (`model.vel`)
- `json.encodeWithSchemaInto`, `json.decodeWithSchema`, compile-time `static for (f in Type.fields<ServiceConfig>())` field reflection, and validation rejection on out-of-range JSON (`main.vel`)

```sh
./build/<target>/release/vel --root examples/json_schema --cache-dir /tmp/vel-json-cache -O2 -o /tmp/vel-json examples/json_schema/main.vel && /tmp/vel-json
```

### 8. [`state_machine/`](state_machine/main.vel) (`protocol.vel`, `main.vel`) (`std.machine`)
Multi-module compile-time validated O(1) finite state machine:
- `machine.builder<ConnState, ConnEvent>("tcp") |> machine.initial(.Closed) |> machine.on(...) |> machine.build()` verified for duplicate transitions at compile time (`protocol.vel`)
- Runtime `machine.step`, `machine.canStep`, `.rodata` `machine.stateName` / `machine.eventName`, and `MachineError.InvalidTransition` handling (`main.vel`)

```sh
./build/<target>/release/vel --root examples/state_machine --cache-dir /tmp/vel-fsm-cache -O2 -o /tmp/vel-fsm examples/state_machine/main.vel && /tmp/vel-fsm
```

### 9. [`borrow_lifetimes/`](borrow_lifetimes/main.vel) (`context.vel`, `main.vel`) (`S13`/`B1`–`B5`, `std.mem.*`)
Multi-module showcase of `vel`'s fast NLL borrow checker:
- Multi-lifetime struct `RequestCtx<'cfg, 'req>` allowing `&'cfg` extraction (`extractHost`) past an inner request buffer scope (`context.vel`, `main.vel`)
- Partial-field method borrow (`self: &mut SplitLedger.{tail, sum}`) concurrent with `&ledger.head`, NLL release after last use, two-phase receiver borrows (`bag.push(bag.len() + 10)`), Polonius early-return (`getOrInsert`), and borrow-safe `ArenaAllocator.allocSlice` + `resetRetainingCapacity` + automatic `Drop` cleanup

```sh
./build/<target>/release/vel --root examples/borrow_lifetimes --cache-dir /tmp/vel-borrow-cache -O2 -o /tmp/vel-borrow examples/borrow_lifetimes/main.vel && /tmp/vel-borrow
```

### 10. [`drop_and_closures/`](drop_and_closures/main.vel) (`guards.vel`, `main.vel`) (`B3`–`B4`, `std.mem.*`)
Multi-module showcase of deterministic `Drop` elaboration and allocator-backed escaping closures & effects:
- `impl Drop for ScopeGuard` verifying exact LIFO destruction order across nested blocks, early `return`, `try`, `fail`, and conditional-move dynamic drop flags (`guards.vel`, `main.vel`)
- Heap-allocated escaping multi-word closures (`Closure.alloc` / `HeapClosure`), escaping effect combinators (`Effect.alloc` / `HeapEffect`), and arena-backed escaping effects (`Effect.allocIn(&mut arena, ...) -> Effect<'b, i32>`), verified leak-free with `--cfg allocChecks`

```sh
./build/<target>/release/vel --root examples/drop_and_closures --cache-dir /tmp/vel-drop-cache -O2 -o /tmp/vel-drop examples/drop_and_closures/main.vel && /tmp/vel-drop
./build/<target>/release/vel --root examples/drop_and_closures -O2 --cfg allocChecks -o /tmp/vel-drop-chk examples/drop_and_closures/main.vel && /tmp/vel-drop-chk
```

### 11. [`tasks_app/`](tasks_app/tasks.vel) (`tasks.vel`, `src/main.vel`, `data/greeting.txt`) (`std.build`, `std.cli`)
Root-level `tasks.vel` task runner, two-tier cached codegen step, and `BuildRequest` v1 build:
- `std.build.Build.step` generating `src/generated_greeting.vel` from `data/greeting.txt` with Tier-1 `stat` caching and Tier-2 128-bit `std.hash` early cutoff (`.vel-cache/steps/gen_greeting.stamp`)
- Custom `b.task` (`info`) and compile-time typed `b.taskCli` (`greet --name Vel --repeat 2`) plus `vel plan` / `vel build` / `vel run`

```sh
cd examples/tasks_app
../../build/<target>/release/vel task --list
../../build/<target>/release/vel plan
../../build/<target>/release/vel build --trace
../../build/<target>/release/vel run
../../build/<target>/release/vel task greet --name Vel --repeat 2
```

### 12. [`fibers_and_io/`](fibers_and_io/main.vel) (`workloads.vel`, `part_local.vel`, `part_parallel.vel`, `part_io_panic.vel`, `main.vel`) (`std.runtime`, `std.io`, `std.sync`, `std.panic`, `std.testing`)
Multi-module showcase of Vel's unified Effect-style fibers, explicit `Io` services, and ambient `Panic`:
- **Part 1 (`LocalScheduler`, `part_local.vel`):** deterministic beat-by-beat stepping (`step()`, `advanceMs()`, `advanceAndRun()`), virtual `TestClock`, `Deferred` / `Latch` / `Queue` / `Semaphore`, `Fiber.poll()`, `Fiber.interrupt()`, `Exit<T, E>` (`Success | Fail | Interrupted`), `Effect.catchAll` bypassing interruption, uninterruptible `Effect.onExit` / `Effect.ensuring` cleanup, and never-polled fiber interruption
- **Part 2 (`WorkStealingScheduler`, `part_parallel.vel`):** running the same `? Runtime` workload (`workloads.vel`) across 4 OS worker threads, `forkLocal` OS-thread-pinned `!Send` work, `FiberScope` structured LIFO cancellation, and `Arc<Mutex<T>>`
- **Part 3 (Explicit `Io` + Ambient `Panic`, `part_io_panic.vel`):** running the same `? Io` effect with zero-syscall `MockIo` (chunk limits + scripted error injection) and real non-blocking POSIX pipe `EventedIo` (both deterministic `pollOnce` on `LocalScheduler` + interruptible `readFdAsync` and background reactor thread on `WorkStealingScheduler`), plus `std.testing.expectPanic` / `expectPanicWithArena` overriding the ambient `Panic` service cleanly, verified leak-free with `--cfg allocChecks`

```sh
./build/<target>/release/vel --root examples/fibers_and_io --cache-dir /tmp/vel-fio-cache -O2 -o /tmp/vel-fio examples/fibers_and_io/main.vel && /tmp/vel-fio
./build/<target>/release/vel --root examples/fibers_and_io --backend=llvm -O2 --cfg allocChecks -o /tmp/vel-fio-chk examples/fibers_and_io/main.vel && /tmp/vel-fio-chk
```

### 13. [`c_interop/`](c_interop/main.vel) (`mylib.h`, `mylib.c`, `main.vel`) (`import c`, `export fn`, `--emit-header`, `std.io`, `std.log`)
Preprocessor-free bidirectional C ↔ Vel interop built directly in one command (mixed `.vel` + `.c` compilation):
- Cached namespaced C header import (`import c "mylib.h" as clib;`) bringing C structs (`clib.Vec2`), constant macros (`clib.MYLIB_BIAS`), and `unsafe`-gated C functions (`clib.vec2_dot`, `clib.call_vel_hook`) into Vel with zero `#include` directives
- Vel-to-C callback export (`pub export fn vel_double(x: i32) -> i32`) called directly from `mylib.c` (`call_vel_hook`), plus `--emit-header` generation of a C header for exported Vel symbols
- Structured logging via `std.log` (`StderrLogger` + `log.infoWith`) and zero-allocation formatted stdout via `std.io.StackBufWriter` + `std.fmt.writeTemplate`

```sh
./build/<target>/release/vel --root examples/c_interop --cache-dir /tmp/vel-cinterop-cache -O2 --emit-header /tmp/vel_exports.h -o /tmp/vel-cinterop examples/c_interop/main.vel examples/c_interop/mylib.c && /tmp/vel-cinterop
./build/<target>/release/vel --root examples/c_interop --backend=llvm -O2 -o /tmp/vel-cinterop-llvm examples/c_interop/main.vel examples/c_interop/mylib.c && /tmp/vel-cinterop-llvm
```

### 14. [`testing/`](testing/main.vel) (`math.vel`, `main.vel`, `custom_runner.vel`, `tasks.vel`) (`S14`, `std.testing`, `std.build`)
Multi-module showcase of Vel's first-class `test` blocks, inferred inline `effect { ... }` blocks, ambient `TestRunner`, custom userland runners, and surgical per-test caching:
- **Tests & inline effect provisioning (`math.vel`):** plain `test "..."` assertions (`expectEq`, `expectEqual`, `expectDeepEq` on structs and tagged enums, `TestRunner.note`), zero-boilerplate inline `run effect { ... } |> Effect.provide(&mut mock) |> Effect.provide(&mut logs)` inside fallible `test "..." ! ConfigError` and `|> Effect.result()`, leak-checked `testAlloc()`, cacheable `tempDir()` + `fs.readFile` I/O, and `expectPanic` capture
- **Co-located tests & entry `main()` (`main.vel`):** `vel run` runs the normal `main()`, while `vel test` mangles `main()` and discovers tests across all reachable modules
- **Custom userland runner (`custom_runner.vel`):** concise Zig-style `TestRunner` implementation iterating `Build.tests()` and providing itself inline via `Effect.provide`
- **Project targets (`tasks.vel`):** `std.build` registering `testing_demo` (`addExe`), default `"unit"` (`addTest`), and custom `"custom"` (`addTest` with `.testRunner = "custom_runner.vel"`)

```sh
# Direct file testing (second run hits per-test cache across all 6 tests)
./build/<target>/release/vel test examples/testing/main.vel -v
./build/<target>/release/vel test examples/testing/main.vel -v

# Pluggable custom userland runner
./build/<target>/release/vel test examples/testing/main.vel --test-runner examples/testing/custom_runner.vel

# Via tasks.vel (vel run + default & custom test targets)
cd examples/testing
../../build/<target>/release/vel run
../../build/<target>/release/vel test --target unit -v
../../build/<target>/release/vel test --target custom
```

Pass `--dump=cache` to inspect per-module `ModuleInterface` cache hits on warm rebuilds.

### 15. [`bench/main.vel`](bench/main.vel) (`std.bench`, `std.text.edit_distance`)

Measure a batch of Levenshtein distances, validate the checksum and emit JSON Lines. See the [benchmark guide](../stdlib/bench/README.md) for running the example and comparing samples.

Use [history.vel](bench/history.vel) to compare labelled runs.

### 16. [WebAssembly bridge](wasm_bridge/README.md)

Compile a Vel guest with LLVM, link its exports and drive it from Node.

### 17. [Perfetto trace](trace/perfetto.vel)

Write a native binary trace with two tracks, structured fields and a W3C trace context. See the [recording guide](../stdlib/trace/README.md).

```sh
vel --stdlib "$PWD/stdlib" -o /tmp/vel-trace examples/trace/perfetto.vel
/tmp/vel-trace > /tmp/example.pftrace
```
