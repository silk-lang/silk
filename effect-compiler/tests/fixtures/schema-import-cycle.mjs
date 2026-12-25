// Two modules import each other. A schema built in a function works, at module scope it would not.
import { decodeOrder } from "./_cycle-a.mjs"
import { decodeUser } from "./_cycle-b.mjs"
console.log(JSON.stringify([decodeOrder({ order: { id: 1 }, by: { name: "x" } }), decodeUser({ user: { name: "y" } })]))
