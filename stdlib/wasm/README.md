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
| [`std.wasm.trace_host`](trace_host.silk) | Native host | Transfer a `std.trace.SpanContext` into the guest and record returned spans |
| [`std.wasm.bindgen`](bindgen.silk) | Native host | Generate a TypeScript `GuestExports` interface |

The first five modules require no OS services or allocator. The host modules use the regular native library. The APIs adapt the [Silk Wasm bridge](https://github.com/silk-lang/silk/tree/2a50c925b/stdlib/silk/wasm) under its [MIT license](../LICENSE-silk).

A program for `wasm32-unknown-unknown` has no operating system and no C library. The standard library fills in what it can:

- `@memcpy`, `@memmove` and `@memset` of any size need no import. They become an instruction where the module may use it, and otherwise a call of a function that the compiler adds, unless the program defines one of that name. When linking `-c` objects with `wasm-ld` yourself, add `import std.wasm.memory` at the guest root, or leave it out if the linker already has these symbols. Keep these unchecked functions out of the module's public exports.
- `@wasmMemorySize()` returns the size of the memory in pages of 64 KiB, and `@wasmMemoryGrow(pages)` adds pages and returns the old size, or the highest `usize` if there is no room.
- [`WasmAllocator`](../mem/wasm.silk) from `std.mem` is a general allocator over that memory. It grows the memory when nothing fits. A freed block of up to 32 KiB serves later ones of about its size, and larger ones join their free neighbors and serve any size. `SystemAllocator` is the same heap on this target. The program may also grow the memory itself: the heap only uses the pages that it added.
- The locks of `std.sync` work for the one thread there is. Waiting for a lock that is already held can never end, so it traps.
- `std.math` uses [`std.math.portable`](../math/portable/), and WebAssembly's own instructions for `sqrt`, `floor`, `ceil` and `trunc`.
- Modules that need files, processes, sockets, threads or clocks do not compile, and the message names the target and the import that led there.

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
