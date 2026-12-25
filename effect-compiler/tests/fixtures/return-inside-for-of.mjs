// `return yield* effect` closes the iterator after the effect has succeeded.
import { Effect } from "effect"
const log = []
const rows = () => (function*() { try { yield 1; yield 2 } finally { log.push("cursor closed") } })()
const use = (r) => Effect.sync(() => { log.push("using row"); return r })
const f = Effect.fnUntraced(function*() { for (const r of rows()) return yield* use(r) })
Effect.runSync(f()); console.log(log.join(", "))
