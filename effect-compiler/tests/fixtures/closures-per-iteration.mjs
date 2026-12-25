// Closures made in a loop capture a fresh binding per iteration.
import { Effect } from "effect"
const program = Effect.gen(function*() {
  const thunks = []
  for (let i = 0; i < 3; i++) { const v = yield* Effect.sync(() => i * 10); thunks.push(() => `${i}:${v}`) }
  return thunks.map((t) => t()).join(" ")
})
console.log(Effect.runSync(program))
