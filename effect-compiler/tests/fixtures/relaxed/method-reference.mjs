// Effect.map(e, o.method) reads the method once and calls it without a receiver.
import { Effect } from "effect"
const fmt = { prefix: "#", show(n) { return (this?.prefix ?? "no receiver ") + n } }
const program = Effect.sync(() => 1).pipe(Effect.map((n) => n + 1), Effect.map(fmt.show))
fmt.show = () => "replaced later"
console.log(Effect.runSync(program))
