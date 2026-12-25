// `.pipe` belongs to whoever defined it.
import { Effect } from "effect"
class Out { log = []; pipe(...fs) { this.log.push(fs.length); return this } }
const o = new Out()
console.log(o.pipe(Effect.map((n) => n), Effect.asVoid) === o, o.log.join())
