// Effect.match calls handlers as methods of the options object, Option.match does not.
import { Effect, Option } from "effect"
const handlers = { label: "L", onFailure() { return this.label + "f" }, onSuccess(v) { return this.label + v } }
const p = Effect.match(Effect.succeed(1), handlers); handlers.label = "M"
console.log(Effect.runSync(p))
console.log(Option.match(Option.some(1), { label: "L", onNone() { return 0 }, onSome(v) { return this === undefined } }))
