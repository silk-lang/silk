// Private names are only valid inside their class body.
import { Effect } from "effect"
class Counter {
  #n = 41
  next() { return Effect.gen({ self: this }, function*() { yield* Effect.void; return ++this.#n }) }
}
console.log(Effect.runSync(new Counter().next()))
