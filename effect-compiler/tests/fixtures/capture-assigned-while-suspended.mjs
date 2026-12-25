// Another closure writes the captured variable while the generator waits.
import { Effect } from "effect"
const poll = () => {
  let attempts = 0
  const bump = Effect.sync(() => { attempts++ })
  return Effect.gen(function*() { while (attempts < 3) { yield* bump } return attempts })
}
console.log(Effect.runSync(poll()))
