import { first } from "./_early-b.mjs"
import { Effect } from "effect"
export function greet(name) { return Effect.gen(function*() { yield* Effect.void; return "hi " + name }) }
export const all = first
