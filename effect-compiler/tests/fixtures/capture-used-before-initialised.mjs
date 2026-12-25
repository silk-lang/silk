// The generator reads the constant its own expression initialises, or one of a `switch` clause that did not run.
import { Effect, Fiber } from "effect"
const start = () => {
  const fiber = Effect.runFork(Effect.gen(function*() {
    yield* Effect.sleep(1)
    return typeof fiber.id
  }))
  return fiber
}
console.log(JSON.stringify(await Effect.runPromiseExit(Fiber.join(start()))))
const i = 5
console.log(String(Effect.runSyncExit(Effect.gen(function*() {
  switch (6) { default: let i; break; case (yield* Effect.succeed(1)) + i: return "the outer i" }
}))))
