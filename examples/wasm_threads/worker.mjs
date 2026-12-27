// One worker of `threads.mjs`: gets the module and its memory first, then the threads to run.
const isNode = globalThis.process?.versions?.node !== undefined
const port = isNode ? (await import('node:worker_threads')).parentPort : globalThis
let exports
let shared

function run({ module, memory, start }) {
  if (module) {
    exports = new WebAssembly.Instance(module, { env: { memory } }).exports
    shared = memory
    return
  }
  // The first words of a `Start`: its stack, its thread-local block, what to call with which argument, and the end.
  const words = new Int32Array(shared.buffer, start, 5)
  const [stack, tls, entry, arg] = words
  let ended = 2
  try {
    exports.__stack_pointer.value = stack
    exports.__wasm_init_tls(tls)
    exports.__indirect_function_table.get(entry)(arg)
    ended = 1
  } finally {
    Atomics.store(words, 4, ended)
    Atomics.notify(words, 4)
  }
  port.postMessage('ended')
}

if (isNode) { port.on('message', run) } else { port.onmessage = (event) => run(event.data) }
