# WebAssembly threads

Runs one Silk module on several workers that share its memory. Run from the repository root with Node.js and the [self-hosted compiler](../../compiler/README.md) on your path.

```sh
set -e
work=$(mktemp -d)
silk --stdlib "$PWD/stdlib" --root examples/wasm_threads \
  --target wasm32-unknown-unknown -pthread -O2 \
  -o "$work/guest.wasm" examples/wasm_threads/guest.silk
node examples/wasm_threads/host.mjs "$work/guest.wasm"
```

Both `--backend=direct` and `--backend=llvm` work. `-pthread` makes the memory shared, and [the guide](../../stdlib/wasm/README.md#threads) says what else changes.

| File | Purpose |
| --- | --- |
| [guest.silk](guest.silk) | Eight threads count with an atomic and under a lock, pass numbers through a queue of eight, use the allocator and have a thread-local object each. Then four threads of `std.thread` add up numbers |
| [threads.mjs](threads.mjs) | Makes the memory and runs threads on workers, in Node.js and in browsers |
| [worker.mjs](worker.mjs) | One worker: sets the stack and the thread-local objects, calls the thread and says when it ended |
| [host.mjs](host.mjs) | Starts the threads twice and checks what they did, and then the workers for `std.thread` |

WebAssembly cannot start a thread, so the guest prepares one with [`std.wasm.threads`](../../stdlib/wasm/threads.silk) and the host runs it. `std.thread` starts its threads on the workers of [`std.wasm.workers`](../../stdlib/wasm/workers.silk), which the host runs in the same way.

## In a browser

[threads.mjs](threads.mjs) and [worker.mjs](worker.mjs) work there too. Shared memory needs a page that is isolated from others. Serve it with these headers:

```
Cross-Origin-Opener-Policy: same-origin
Cross-Origin-Embedder-Policy: require-corp
```

The main thread of a page may not wait. Await `threads.run(start)` before calling `end` or `check`, so that no lock is held, or call the guest only from workers.
