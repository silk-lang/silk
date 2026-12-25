// `this` is undefined in a plain Effect.gen body and the receiver of the call in fnUntraced.
import { Effect } from "effect"
const g = Effect.gen(function*() { yield* Effect.void; return this === undefined })
const svc = { name: "svc", hello: Effect.fnUntraced(function*(x) { yield* Effect.void; return this.name + x }) }
console.log(Effect.runSync(g), Effect.runSync(svc.hello("!")))
