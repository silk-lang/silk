// A rejected run ends the process with the same exit code.
import { Effect } from "effect"
await Effect.runPromise(Effect.gen(function*() {
  yield* Effect.sync(() => console.log("about to fail"))
  return yield* Effect.fail("unhandled")
}))
