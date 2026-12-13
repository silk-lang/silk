// Exercise both streams at the end of linear memory, including empty tails.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'

function load(dir, suite) {
  const wasm = new WebAssembly.Module(readFileSync(join(dir, suite + '.wasm')))
  const {run, memory} = new WebAssembly.Instance(wasm).exports
  memory.grow(2)
  const bytes = Buffer.from(memory.buffer)
  return (op, data, length, n) => {
    const base = bytes.length - length
    bytes.set(data.subarray(0, length), base)
    return run(op, base, n, 1) >>> 0
  }
}

function reference(data, n) {
  const sums = Array(10).fill(0)
  const bins = new Uint32Array(256)
  let token = 0, streak = 0, hash = 0
  for (let i = 0; i < n; i++) {
    const a = data[i], b = data[65536+i], word = data.readUInt32LE(4*i)
    sums[0] += 1 + (a >>> 3)
    if (a < 192) token = (Math.imul(token, 257) + a) >>> 0
    else {
      sums[1] += token
      token = 0
    }
    sums[2] += (a - b) ** 2
    sums[3] += Math.abs(a - b)
    sums[4] += Number(a !== b)
    sums[5] += (word >>> 9) | (word << 23)
    hash = ((hash << 5) ^ (hash >>> 2) ^ a) >>> 0
    streak = a > 63 ? streak + 1 : 0
    sums[7] = Math.max(streak, sums[7])
    bins[a]++
    for (let shift = 0; shift < 32; shift += 8) {
      sums[9] += Math.round(((word >>> shift) & 255) * b / 255) * 2**shift
    }
  }
  sums[1] += token
  sums[6] = hash
  sums[8] = bins.reduce((s, x) => s + x*x, 0)
  return sums.map(x => x >>> 0)
}

let seed = 89314
const random = Buffer.from(Uint8Array.from({length: 131072}, () =>
  (seed = (Math.imul(1664525, seed) + 1013904223) >>> 0) >>> 24))
const opposite = Buffer.alloc(131072)
opposite.fill(255, 65536)
const inputs = [random, Buffer.alloc(131072), Buffer.alloc(131072, 255),
  opposite, Buffer.from(opposite).reverse(), Buffer.alloc(131072, Buffer.from([0, 255, 1, 128, 64, 127, 63]))]
const sizes = [...Array(98).keys(), 255, 1023, 4096, 8191, 16384]
const dirs = process.argv.slice(2)
assert.ok(dirs.length > 0)
for (const dir of dirs) {
  const stream = load(dir, 'streams')
  const histogram = load(dir, 'workloads')
  const transfer = load(dir, 'transfer')
  for (const data of inputs) {
    for (const n of sizes) {
      const answers = reference(data, n)
      const check = (i, actual) => assert.equal(actual, answers[i], [dir, inputs.indexOf(data), n, i].join(' '))
      for (let op = 0; op < 8; op++) {
        const length = op >= 2 && op <= 4 ? 65536+n : op === 5 ? 4*n : n
        check(op, stream(op, data, length, n))
      }
      check(8, histogram(6, data, n, n))
      check(9, transfer(2, data, 65536+n, n))
    }
  }
}
console.log(inputs.length * sizes.length * 10, 'checks passed per configuration across', dirs.length, 'configurations')
