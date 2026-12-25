// A thunk returning a literal makes a new object per run, and is forked by a concurrent forEach.
import { Effect } from "effect"
const empty = Effect.sync(() => [])
Effect.runSync(empty).push(1); console.log(JSON.stringify(Effect.runSync(empty)))
const p = Effect.gen(function*() { const a = yield* Effect.withFiber((f) => Effect.succeed(f.id)); yield* Effect.forEach([1, 2, 3], () => Effect.sync(() => 0), { concurrency: 3 }); return (yield* Effect.forkChild(Effect.void)).id - a })
console.log("fibers started:", Effect.runSync(p))
