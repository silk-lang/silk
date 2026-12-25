// `greet` is called through an import cycle before the module that declares it has run.
import { Effect } from "effect"
import { all } from "./_early-a.mjs"
console.log(Effect.runSync(all))
