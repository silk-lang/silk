// `odd` is declared after the generator that captures it.
import { Effect } from "effect"
const make = (n) => {
  const state = { n }
  const even = Effect.gen(function*() { yield* Effect.void; if (state.n === 0) return "even"; state.n--; return yield* odd })
  const odd = Effect.gen(function*() { yield* Effect.void; if (state.n === 0) return "odd"; state.n--; return yield* even })
  return even
}
console.log(Effect.runSync(make(7)))
