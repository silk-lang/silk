// `yield*` accepts any iterable. An iterator that throws does so inside the generator.
import { Effect } from "effect"
const steps = (fails) => ({
  *[Symbol.iterator]() {
    const a = yield* Effect.sync(() => 1)
    const b = yield Effect.succeed(2)
    if (fails) throw "broken iterator"
    return a + b
  }
})
const load = Effect.fnUntraced(function*(source) {
  yield* [Effect.void, Effect.sync(() => console.log("from an array"))]
  return yield* source
})
const guarded = Effect.fnUntraced(function*(source) {
  try { return yield* source } catch (error) { return "caught " + error } finally { yield* Effect.sync(() => console.log("finally")) }
})
for (const make of [load, guarded]) {
  for (const fails of [false, true]) console.log(JSON.stringify(Effect.runSyncExit(make(steps(fails)))))
}
