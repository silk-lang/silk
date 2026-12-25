// Every parameter keeps its value when the effect runs again, and running it does not change it.
import { Effect } from "effect"
const f = Effect.fnUntraced(function*(a, b, c, d, e) { yield* Effect.void; return [a, b, c, d, e].join() })
const x = Object.freeze(f(1, 2, 3, 4, 5))
console.log(Effect.runSync(x), Effect.runSync(x))
