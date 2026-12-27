# WebAssembly

The [working example](../../examples/wasm_bridge/) compiles a freestanding Silk guest, passes strings through its linear memory, resolves deferred operations out of order in Node.js, propagates tracing IDs and generates TypeScript declarations from the linked module.

| Import | Runs in | Purpose |
| --- | --- | --- |
| [`std.wasm.bridge`](bridge.silk) | Guest and host | Checked positional wire format and result headers |
| [`std.wasm.codec`](codec.silk) | Guest and host | Reflection-driven positional record codecs |
| [`std.wasm.handles`](handles.silk) | Guest and host | Generation-checked keys into caller-owned slots |
| [`std.wasm.async_bridge`](async_bridge.silk) | Guest and host | Deferred completion, cancellation, stream credit and polling |
| [`std.wasm.trace_bridge`](trace_bridge.silk) | Guest and host | Explicit trace contexts and completed span records |
| [`std.wasm.memory`](memory.silk) | Freestanding guest | `memcpy`, `memmove`, `memset` and `memcmp`, which the compiler adds to programs that call them |
| [`std.wasm.threads`](threads.silk) | Freestanding guest | What a thread needs that the host starts in a worker, with `-pthread` |
| [`std.wasm.workers`](workers.silk) | Freestanding guest | The workers that `std.thread` runs its threads on, with `-pthread` |
| [`std.wasm.trace_host`](trace_host.silk) | Native host | Transfer a `std.trace.SpanContext` into the guest and record returned spans |
| [`std.wasm.bindgen`](bindgen.silk) | Native host | Generate a TypeScript `GuestExports` interface |

The modules of the guest require no OS services or allocator. The host modules use the regular native library. The APIs adapt the [Silk Wasm bridge](https://github.com/silk-lang/silk/tree/2a50c925b/stdlib/silk/wasm) under its [MIT license](../LICENSE-silk).

A program for `wasm32-unknown-unknown` has no operating system and no C library. The standard library fills in what it can:

- `@memcpy`, `@memmove` and `@memset` of any size need no import. They become an instruction where the module may use it, and otherwise a call of a function that the compiler adds, unless the program defines one of that name. When linking `-c` objects with `wasm-ld` yourself, add `import std.wasm.memory` at the guest root, or leave it out if the linker already has these symbols. Keep these unchecked functions out of the module's public exports.
- `@wasmMemorySize()` returns the size of the memory in pages of 64 KiB, and `@wasmMemoryGrow(pages)` adds pages and returns the old size, or the highest `usize` if there is no room.
- The stack has 1 MiB on both backends, and `-Wl,-z,stack-size=N` gives it N bytes, a multiple of 16. It lies at the start of the memory, so an overflow traps.
- A module has no names of functions, unless `-Wl,--strip-debug` asks for them, for profiles and for a list of what makes it large.
- [`WasmAllocator`](../mem/wasm.silk) from `std.mem` is a general allocator over that memory. It grows the memory when nothing fits. A freed block of up to 32 KiB serves later ones of about its size, and larger ones join their free neighbors and serve any size. `SystemAllocator` is the same heap on this target. The program may also grow the memory itself: the heap only uses the pages that it added.
- The locks of `std.sync` work for the one thread there is. Waiting for a lock that is already held can never end, so it traps. With `-pthread` they are for [several threads](#threads).
- `std.math` uses [`std.math.portable`](../math/portable/), and WebAssembly's own instructions for `sqrt`, `floor`, `ceil` and `trunc`.
- Modules that need files, processes, sockets, threads or clocks do not compile, and the message names the target and the import that led there.

## Threads

`-pthread` builds a module for `wasm32-unknown-unknown` whose memory several workers share, on both backends. A module without it does not change.

- The module imports the memory as `env.memory` instead of exporting one. The host makes it with `shared: true` and a maximum of 16384 pages (1 GiB). `WebAssembly.LinkError` says that its initial size is below what the module needs.
- The first instance fills the memory in, and later ones leave it as it is.
- Atomic operations, also those of `std.sync.atomic`, are atomic between the threads. The locks and condition variables of `std.sync` wait and wake with the instructions for that. There is no clock: a wait with a limit that was woken for nothing starts again with the whole time.
- The main thread of a browser may not wait. It may use `tryLock`, atomic operations and `WasmAllocator`, whose lock spins, while `Mutex.lock` traps if it has to wait.
- `Build.cfg("wasmThreads")` is true. In `static if` with it, `unsafe` code has `@wasmAtomicWait32(p, expected, timeoutNs)`, which returns 0 when woken, 1 if the value was another one and 2 after the time, `@wasmAtomicNotify(p, count)`, which returns how many it woke, and `@wasmTlsSize()` and `@wasmTlsAlign()` for the thread-local objects.

WebAssembly cannot start a thread. `threads.prepare` allocates a stack and the thread-local objects for one, and the host runs it in a worker. [threads.silk](threads.silk) lists the four steps for that, and the [example](../../examples/wasm_threads/) has a host for Node.js and browsers. How a guest asks its host for a thread is up to the program.

`std.thread` works once the host runs some workers from [`workers.worker`](workers.silk): `spawn`, `scope` and `join` are the same as elsewhere, and a thread for which no worker is free does not start (`ThreadError.SpawnFailed`). `workers.startWith` is for a host that can start another one meanwhile. The runtimes of `std.runtime` are not there, as WebAssembly cannot switch between the stacks of fibers.

`silk test --target wasm32-unknown-unknown -pthread` runs tests in such a module. A test can use `std.thread`, and starts on one thread.

## Wire format

Create a `WireReader.new(input)` or `WireWriter.new(output)` with a caller-owned byte slice. Check every returned `Result`. A failed primitive read or write leaves its position unchanged. `reader.finish()` rejects unconsumed data. `writer.asBytes()` returns just the populated prefix.

- Integers of widths 8, 16, 32 and 64 use little-endian order. For wasm32 pointer-sized values, explicitly check the range and use `readU32` or `writeU32`. Floating-point values preserve their IEEE bits.
- Boolean and option discriminants use one byte, 0 or 1. Use `readBool` and `writeBool` for both.
- Byte arrays and strings use a u32 byte count followed by that many bytes. Strings must be valid UTF-8. Reader results borrow the original input.
- A result header occupies 16 bytes. Its four u32 words are `tag`, `ptr`, `len`, `cap`. The tags are 0 for success, 1 for a guest defect, 2 plus a variant index for declared errors, and 0xffff0000 for pending work.
- With `cap == 0`, the second and third words can represent a scalar's low and high bits or a handle's slot and generation. Use the function's ABI to distinguish the representations. For a byte payload use `header.payload(memory)`, which checks the entire capacity, rejects nonempty null ranges and returns the populated prefix. Empty payloads use three zero words.

The application owns storage. Header and handle copies never allocate or release memory. Keep a payload alive while it is queued. Copy guest results before the next call if buffers are shared. Do not hold a JS view across memory growth. Reject out-of-bounds inputs before building a guest slice. The example has the guest choose both addresses so the host supplies only a checked length.

## Typed records

Use `codec.encodeInto(&value, output)` for the written prefix length and `codec.decode(input, &mut value)` to decode exactly one complete value. Decoding commits to the destination only on success. Strings borrow the input. Discard partial output on encoding failure. For concatenated values, `codec.readValue` and `codec.writeValue` operate on existing cursors. Discard the cursor and partially decoded data if either fails.

Define Copy records with **public fields** and fixed-width numeric types. Reflection walks fields in declaration order without native alignment or padding. Arrays contain consecutive elements with no count. An option adds a one-byte boolean, followed by its value for Some. Other enums use a u32 zero-based declaration index followed by the active payload, regardless of explicit native discriminants. Reordering fields or variants changes the wire contract. Use `u32` for a wasm32 size on both sides to avoid differences in native pointer width.

```silk
import std.wasm.codec
import std.wasm.bridge { WireError }

struct Packet<'a> { pub sequence: u32, pub payload: str<'a> }

fn roundTrip(input: &[u8], output: &mut [u8]) -> Result<usize, WireError> {
  var packet: Packet = {}
  try codec.decode(input, &mut packet)
  return codec.encodeInto(&packet, output)
}
```

## Resources and asynchronous results

Allocate a zero-initialized array of `Slot<T>` once for a table. Use `insert`, `get`, `getMut`, `remove` and `clear` on that same storage. Values must be Copy. Slots remain at fixed addresses. Keys are scoped to their table and instance, and never authorize access on their own. A retired key cannot address a replacement value. Generation 0 is invalid, and a slot is retired permanently at the generation limit. Do not reset or copy a live table, keep references across reentry, or call one instance concurrently.

For asynchronous calls, wrap a persistent slot array with `Runtime.new(slots[..])`. Each operation has room for one result header. The host drives scheduling and owns external work. No thread, fiber or clock is started.

1. Start with `startDeferred()`, then send the key in `ResultHeader.handle(TAG_PENDING, key)`. Once the host finishes, deliver a final header with `finishDeferred(key, header)`.
2. For a stream call `openStream()` and `pull(key, count)` with positive credit. Check `demand(key)` before advancing the producer. Each successful `publish` consumes one credit. Poll between publications. When no more items are available right now, call `endBatch` to surrender unused credit. A new pull is legal after consuming `BatchEnd`. `finishStream` can terminate a batch early once outstanding deliveries are consumed.
3. `poll(key)` returns `Ok(None)` while idle, or a delivery with a status and a header. A deferred completion, stream end or error consumes the key. `Busy` means a previous delivery or batch still needs attention.
4. Use `cancel` to invalidate one key or `shutdown` to invalidate all keys. The host must also stop its own timers and tasks and reclaim any queued payload storage. Late completions return `Stale`.

## Tracing

Use `trace_host.fromContext` on a W3C span context and call `Context.write` to serialize 25 bytes. The fields are trace high, trace low and span ID as u64, then an unsigned flags byte. In the guest, `Context.read` and `child(newId)` preserve the trace and flags. The host supplies a fresh nonzero child ID and times from a common monotonic clock.

`Span.write` appends the context, u64 start and duration in nanoseconds, outcome byte (success, failed, cancelled) and a length-prefixed UTF-8 name. Pass exactly one record to `trace_host.record` for the native recorder. Malformed and trailing data are rejected before recording.

## Binding generation

`bindgen.declarations(alloc, wasm)` returns an owned TypeScript declaration buffer. The generator reads a linked core v1 module's type, import, function and export sections, including imported function index offsets. It quotes exported names and maps i64 to `bigint`, other scalar numbers to `number`, and multiple results to tuples. It supports ordinary numeric function signatures, memories, tables and globals. Reference-typed and SIMD function signatures, tags and shared or memory64 imports are unsupported. Limits include 65,536 entries per inspected section, 128 parameters or results per signature, and 16 MiB of output.

Pass a validated module. This is an ABI inspector. It skips code and unrelated sections and cannot recover Silk source names for parameters, signedness or higher-level codecs. Linker-selected exports determine the output. Host code handles instantiation, typed errors, memory ownership and Promise integration explicitly.
