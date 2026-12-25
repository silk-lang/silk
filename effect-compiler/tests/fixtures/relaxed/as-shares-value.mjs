// Effect.as(e, value) returns the same object on every run.
import { Effect } from "effect"
const acc = Effect.sync(() => 0).pipe(Effect.map((n) => n), Effect.as([]))
Effect.runSync(acc).push(1)
console.log(JSON.stringify(Effect.runSync(acc)), Effect.runSync(acc) === Effect.runSync(acc))
