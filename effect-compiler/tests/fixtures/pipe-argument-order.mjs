// All arguments of pipe are evaluated before the first stage is applied.
import { Effect } from "effect"
const log = []
const label = (s) => { log.push(s); return s }
const traced = (n) => (self) => { log.push("apply " + n); return self }
Effect.succeed(1).pipe(traced(label("one")), traced(label("two")))
try { Effect.void.pipe(Effect.timeout("bogus"), Effect.withSpan(label("three"))) } catch (e) { log.push("threw") }
console.log(log.join(", "))
