// Left operands are read, and assignment targets resolved, before the yield to their right.
import { Effect } from "effect"
const program = Effect.gen(function*() {
  let sum = 1; const o = { x: { n: 0 } }, first = o.x
  const bump = Effect.sync(() => { sum += 10; o.x = { n: 100 }; return 5 })
  sum = sum + (yield* bump)
  o.x.n = yield* bump
  return [sum, first.n, o.x.n].join()
})
console.log(Effect.runSync(program))
