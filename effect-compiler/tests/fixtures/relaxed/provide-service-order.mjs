// Of two values for one service the first listed wins, and all are evaluated from left to right.
import { Effect, Context } from "effect"
class A extends Context.Service()("A") {} ; class B extends Context.Service()("B") {}
const log = []; const mk = (s) => { log.push(s); return s }
console.log(Effect.runSync(Effect.all([A, B]).pipe(Effect.provideService(A, mk("a1")), Effect.provideService(B, mk("b")), Effect.provideService(A, mk("a2")))).join(), log.join())
console.log(Effect.runSync(Effect.all([A, B]).pipe(Effect.provideService(A, { a: 1 }), Effect.provideService(B, 2)))[0].a)
