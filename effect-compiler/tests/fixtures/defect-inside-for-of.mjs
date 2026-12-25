// A defect of a yielded effect is not a throw in the loop body, so the iterator is not closed.
import { Effect } from "effect"
function* rows() { try { yield 1; yield 2 } finally { console.log("cursor closed") } }
const program = Effect.gen(function*() {
  for (const r of rows()) { yield* Effect.sync(() => { if (r === 1) throw new Error("bad row") }) }
})
console.log(Effect.runSyncExit(program)._tag)
