// succeed(x) reads x when it is built. The callback of map runs once per run.
import { Effect } from "effect"
const jobs = []
let i = 0
while (i < 3) { jobs.push(Effect.succeed(i).pipe(Effect.map((n) => n * 2))); i++ }
console.log(jobs.map((job) => Effect.runSync(job)).join())
let calls = 0
const id = Effect.succeed("id-").pipe(Effect.map((prefix) => prefix + ++calls))
console.log(calls, Effect.runSync(id), Effect.runSync(id))
