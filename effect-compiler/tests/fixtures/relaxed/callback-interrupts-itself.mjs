// A callback aborts the run it belongs to, and the next stage must not run.
// The sleep comes first because runPromise attaches the signal after the synchronous part.
import { Effect } from "effect"
const ac = new AbortController()
const program = Effect.sync(() => 1).pipe(
  Effect.map((n) => { if (n === 1) ac.abort(); return n + 1 }),
  Effect.map((n) => { console.log("charge card", n); return n }))
console.log((await Effect.runPromiseExit(Effect.andThen(Effect.sleep(1), program), { signal: ac.signal }))._tag)
