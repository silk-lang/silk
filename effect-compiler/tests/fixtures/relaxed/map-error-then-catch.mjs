// With a failure and a defect in one cause, mapError still runs its callback but catch does not recover.
import { Effect } from "effect"
const work = Effect.sync(() => { throw new Error("cleanup bug") }).pipe((fin) => Effect.ensuring(Effect.fail("db"), fin))
const cause = (e) => { const x = Effect.runSyncExit(e); return x._tag + " " + JSON.stringify(x.cause?.reasons.map((r) => r._tag)) }
const src = Effect.failCause((await import("effect")).Cause.fromReasons([...Effect.runSyncExit(Effect.fail("db")).cause.reasons, ...Effect.runSyncExit(Effect.die("bug")).cause.reasons]))
console.log(cause(work.pipe(Effect.mapError((e) => (console.log("mapped", e), e + "!")), Effect.catch((e) => Effect.succeed("recovered " + e)))))
console.log(cause(src.pipe(Effect.mapError((e) => (console.log("mapped", e), e + "!")), Effect.catch((e) => Effect.succeed("recovered " + e)))))
