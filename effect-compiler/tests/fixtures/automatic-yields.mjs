// Fibers that run thousands of operations yield to each other at the same places as before.
import { Effect } from "effect"
const log = []
const items = Array.from({ length: 1500 }, (_, i) => i)
const piped = (name) => Effect.forEach(items, (i) => Effect.sync(() => i).pipe(
  Effect.map((n) => n + 1),
  Effect.map((n) => { if (n % 500 === 0) log.push(name + n) })
), { discard: true })
const step = Effect.fnUntraced(function*(n) { return yield* Effect.sync(() => n + 1) })
const looping = Effect.fnUntraced(function*(name) {
  for (let i = 0; i < 1500; i++) { const n = yield* step(i); if (n % 300 === 0) log.push(name + n) }
})
await Effect.runPromise(Effect.all([piped("a"), piped("b"), looping("c"), looping("d")], { concurrency: 4 }))
console.log(log.join(" "))
