// Test-only link of the compiler runtime. Use a fresh page above guest data.
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'

const bytes = await readFile(process.argv[2])
const { instance } = await WebAssembly.instantiate(bytes)
const { memory, memset, memcpy, memmove, memcmp } = instance.exports
const start = memory.grow(1) * 65536
const actual = new Uint8Array(memory.buffer, start, 32768)
const expected = new Uint8Array(actual.length)
for (let i = 0; i < actual.length; i++) expected[i] = actual[i] = (i * 31) ^ (i >> 8)
for (const n of [0, 1, 2, 3, 4, 5, 9, 33, 1024, 4097, 12277]) {
  assert.equal(memset(start + 7, -257, n), start + 7)
  expected.fill(255, 7, 7 + n)
  assert.deepEqual(actual, expected)
  assert.equal(memcpy(start + 13, start + 16777, n), start + 13)
  expected.copyWithin(13, 16777, 16777 + n)
  assert.deepEqual(actual, expected)
  assert.equal(memcmp(start + 13, start + 16777, n), 0)
  if (n > 0) {
    expected[12 + n] = actual[12 + n] = 0
    expected[16776 + n] = actual[16776 + n] = 255
    assert.ok(memcmp(start + 13, start + 16777, n) < 0)
    assert.ok(memcmp(start + 16777, start + 13, n) > 0)
  }
  for (const [dst, src] of [[11, 13], [13, 11], [9, 9]]) {
    assert.equal(memmove(start + dst, start + src, n), start + dst)
    expected.copyWithin(dst, src, src + n)
    assert.deepEqual(actual, expected)
  }
}
console.log('memory helpers passed')
