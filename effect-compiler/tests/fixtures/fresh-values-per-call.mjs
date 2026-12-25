// Each call hands out its own object.
import { Effect, Semaphore } from "effect"
const cart = () => Effect.succeed({ items: [] })
Effect.runSync(cart()).items.push("apple")
console.log(JSON.stringify(Effect.runSync(cart())))
const lock = () => Semaphore.makeUnsafe(1)
console.log(lock() === lock())
