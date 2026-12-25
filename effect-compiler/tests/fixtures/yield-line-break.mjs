// A line break or comment may follow `yield*` but not `yield`.
import { Effect } from "effect"
const program = Effect.gen(function*() {
  const a = yield* // the answer
    Effect.sync(() => 42)
  return a
})
console.log(JSON.stringify(Effect.runSyncExit(program)))
