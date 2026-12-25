// A traced function keeps its length, receiver, defaults and trailing pipeables.
import { Effect } from "effect"
const svc = { n: 1, get: Effect.fn("svc.get")(function*(a, b = a + 1) { yield* Effect.void; const sp = yield* Effect.withFiber((f) => Effect.succeed(f.currentSpanLocal.name)); return [this.n, a, b, sp].join() }, Effect.map((s, a) => s + "/" + a)) }
console.log(svc.get.length, Effect.runSync(svc.get(5)), Effect.runSync(svc.get(5, 9)))
