// Node.js 22+; see README.md for the suite entry points.
import assert from 'node:assert/strict'
import { readFileSync, writeFileSync } from 'node:fs'

const suites = {
  streams: [
    ["Coarse histogram", 8192, 80], ["Token hash", 8192, 40],
    ["Squared error", 8192, 120], ["Absolute error", 8192, 100],
    ["Byte mismatches", 8192, 100], ["Word rotation", 4096, 120],
    ["Rolling hash", 8192, 50], ["Longest streak", 8192, 60]
  ],
  mixed: [
    ['Swap byte pairs', 4096, 90], ['Field threshold', 4096, 100],
    ['Unsigned energy', 4096, 120], ['Hamming distance', 4096, 100],
    ['Unsigned correlation', 4096, 100], ['Run count', 8192, 65],
    ['Palette lookup', 8192, 75], ['Line comments', 8192, 60]
  ],
  transfer: [
    ["Network words", 4096, 80], ["Rectangle area", 4096, 60],
    ["Pixel opacity", 4096, 60], ["Unicode scalars", 4096, 60],
    ["Dependent reads", 8192, 60], ["Quoted delimiters", 8192, 90]
  ],
  library: [
    ['Alpha compositing', 4096, 50], ['Affine transform', 4096, 40],
    ['Lossy UTF-8 decode', 4096, 45], ['Source scan', 8192, 180]
  ],
  workloads: [
    ['Delimiter count', 8192, 300], ['Image brightness', 8192, 300],
    ['Signal energy', 8192, 300], ['Audio correlation', 8192, 250],
    ['Peak sample', 8192, 200], ['Bitmap intersection', 8192, 200],
    ['Histogram', 8192, 150], ['Decimal parsing', 8192, 45],
    ['Edit distance', 160, 25], ['Sparse gather', 8192, 200],
    ['IIR filter', 8192, 60], ['Mandelbrot', 4096, 10]
  ],
  holdout: [
    ['UTF-8 length', 8192, 300], ['Image similarity', 8192, 220],
    ['PCM energy', 8192, 220], ['Minimum cost', 8192, 200],
    ['Heap sort', 512, 55], ['Graph traversal', 1024, 150],
    ['Binary search', 512, 50], ['Prime sieve', 8192, 90]
  ]
}
const [suite, rounds, output, ...paths] = process.argv.slice(2)
assert.ok(suites[suite] && paths.length >= 2 && +rounds > 0 && +rounds % 2 === 1)
const tasks = suites[suite]
let seed = 634721
function random() {
  seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0
  return seed
}
function shuffle(length) {
  const a = Array.from({length}, (_, i) => i)
  for (let j = length - 1; j > 0; j--) {
    const i = random() % (j + 1)
    ;[a[i], a[j]] = [a[j], a[i]]
  }
  return a
}
const input = Uint8Array.from({length: 131072}, () => random() >>> 24)
const digits = input.map(x => x < 48 ? 10 : 48 + x % 10)
const modules = paths.map(path => {
  const {memory, run} = new WebAssembly.Instance(new WebAssembly.Module(readFileSync(path))).exports
  const base = memory.grow(2) * 65536
  return {run, base, bytes: new Uint8Array(memory.buffer, base)}
})
const results = []
for (let trial = -5; trial < +rounds; trial++) {
  const row = []
  for (const i of shuffle(tasks.length)) {
    const [name, size, count] = tasks[i]
    const data = name === 'Decimal parsing' ? digits : input
    const times = []
    let expected
    for (const k of shuffle(modules.length)) {
      const {run, base, bytes} = modules[k]
      bytes.set(data)
      const start = process.hrtime.bigint()
      const result = run(i, base, size, count)
      times[k] = Number(process.hrtime.bigint() - start) / count
      expected ??= result
      assert.equal(result, expected, name)
    }
    row[i] = times
  }
  if (trial >= 0) results.push(row)
}
writeFileSync(output, JSON.stringify({suite, tasks, paths, results}))
const geo = paths.map(() => 1)
for (const [i, [name]] of tasks.entries()) {
  const med = paths.map((_, k) => results.map(row => row[i][k]).sort((a, b) => a - b)[Math.floor(rounds / 2)])
  console.log(name, ...med.map(Math.round))
  med.forEach((v, k) => { geo[k] *= (v / med[1]) ** (1 / tasks.length) })
}
console.log('Geometric mean relative to second module', geo)
