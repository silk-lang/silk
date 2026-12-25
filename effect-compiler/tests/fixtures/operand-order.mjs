// Operands are read and converted, and assignment targets resolved, before the yield to their right.
import { Context, Effect } from "effect"
const program = Effect.gen(function*() {
  let sum = 1; const o = { x: { n: 0 } }, first = o.x
  const bump = Effect.sync(() => { sum += 10; o.x = { n: 100 }; return 5 })
  sum = sum + (yield* bump)
  o.x.n = yield* bump
  return [sum, first.n, o.x.n].join()
})
console.log(Effect.runSync(program))
const set = globalThis.Set, log = []
const key = { toString() { log.push("key"); return "k" } }
const swap = Effect.sync(() => { log.push("value"); Set = null; return 1 })
console.log(Effect.runSync(Effect.gen(function*() { return [Set, yield* swap] }))[0] === set)
Set = set
console.log(Effect.runSync(Effect.gen(function*() { return { [key]: yield* swap } })).k, log.join())
Set = set
// Typed clients are proxies that take any property read for part of a path.
const client = (path) => new Proxy(() => {}, { get: (_, name) => client([...path, name]), apply: (_, self, args) => [...path, ...args].join("/") })
console.log(Effect.runSync(Effect.gen(function*() { return client([]).users.get(yield* Effect.succeed(1)) })))
// A generator among the operands uses helpers of its own.
const Rows = Context.Service("Rows")
function* count() { return (yield* Rows).length }
console.log(Effect.runSync(Effect.gen(function*() {
  return yield* Effect.gen(function*() { return 1 + (yield* count()) }).pipe(Effect.provideService(Rows, yield* Effect.succeed([1, 2])))
})))
