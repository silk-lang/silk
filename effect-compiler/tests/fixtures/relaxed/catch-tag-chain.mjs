// The handler of the first catchTag fails with the tag of the second.
import { Effect, Data } from "effect"
class Stale extends Data.TaggedError("Stale") {} ; class Missing extends Data.TaggedError("Missing") {}
const refresh = Effect.fail(new Missing())
console.log(JSON.stringify(Effect.runSyncExit(Effect.fail(new Stale()).pipe(Effect.catchTag("Stale", () => refresh), Effect.catchTag("Missing", () => Effect.succeed("default"))))))
