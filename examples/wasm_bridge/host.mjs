// Exercise the real linked module and its exported memory, without WASI.
import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'

const bytes = await readFile(process.argv[2] || 'guest.wasm')
const { instance } = await WebAssembly.instantiate(bytes)
const guest = instance.exports
for (const name of ['memset', 'memcpy', 'memmove', 'memcmp']) assert.equal(guest[name], undefined)
const encoder = new TextEncoder()
const decoder = new TextDecoder('utf-8', { fatal: true })
const request = () => new DataView(guest.memory.buffer, guest.requestPtr(), guest.capacity())
const reply = () => new DataView(guest.memory.buffer, guest.replyPtr(), guest.capacity())
const replyText = (offset, length) => decoder.decode(
  new Uint8Array(guest.memory.buffer, guest.replyPtr() + offset, length)
)

function send(text, serial) {
  const data = encoder.encode(text)
  if (data.length + 8 > guest.capacity()) throw new RangeError('message too long')
  request().setUint32(0, data.length, true)
  new Uint8Array(guest.memory.buffer, guest.requestPtr() + 4, data.length).set(data)
  request().setUint32(data.length + 4, serial, true)
  const size = guest.echo(data.length + 8)
  assert.equal(size, data.length + 8)
  assert.equal(reply().getUint32(0, true), serial)
  assert.equal(reply().getUint32(4, true), data.length)
  return replyText(8, size - 8)
}

for (const text of ['', 'Ciao 🌍', 'foo\0bar', 'a'.repeat(1016)]) {
  assert.equal(send(text, 0xfedcba98), text)
}
assert.equal(guest.echo(guest.capacity() + 1), -1)
request().setUint32(0, 1, true)
request().setUint8(4, 0xff)
assert.equal(guest.echo(9), -1)
request().setUint8(4, 65)
assert.equal(guest.echo(8), -1)
assert.equal(guest.echo(10), -1)

// Resolve two independent calls in reverse order and cancel one stale handle.
function begin() {
  assert.equal(guest.begin(), 16)
  assert.equal(reply().getUint32(0, true), 0xffff0000)
  const key = [reply().getUint32(4, true), reply().getUint32(8, true)]
  assert.equal(guest.poll(...key), 16)
  assert.equal(reply().getUint32(0, true), 0xffff0000)
  return key
}

const first = begin()
const stale = begin()
assert.equal(guest.cancel(...stale), 0)
const second = begin()
assert.equal(stale[0], second[0])
assert.notEqual(stale[1], second[1])
assert.equal(guest.resolve(...stale, 0n), -1)
await new Promise(resolve => setImmediate(resolve))
for (const [key, answer] of [[second, 0x123456789abcdef0n], [first, 42n]]) {
  assert.equal(guest.resolve(...key, answer), 0)
  assert.equal(guest.poll(...key), 16)
  assert.equal(reply().getUint32(0, true), 0)
  assert.equal(reply().getBigUint64(4, true), answer)
  assert.equal(guest.poll(...key), -1)
}

// Stream deliveries append a status word after the result header.
const item = 0, end = 1, batchEnd = 3
assert.equal(guest.countdown(3), 16)
const stream = [reply().getUint32(4, true), reply().getUint32(8, true)]
assert.equal(guest.advance(...stream), 0)
assert.equal(guest.pull(...stream, 0), -1)
for (const batch of [[3n, 2n], [1n]]) {
  assert.equal(guest.pull(...stream, 2), 0)
  for (const value of batch) {
    assert.equal(guest.advance(...stream), 1)
    assert.equal(guest.advance(...stream), 0)
    assert.equal(guest.poll(...stream), 20)
    assert.equal(reply().getUint32(16, true), item)
    assert.equal(reply().getBigUint64(4, true), value)
  }
  assert.equal(guest.pull(...stream, 2), -1)
  const terminal = batch.length < 2
  assert.equal(guest.advance(...stream), terminal ? 1 : 0)
  assert.equal(guest.poll(...stream), 20)
  assert.equal(reply().getUint32(16, true), terminal ? end : batchEnd)
}
assert.equal(guest.advance(...stream), -1)
assert.equal(guest.poll(...stream), -1)

request().setBigUint64(0, 0x4bf92f3577b34da6n, true)
request().setBigUint64(8, 0xa3ce929d0e0e4736n, true)
request().setBigUint64(16, 0x00f067aa0ba902b7n, true)
request().setUint8(24, 1)
assert.equal(guest.traceChild(0n, 0n, 0n), -1)
assert.equal(guest.traceChild(99n, 400n, 25n), 50)
assert.equal(reply().getBigUint64(8, true), 0xa3ce929d0e0e4736n)
assert.equal(reply().getBigUint64(16, true), 99n)
assert.equal(reply().getBigUint64(25, true), 400n)
assert.equal(reply().getBigUint64(33, true), 25n)
assert.equal(replyText(46, 4), 'echo')
console.log('Silk Wasm wire, async and tracing checks passed')
