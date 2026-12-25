// Effect.when builds its first argument even when the condition is false, and asks again on each run.
import { Effect } from "effect"
let n = 0
const build = () => { console.log("built"); return Effect.sync(() => "ran") }
const e = Effect.when(build(), Effect.sync(() => ++n > 1))
console.log("constructed"); console.log(JSON.stringify([Effect.runSync(e), Effect.runSync(e)]))
