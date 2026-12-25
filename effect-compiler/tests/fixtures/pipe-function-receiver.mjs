// x.pipe(o.method) does not call the method on `o`.
import { Effect } from "effect"
const metrics = { name: "metrics", track(self) { const who = this === metrics; return Effect.map(self, (v) => [v, who].join()) } }
console.log(Effect.runSync(Effect.succeed(1).pipe(metrics.track)))
