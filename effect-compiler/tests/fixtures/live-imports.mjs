// The exporting module may reassign an imported binding.
import { Effect } from "effect"
import { prefix, setPrefix, config } from "./_live.mjs"
const tag = () => Effect.succeed(prefix).pipe(Effect.map((p) => p + "!"))
const port = () => Effect.succeed(config.port)
console.log(Effect.runSync(tag()), Effect.runSync(port())); setPrefix("v2"); config.port = 8080
console.log(Effect.runSync(tag()), Effect.runSync(port()))
