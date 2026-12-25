// shouldYield is an extension point: this scheduler lets fibers yield every 8 operations.
import { Effect, Scheduler } from "effect"
class Fair extends Scheduler.MixedScheduler { shouldYield(fiber) { return fiber.currentOpCount >= 8 } }
const log = []
const worker = (n) => Effect.gen(function*() { for (let i = 0; i < 12; i++) yield* Effect.sync(() => { log.push(n + i) }) })
await Effect.runPromise(Effect.all([worker("a"), worker("b")], { concurrency: 2 }).pipe(Effect.provideService(Scheduler.Scheduler, new Fair())))
console.log(log.join(" "))
