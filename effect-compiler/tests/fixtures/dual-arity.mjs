// provideService with two arguments is data-last, and spread arguments hide how many there are.
import { Effect, Context } from "effect"
class A extends Context.Service()("A") {}
const args = [A, "impl"]
console.log(Effect.runSync(A.pipe(Effect.provideService(...args))), Effect.runSync(Effect.succeed(2).pipe(Effect.map((n) => n * 2))))
const partial = Effect.provideService(A, "x")
console.log(typeof partial, Effect.runSync(partial(A)))
