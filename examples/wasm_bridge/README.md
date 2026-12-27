# Silk guest and Node.js host

This example uses [the WebAssembly standard library](../../stdlib/wasm/). Run from the repository root with Node.js and the [self-hosted compiler](../../compiler/README.md) on your path.

## Direct Wasm32

```sh
set -e
work=$(mktemp -d)
silk --stdlib "$PWD/stdlib" --root examples/wasm_bridge \
  --backend=direct --target wasm32-unknown-unknown -O3 \
  -o "$work/guest.wasm" examples/wasm_bridge/guest.silk
node examples/wasm_bridge/host.mjs "$work/guest.wasm"
```

Direct links a freestanding core module in process. It exposes memory, `main` when present, and explicit `export` functions from the entry module. Functions imported from dependencies remain internal to the module, including the raw memory helpers. At `-O3` the compiler enables SIMD128. Pass `-mno-simd128` for an engine without SIMD. Use LLVM for WASI, Wasm64, relocatable objects, mixed C inputs or debug info. [Threads](../wasm_threads/) work with both.

For throughput, `-O3` can generate extra lookup tables and expand loops whose branches depend on a known iteration count. These optimizations can increase download size even with SIMD disabled. Use `-Os` or `-Oz` when module size matters most.

The [guest](guest.silk) exposes fixed request and reply buffers and bounds-checks lengths before slicing. The [host](host.mjs) verifies Unicode, embedded zero bytes, malformed payloads and a full buffer. It then resolves deferred calls in reverse order across an event-loop turn and checks cancellation, stale keys and trace propagation. No WASI runtime or npm packages are needed.

The host pulls a countdown stream two items at a time. The guest only advances while the host has granted credit and the previous delivery has been consumed. A pending or deferred reply is a 16-byte result header. A stream delivery appends a 4-byte status for an item, stream end, error or batch boundary.

To check the memory helpers themselves, link a separate test module and compare its results with JavaScript typed arrays. Keep these raw address exports out of the application module.

```sh
silk --stdlib "$PWD/stdlib" --root stdlib/wasm \
  --backend=direct --target wasm32-unknown-unknown -O3 \
  -o "$work/memory.wasm" stdlib/wasm/memory.silk
node examples/wasm_bridge/memory.mjs "$work/memory.wasm"
```

## LLVM

LLVM code uses SIMD128 under the same options as Direct, and the bulk memory, sign extension and saturating conversion instructions always.

Use LLVM and `wasm-ld` to choose the guest exports. Silk writes the dependency objects alongside the entry object. Use a fresh directory to keep the link inputs isolated.

```sh
set -e
work=$(mktemp -d)
mkdir "$work/objects"
silk --stdlib "$PWD/stdlib" --root examples/wasm_bridge \
  --backend=llvm --target wasm32-unknown-unknown -O3 -c \
  --out-dir "$work/objects" examples/wasm_bridge/guest.silk
wasm-ld --no-entry --export=requestPtr --export=replyPtr --export=capacity \
  --export=echo --export=begin --export=resolve --export=poll --export=cancel \
  --export=countdown --export=pull --export=advance \
  --export=traceChild "$work/objects"/*.o -o "$work/guest.wasm"
node examples/wasm_bridge/host.mjs "$work/guest.wasm"
```

## Generate TypeScript declarations

Run in the same shell after linking the guest. The [declaration generator](bindings.silk) is a native Silk program.

```sh
silk --stdlib "$PWD/stdlib" --root examples/wasm_bridge \
  -o "$work/bindings" examples/wasm_bridge/bindings.silk
"$work/bindings" "$work/guest.wasm" > "$work/guest.d.ts"
cat "$work/guest.d.ts"
```

Use the declaration next to a TypeScript client targeting ES2020 or later with WebAssembly types.

```ts
import type { GuestExports } from './guest.js'

function complete(instance: WebAssembly.Instance, slot: number, generation: number) {
  const guest = instance.exports as GuestExports
  return guest.resolve(slot, generation, 42n)
}
```
