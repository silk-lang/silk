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
  --export=traceChild "$work/objects"/*.o -o "$work/guest.wasm"
node examples/wasm_bridge/host.mjs "$work/guest.wasm"
```

The current Vel direct backend targets native machines. The automatic freestanding link expects `main`, so this library module uses LLVM object emission and explicit exports. Keep large scratch buffers in static memory for this single-threaded example. Aggregate initialization on the stack can require a separate C runtime `memset` symbol on this target.

The [guest](guest.vel) exposes fixed request and reply buffers and bounds-checks lengths before slicing. The [host](host.mjs) verifies Unicode, embedded zero bytes, malformed payloads and a full buffer. It then resolves deferred calls in reverse order across an event-loop turn and checks cancellation, stale keys and trace propagation. No WASI runtime or npm packages are needed.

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
