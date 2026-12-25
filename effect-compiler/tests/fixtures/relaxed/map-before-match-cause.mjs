// matchCause sees a defect thrown by an earlier map.
import { Effect } from "effect"
const program = (s) => Effect.sync(() => s).pipe(Effect.map((x) => JSON.parse(x)), Effect.matchCause({ onFailure: () => "bad json", onSuccess: (v) => v }))
console.log(Effect.runSyncExit(program("{"))._tag, Effect.runSync(program("1")))
