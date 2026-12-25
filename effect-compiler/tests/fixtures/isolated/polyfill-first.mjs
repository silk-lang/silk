// A module imported before effect patches a global that effect reads while it loads.
import "./_polyfill.mjs"
import { Array as Arr, Effect } from "effect"
console.log("effect saw the patched global:", Arr.Array === globalThis.Array)
console.log(Effect.runSync(Effect.gen(function*() { return yield* Effect.succeed("ran") })))
