// Runs a program of tests for WebAssembly in Node.js (`std.testing.wasm_host` says what it calls here).
// `silk test --target wasm32-unknown-unknown` starts it with the module and the arguments of the test runner.
import { mkdirSync, readFileSync, renameSync, unlinkSync, writeFileSync, writeSync } from 'node:fs'
import { dirname } from 'node:path'
import { Worker, isMainThread, parentPort, workerData } from 'node:worker_threads'
import { fileURLToPath } from 'node:url'

// As a program that SIGABRT and SIGALRM end.
const TRAPPED = 134
const TIMED_OUT = 142

// What a module built with `-pthread` says about the size of its memory: at most 1 GiB.
const MOST_PAGES = 16384

// The module runs on a second thread, so that this one can end a test that never returns, and start threads for one
// that waits for them.
function watch() {
  const [path, ...args] = process.argv.slice(2)
  const start = (workerData) => {
    const worker = new Worker(fileURLToPath(import.meta.url), { workerData })
    worker.on('error', (error) => {
      writeSync(2, `silk: the host of the tests failed: ${error?.stack ?? error}\n`)
      process.exit(TRAPPED)
    })
    return worker
  }
  const worker = start({ path, args })
  let timer
  let status = TRAPPED
  const listen = ({ alarm, exit, thread }) => {
    if (thread) {
      start({ path, args, thread }).on('message', (message) => {
        if (message.exit !== undefined) { process.exit(message.exit) }
        listen(message)
      })
      return
    }
    if (exit !== undefined) { status = exit }
    if (alarm === undefined) { return }
    clearTimeout(timer)
    timer = alarm > 0 ? setTimeout(() => process.exit(TIMED_OUT), alarm * 1000) : undefined
  }
  worker.on('message', listen)
  worker.on('exit', () => process.exit(status))
}

function write(stream, bytes) {
  for (let at = 0; at < bytes.length;) {
    try {
      at += writeSync(stream, bytes, at)
    } catch (error) {
      // Whoever reads a pipe that does not block may need some time.
      if (error.code !== 'EAGAIN') { throw error }
    }
  }
}

function run() {
  const thread = workerData.thread
  const module = thread?.module ?? new WebAssembly.Module(readFileSync(workerData.path))
  let memory
  let exports
  // Memory that threads share is no input for most functions of Node, so these are copies.
  const bytes = (at, len) => Buffer.from(new Uint8Array(memory.buffer, at >>> 0, len >>> 0))
  const text = (at, len) => bytes(at, len).toString()
  const put = (at, data) => new Uint8Array(memory.buffer).set(data, at >>> 0)

  class Left { constructor(token) { this.token = token } }

  const env = {
    __silk_test_call(entry, arg, token) {
      const stack = exports.__stack_pointer.value
      try {
        exports.__indirect_function_table.get(entry)(arg)
      } catch (left) {
        if (!(left instanceof Left) || left.token !== token) { throw left }
      }
      exports.__stack_pointer.value = stack
    },
    __silk_test_leave(token) { throw new Left(token) },
    __silk_test_args(into, capacity) {
      const list = Buffer.from([workerData.path, ...workerData.args].map((arg) => arg + '\0').join(''))
      if (list.length <= capacity) { put(into, list) }
      return list.length
    },
    __silk_test_write(stream, data, len) { write(stream, bytes(data, len)) },
    __silk_test_color: () => process.stdout.isTTY && !process.env.NO_COLOR && process.env.TERM !== 'dumb' ? 1 : 0,
    __silk_test_now: () => performance.now() * 1e6,
    __silk_test_alarm(secs) { parentPort.postMessage({ alarm: secs >>> 0 }) },
    __silk_test_read(path, pathLen, into, capacity) {
      try {
        const data = readFileSync(text(path, pathLen))
        if (data.length <= capacity) { put(into, data) }
        return data.length
      } catch { return -1 }
    },
    __silk_test_save(path, pathLen, data, len) {
      const name = text(path, pathLen)
      try {
        mkdirSync(dirname(name), { recursive: true })
        writeFileSync(`${name}.${process.pid}`, bytes(data, len))
        renameSync(`${name}.${process.pid}`, name)
        return 1
      } catch { return 0 }
    },
    __silk_test_remove(path, pathLen) { try { unlinkSync(text(path, pathLen)) } catch { } },
    __silk_test_start(start) { parentPort.postMessage({ thread: { module, memory, start } }) },
  }

  const imports = {}
  for (const { module: from, name, kind } of WebAssembly.Module.imports(module)) {
    imports[from] ??= {}
    if (from === 'env' && env[name]) { imports[from][name] = env[name] } else if (kind === 'function') {
      imports[from][name] = () => { throw new Error(`the host of the tests has no function \`${from}.${name}\``) }
    }
  }
  const isShared = WebAssembly.Module.imports(module).some(({ kind }) => kind === 'memory')
  try {
    if (thread) {
      // What a thread needs, `std.wasm.threads` says.
      memory = imports.env.memory = thread.memory
      exports = new WebAssembly.Instance(module, imports).exports
      const [stack, tls, entry, arg] = new Uint32Array(memory.buffer, thread.start, 4)
      exports.__stack_pointer.value = stack
      exports.__wasm_init_tls(tls)
      exports.__indirect_function_table.get(entry)(arg)
      return
    }
    // With `-pthread` the memory comes from here. How much the module needs at least, only its bytes say.
    for (let initial = 16; exports === undefined; initial *= 2) {
      if (isShared) { memory = imports.env.memory = new WebAssembly.Memory({ initial, maximum: MOST_PAGES, shared: true }) }
      try {
        exports = new WebAssembly.Instance(module, imports).exports
      } catch (error) {
        if (!isShared || !(error instanceof WebAssembly.LinkError) || initial === MOST_PAGES) { throw error }
      }
    }
    memory ??= exports.memory
    parentPort.postMessage({ exit: exports.main(0, 0) })
  } catch (error) {
    // The compiler starts the program again behind the test that trapped. Frames of this file say nothing new.
    const trace = `${error?.stack ?? error}`.split('\n').filter((line) => !line.includes(import.meta.url))
    write(2, Buffer.from(trace.join('\n') + '\n'))
    parentPort.postMessage({ exit: TRAPPED })
  }
}

if (isMainThread) { watch() } else { run() }
