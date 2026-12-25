// An element that is not an effect ends the fiber without running handlers.
import { Effect } from "effect"
const lookup = { a: Effect.succeed(1) }
const e = Effect.all([lookup.a, lookup.b]).pipe(Effect.ensuring(Effect.sync(() => console.log("cleanup"))), Effect.catchCause(() => Effect.succeed("recovered")))
console.log(Effect.runSyncExit(e)._tag)
