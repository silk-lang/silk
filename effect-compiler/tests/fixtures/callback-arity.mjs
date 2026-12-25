// An unused parameter asks for an AbortSignal, so it is not dead.
import { Effect } from "effect"
const call = Effect.promise((_signal) => new Promise(() => { const s = _signal; s?.addEventListener("abort", () => console.log("request aborted")) }))
await Effect.runPromise(call.pipe(Effect.timeout(5), Effect.catch(() => Effect.void)))
const probe = Effect.promise((_unused, ...rest) => Promise.resolve("args given: " + (_unused !== undefined)))
console.log(await Effect.runPromise(probe))
