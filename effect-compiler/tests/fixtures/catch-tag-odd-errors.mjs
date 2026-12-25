// Errors may be null, undefined or strings.
import { Effect } from "effect"
const f = (e) => Effect.runSyncExit(Effect.fail(e).pipe(Effect.catchTag("A", () => Effect.succeed("ok"))))
for (const e of [null, undefined, "A", { _tag: "A" }]) console.log(JSON.stringify(f(e)))
