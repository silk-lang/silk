# Vel guest and Node.js host

This example uses [the WebAssembly standard library](../../stdlib/wasm/). It requires Vel with LLVM, `wasm-ld` and Node.js. Run from the repository root. Use a fresh object directory so another build's objects cannot enter the module.

```sh
set -e
work=$(mktemp -d)
mkdir "$work/objects"
vel --stdlib "$PWD/stdlib" --root examples/wasm_bridge \
  --backend=llvm --target wasm32-unknown-unknown -O3 -c \
  --out-dir "$work/objects" examples/wasm_bridge/guest.vel
wasm-ld --no-entry --export=requestPtr --export=replyPtr --export=capacity \
  --export=echo --export=begin --export=resolve --export=poll --export=cancel \
  --export=countdown --export=pull --export=advance \
  --export=traceChild "$work/objects"/*.o -o "$work/guest.wasm"
node examples/wasm_bridge/host.mjs "$work/guest.wasm"
```

The current Vel direct backend targets native machines. The automatic freestanding link expects `main`, so this library module uses LLVM object emission and explicit exports. The guest imports `std.wasm.memory` to supply compiler-generated memory operations without linking a C library.

The [guest](guest.vel) exposes fixed request and reply buffers and bounds-checks lengths before slicing. The [host](host.mjs) verifies Unicode, embedded zero bytes, malformed payloads and a full buffer. It then resolves deferred calls in reverse order across an event-loop turn and checks cancellation, stale keys and trace propagation. No WASI runtime or npm packages are needed.

The host pulls a countdown stream two items at a time. The guest only advances while the host has granted credit and the previous delivery has been consumed. A pending or deferred reply is a 16-byte result header. A stream delivery appends a 4-byte status for an item, stream end, error or batch boundary.

To check the memory helpers themselves, link a separate test module and compare its results with JavaScript typed arrays. Keep these raw address exports out of the application module.

```sh
wasm-ld --no-entry --export=memset --export=memcpy --export=memmove --export=memcmp \
  "$work/objects"/*.o -o "$work/memory.wasm"
node examples/wasm_bridge/memory.mjs "$work/memory.wasm"
```

## Generate TypeScript declarations

Run in the same shell after linking the guest. The [declaration generator](bindings.vel) is a native Vel program.

```sh
vel --stdlib "$PWD/stdlib" --root examples/wasm_bridge \
  -o "$work/bindings" examples/wasm_bridge/bindings.vel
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
