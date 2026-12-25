// break, return and throw close the iterator of a for...of. A failing effect does not.
import { Effect } from "effect"
const rows = (n) => (function*() { try { yield 1; yield 2 } finally { console.log("closed", n) } })()
const f = Effect.fnUntraced(function*(mode) {
  for (const r of rows(mode)) { yield* Effect.void; if (mode === "break") break; if (mode === "return") return r; if (mode === "throw") throw 1; if (mode === "fail") yield* Effect.fail("e") }
  return "end"
})
for (const m of ["break", "return", "throw", "fail", "run"]) console.log(m, JSON.stringify(Effect.runSyncExit(f(m))))
