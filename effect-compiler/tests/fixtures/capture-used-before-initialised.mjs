// The generator reads the constant its own expression initialises.
import { Effect, Fiber } from "effect"
const start = () => {
  const fiber = Effect.runFork(Effect.gen(function*() {
    yield* Effect.sleep(1)
    return typeof fiber.id
  }))
  return fiber
}
console.log(JSON.stringify(await Effect.runPromiseExit(Fiber.join(start()))))
