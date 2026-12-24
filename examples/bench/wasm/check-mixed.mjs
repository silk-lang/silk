// Exercise vector tails at the end of linear memory, with independent answers.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'

function load(dir, suite) {
  const module = new WebAssembly.Module(readFileSync(`${dir}/${suite}.wasm`))
  const {memory, run} = new WebAssembly.Instance(module).exports
  memory.grow(2)
  const bytes = Buffer.from(memory.buffer)
  return (op, input, n) => {
    const base = bytes.length - input.length
    bytes.set(input, base)
    return run(op, base, n, 1) >>> 0
  }
}

function bits(x) {
  let count = 0
  while (x) {
    x &= x - 1
    count++
  }
  return count
}

function reference(data, n) {
  const sums = Array(12).fill(0)
  let line = false, quoted = false, escaped = false, prev = -1
  for (let i = 0; i < n; i++) {
    const x = data.readUInt32LE(4*i), y = data.readUInt32LE(65536 + 4*i)
    const a = data.readUInt16LE(2*i), b = data.readUInt16LE(65536 + 2*i)
    sums[0] += data.readUInt16BE(4*i) + data.readUInt16BE(4*i + 2)*65536
    sums[1] += ((x >>> 10) & 1023) > 673
    sums[2] += a*a
    sums[3] += bits(x ^ y)
    sums[4] += a*b
    const c = data[i]
    sums[5] += prev !== (c >>> 5)
    prev = c >>> 5
    sums[6] += data.readUInt32LE(65536 + 4*c)
    if (c === 10) line = false
    else if (c === 35) line = true
    else if (line) sums[7]++
    sums[8] += bits(x & y)
    sums[9] += data.readUInt32BE(4*i)
    const cp = x & 0x1fffff
    sums[10] += cp <= 0x10ffff && !(cp >= 0xd800 && cp <= 0xdfff)
    if (escaped) escaped = false
    else if (c === 92) escaped = true
    else if (c === 34) quoted = !quoted
    else if (c === 44 && !quoted) sums[11]++
  }
  return sums.map(x => x >>> 0)
}

const dirs = process.argv.slice(2)
assert.ok(dirs.length > 0)
const modules = dirs.map(dir => ({
  dir, mixed: load(dir, 'mixed'), workloads: load(dir, 'workloads'), transfer: load(dir, 'transfer')
}))
let seed = 7893
const random = Buffer.from(Uint8Array.from({length: 131072}, () =>
  (seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0) >>> 24))
const sparse = Buffer.alloc(131072, 97)
for (let i = 15; i < sparse.length; i += 64) {
  sparse.set([92, 34, 44], i)
  sparse.set([34, 44, 34, 44], i + 16)
}
const boundaries = Buffer.alloc(32)
;[0xd7ff, 0xd800, 0xdfff, 0xe000, 0x10ffff, 0x110000, 673 << 10, 674 << 10]
  .forEach((x,i) => boundaries.writeUInt32LE(x, i*4))
const inputs = [random, sparse, ...[0, 255, [255, 127, 0, 128, 255, 255, 1],
  [44, 92, 34, 34, 92, 92, 44, 34, 44], [35, 35, 97, 10, 98], boundaries]
  .map(x => Buffer.alloc(131072, Array.isArray(x) ? Buffer.from(x) : x))]
const sizes = [...Array(131).keys(), 255, 1024, 4095, 16384]
for (const data of inputs) {
  for (const n of sizes) {
    const answers = reference(data, n)
    for (const {dir, mixed, workloads, transfer} of modules) {
      const check = (index, actual) =>
        assert.equal(actual, answers[index], `${dir} input=${inputs.indexOf(data)} n=${n} op=${index}`)
      const words = data.subarray(0, 4*n)
      const pages = data.subarray(0, 65536 + 4*n)
      for (let op = 0; op < 8; op++) {
        const end = [4*n, 4*n, 2*n, pages.length, 65536+2*n, n, 65536+1024, n][op]
        check(op, mixed(op, data.subarray(0, end), n))
      }
      check(8, workloads(5, pages, n))
      check(9, transfer(0, words, n))
      check(10, transfer(3, words, n))
      check(11, transfer(5, data.subarray(0, n), n))
    }
  }
}
console.log(inputs.length * sizes.length * 12, 'checks passed per configuration across', dirs.length, 'configurations')
