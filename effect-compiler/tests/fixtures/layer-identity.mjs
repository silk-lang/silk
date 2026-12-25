// A layer built by a function is a new one per call, and memoised by identity.
import { Effect, Layer, Context } from "effect"
class Conn extends Context.Service()("Conn") {} ; class L extends Context.Service()("L") {} ; class R extends Context.Service()("R") {}
let n = 0
const conn = () => Layer.effect(Conn, Effect.sync(() => ++n))
const left = Layer.effect(L, Effect.map(Conn, (c) => "L" + c)).pipe(Layer.provide(conn())), right = Layer.effect(R, Effect.map(Conn, (c) => "R" + c)).pipe(Layer.provide(conn()))
console.log(Effect.runSync(Effect.all([L, R]).pipe(Effect.provide(Layer.mergeAll(left, right)))).join())
