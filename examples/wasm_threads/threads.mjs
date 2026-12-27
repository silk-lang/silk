// Runs one WebAssembly module on several workers, in Node.js and in browsers. A page needs the headers
// `Cross-Origin-Opener-Policy: same-origin` and `Cross-Origin-Embedder-Policy: require-corp` for shared memory.
const isNode = globalThis.process?.versions?.node !== undefined
const Worker = isNode ? (await import('node:worker_threads')).Worker : globalThis.Worker

// What a module built with `-pthread` says about the size of its memory: at most 1 GiB.
const MOST_PAGES = 16384

// The first instance of `module`, and the memory for all of them. How much it needs at least, only its bytes say.
export async function open(module) {
  for (let initial = 16; ; initial *= 2) {
    const memory = new WebAssembly.Memory({ initial, maximum: MOST_PAGES, shared: true })
    try {
      return { memory, instance: await WebAssembly.instantiate(module, { env: { memory } }) }
    } catch (error) {
      if (!(error instanceof WebAssembly.LinkError) || initial === MOST_PAGES) { throw error }
    }
  }
}

// Workers that each have the module on the same memory. A worker runs one thread after another.
export class Threads {
  #module
  #memory
  #idle = []
  #all = []

  constructor(module, memory) {
    this.#module = module
    this.#memory = memory
  }

  // Runs the thread whose `Start` (`std.wasm.threads`) is at the address `start`. Ends when it does, and fails if it
  // traps: what the thread had locked then stays locked, so the program is over.
  run(start) {
    const worker = this.#idle.pop() ?? this.#open()
    return new Promise((resolve, reject) => {
      const [listen, forget] = isNode ? ['on', 'off'] : ['addEventListener', 'removeEventListener']
      const stop = () => {
        worker[forget]('message', ended)
        worker[forget]('error', failed)
      }
      const ended = () => {
        stop()
        this.#idle.push(worker)
        resolve()
      }
      const failed = (event) => {
        stop()
        reject(event.error ?? event)
      }
      worker[listen]('message', ended)
      worker[listen]('error', failed)
      worker.postMessage({ start })
    })
  }

  close() { return Promise.all(this.#all.map((worker) => worker.terminate())) }

  #open() {
    const worker = new Worker(new URL('./worker.mjs', import.meta.url), { type: 'module' })
    worker.postMessage({ module: this.#module, memory: this.#memory })
    this.#all.push(worker)
    return worker
  }
}
