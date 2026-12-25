// Printing an effect never shows the values its body captures.
import { inspect } from "node:util"
import { Effect } from "effect"
const load = (secret) => Effect.gen(function*() { yield* Effect.void; return secret.password })
const secret = { password: "hunter2" }
secret.self = secret
const effect = load(secret)
console.log([JSON.stringify(effect), String(effect), inspect(effect)].map((text) => text.includes("hunter2")).join())
