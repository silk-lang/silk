// Patterns and defaults of parameters are evaluated when the effect runs, once per run.
import { Effect, Cause } from "effect"
let ids = 0
const load = Effect.fnUntraced(function*({ id }, attempt = ++ids) { yield* Effect.void; return `${id}#${attempt}` })
const e = load({ id: "a" })
console.log("called", ids, Effect.runSync(e), Effect.runSync(e), ids)
console.log(Effect.runSync(load(null).pipe(Effect.catchDefect(() => Effect.succeed("recovered defect")))))
