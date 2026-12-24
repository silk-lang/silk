// Independent answers for the library and transfer suites.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'

function opacity(pixel, alpha) {
  let out = 0
  for (let shift = 0; shift < 32; shift += 8) {
    const channel = pixel >>> shift & 255
    out |= Math.round(channel * alpha / 255) << shift
  }
  return out >>> 0
}

// Silk advances a single byte for each invalid sequence, even if a valid
// prefix of a multibyte sequence was consumed before seeing the error.
function lossy(bytes) {
  let sum = 0
  for (let i = 0; i < bytes.length;) {
    const x = bytes[i]
    if (x < 128) { sum += x; i++; continue }
    const width = x < 194 || x > 244 ? 0 : x < 224 ? 2 : x < 240 ? 3 : 4
    let ok = width > 0 && i + width <= bytes.length
    let cp = x & (127 >> width)
    for (let j = 1; ok && j < width; j++) {
      ok = (bytes[i+j] & 192) === 128
      cp = cp * 64 + (bytes[i+j] & 63)
    }
    if (ok && cp >= [0, 0, 128, 2048, 65536][width] && scalar(cp)) {
      sum += cp
      i += width
    } else {
      sum += 0xfffd
      i++
    }
  }
  return sum
}

const scalar = x => x <= 0x10ffff && !(x >= 0xd800 && x <= 0xdfff)
function reference(data, n, rep) {
  const sums = Array(10).fill(0)
  let escaped = false, quoted = false, x = rep
  for (let i = 0; i < n; i++) {
    const a = data[i], b = data[65536+i]
    const src = data.readUInt32LE(4*i), dst = data.readUInt32LE(65536+4*i)
    const fg = opacity(src | 255, src & 255), bg = opacity(dst | 255, dst & 255)
    sums[0] += fg + opacity(bg, 255 - (fg & 255))
    sums[1] += Math.trunc(.75*a + .125*b + (rep & 15)) + Math.trunc(.5*a + 1.5*b + 8)
    sums[3] |= (a === 92) | ((a >= 128) << 1) | ((a === 63 && data[i-1] === 63) << 2) | ((a === 13) << 3)
    sums[4] += data.readUInt32BE(4*i)
    sums[5] += Math.trunc((a+5.25)*(b+2.75))
    sums[6] += opacity(src, b)
    sums[7] += Number(scalar(src & 0x1fffff))
    x = Math.imul(x, 16777619) ^ data[x & 65535]
    if (escaped) escaped = false
    else if (a === 92) escaped = true
    else if (a === 34) quoted = !quoted
    else if (!quoted && a === 44) sums[9]++
  }
  sums[2] = lossy(data.subarray(0, n))
  sums[8] = x
  return sums
}

const dirs = process.argv.slice(2)
assert.ok(dirs.length)
const modules = dirs.map(dir => ['library', 'transfer'].map(suite => {
  const path = join(dir, suite + '.wasm')
  const {memory, run} = new WebAssembly.Instance(new WebAssembly.Module(readFileSync(path))).exports
  const base = memory.grow(2) * 65536
  return {path, run, base, bytes: Buffer.from(memory.buffer, base)}
}))
const input = Buffer.alloc(131072)
let seed = 0x604f, cases = 0
for (const pattern of [0, 255, [34,44,92,34,13,63,63,44], [0xc0,0x80,0xe0,0x9f,0xbf,0xed,0xa0,0x80,0xf4,0x90,0x80,0x80],
  Buffer.from('Hello, 世界 🌐'), null]) {
  if (pattern === null) {
    for (let i = 0; i < input.length; i++) {
      seed = Math.imul(1664525, seed) + 1013904223
      input[i] = seed >>> 24
    }
  } else input.fill(Array.isArray(pattern) ? Buffer.from(pattern) : pattern)
  for (const pair of modules) for (const m of pair) m.bytes.set(input)
  for (const n of [...Array(129).keys(), 255, 1024, 4095, 16384]) {
    const reps = n === 255 ? 35 : 3
    const sums = Array(10).fill(0)
    for (let j = 0; j < reps; j++) {
      reference(input, n - (j & 31) % (n+1), j).forEach((v, k) => { sums[k] += v })
    }
    for (let k = 0; k < sums.length; k++) {
      for (const pair of modules) {
        const {path, run, base} = pair[Number(k >= 4)]
        assert.equal(run(k < 4 ? k : k-4, base, n, reps) >>> 0, sums[k] >>> 0, [path, k, n].join(' '))
      }
      cases++
    }
  }
}
console.log(cases, 'checks passed per configuration across', dirs.length, 'configurations')
