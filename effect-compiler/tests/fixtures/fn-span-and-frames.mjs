// Effect.fn adds a span and the frame of its call site.
import { Effect, Cause } from "effect"
const inner = Effect.withFiber((f) => Effect.succeed(f.currentSpanLocal?.name ?? "no span"))
const named = Effect.fn("getUser")(function*() { return yield* inner })
const boom = Effect.fn("boom")(function*() { return yield* Effect.fail(new Error("x")) })
console.log(Effect.runSync(named()), /at boom \(/.test(Cause.pretty(Effect.runSyncExit(boom()).cause)))
