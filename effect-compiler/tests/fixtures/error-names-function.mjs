// A stack trace names the user's functions, without the suffix of generated ones.
import { Cause, Effect } from "effect"
const loadUser = Effect.fnUntraced(function* loadUser(id) { yield* Effect.void; throw new Error("no user " + id) })
const main = Effect.gen(function* main() { return yield* loadUser(1) })
console.log(Cause.pretty(Effect.runSyncExit(main).cause).split("\n").slice(0, 2).map((line) => line.replace(/ \(.*/, "").trim()).join(" "))
