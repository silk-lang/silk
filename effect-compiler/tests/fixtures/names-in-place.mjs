// Bodies that stay where they are written see the names around them, on every run.
import { Effect } from "effect"
const log = (effect) => console.log(JSON.stringify([Effect.runSync(effect), Effect.runSync(effect)]))
const $fx = 1
class Counter {
  #n = 0
  add = (step) => { step++; return Effect.gen({ self: this }, function*() { this.#n += yield* Effect.succeed(step); return this.#n }) }
  traced = Effect.fn("traced")(function*(a, b = $fx) { this.#n += yield* Effect.succeed(a); return this.#n + b })
  items() { return Effect.gen({ self: this }, function*() { yield* Effect.void; return [1, 2].map((self) => self * this.#n) }) }
}
const c = new Counter()
log(c.add(1)); log(c.traced(10)); log(c.items())
const counter = () => { let n = 0; return Effect.fnUntraced(function*(by) { n += by; yield* Effect.void; return n }) }
log(counter()(2))
class Config {
  static make = Effect.fnUntraced(function*(name) { yield* Effect.void; return Object.assign(new Config(), { name }) })
  static fallback = Effect.runSync(Effect.gen(function*() { return yield* Config.make("fallback") }))
}
console.log(Config.fallback.name)
log(Effect.gen(function*() {
  var unset
  const peek = () => unset
  const early = [peek(), yield* Effect.sync(peek)]
  return [early, Math.max(yield* Effect.succeed(1), yield* Effect.succeed(2))]
}))
