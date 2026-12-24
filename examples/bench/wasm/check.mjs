// Independent answers for the vector reductions and the sliding update.
// Put inputs at the end of memory to expose out-of-bounds vector tails.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'

function distance(a, b) {
  let prev = Array.from({length: b.length + 1}, (_, j) => j)
  for (const x of a) {
    const row = [prev[0] + 1]
    for (let j = 0; j < b.length; j++) {
      row.push(Math.min(row[j] + 1, prev[j + 1] + 1, prev[j] + Number(x !== b[j])))
    }
    prev = row
  }
  return prev[b.length]
}

const tasks = {
  workloads: [
    [0, 1, (s, a) => s + Number(a === 10)],
    [1, 1, (s, a) => s + a],
    [2, 1, (s, a) => s + a * a],
    [3, 2, (s, a, b) => s + a * b],
    [4, 4, (s, a) => Math.max(s, a >>> 0)],
    [8, 1, null]
  ],
  holdout: [
    [0, 1, (s, a) => s + Number((a & 192) !== 128)],
    [1, 1, (s, a, b) => s + a * b],
    [2, 2, (s, a) => s + a * a],
    [3, 4, (s, a) => Math.min(s, a), 2147483647]
  ]
}
const sizes = [...Array(130).keys(), 255, 256, 1023, 4095, 8192, 16384]
const dirs = process.argv.slice(2)
assert.ok(dirs.length, 'Provide a directory containing workloads.wasm and holdout.wasm')
for (const dir of dirs) {
  let cases = 0
  for (const [suite, kernels] of Object.entries(tasks)) {
    const path = join(dir, suite + '.wasm')
    const {memory, run} = new WebAssembly.Instance(new WebAssembly.Module(readFileSync(path))).exports
    memory.grow(2)
    const bytes = new Uint8Array(memory.buffer)
    let seed = 4711
    for (const pattern of ['random', 'zeros', 'high bit', 'ones']) {
      for (let i = bytes.length - 131072; i < bytes.length; i++) {
        seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0
        bytes[i] = pattern === 'random' ? seed >>> 24 : pattern === 'zeros' ? 0 :
          pattern === 'ones' ? 255 : (i % 2 ? 128 : 0)
      }
      for (const [op, width, update, initial = 0] of kernels) {
        const ArrayType = [null, Uint8Array, Int16Array, null, Int32Array][width]
        const pair = (!update || (suite === 'holdout' ? op === 1 : op === 3))
        for (const n of sizes) {
          if ((!update && n > 256) || (suite === 'holdout' && n > 8192)) continue
          const base = bytes.length - width * n - (pair ? 65536 : 0)
          const a = new ArrayType(memory.buffer, base, n)
          const b = pair ? new ArrayType(memory.buffer, base + 65536, n) : a
          const expected = update ? a.reduce((s, x, i) => update(s, x, b[i]), initial) : distance(a, b)
          assert.equal(run(op, base, n, 1) >>> 0, expected >>> 0, [path, op, pattern, n].join(' '))
          cases++
        }
      }
    }
  }
  console.log(dir, cases, 'passed')
}
