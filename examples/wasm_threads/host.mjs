// Runs the guest on several workers of Node.js at the same time and checks that they agree on what happened.
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { Threads, open } from './threads.mjs'

const module = await WebAssembly.compile(await readFile(process.argv[2] || 'guest.wasm'))
const { memory, instance } = await open(module)
const guest = instance.exports
const threads = new Threads(module, memory)

// The second round runs on workers that ran threads before.
for (let round = 0; round < 2; round++) {
  const shared = guest.open()
  const starts = Array.from({ length: 8 }, () => guest.begin(shared))
  await Promise.all(starts.map((start) => threads.run(start)))
  for (const start of starts) { guest.end(start) }
  assert.equal(guest.check(shared), 0)
}
await threads.close()
console.log('threads passed')
