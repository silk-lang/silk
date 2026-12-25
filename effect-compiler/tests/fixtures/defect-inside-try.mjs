// A throwing thunk is a defect of its effect, which the generator's own try/catch does not see.
import { Effect } from "effect"
const parse = (s) => Effect.gen(function*() { try { return yield* Effect.sync(() => JSON.parse(s)) } catch { return "caught in body" } })
console.log(Effect.runSyncExit(parse("{"))._tag)
