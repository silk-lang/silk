// Integer-like keys run first, but all elements are built in source order.
import { Effect } from "effect"
const log = []; const step = (n) => { log.push("mk" + n); return Effect.sync(() => (log.push("run" + n), n)) }
const e = Effect.all({ b: step("b"), 2: step("2"), a: step("a"), 1: step("1") })
console.log(log.join()); log.length = 0
console.log(JSON.stringify(Effect.runSync(e)), log.join())
