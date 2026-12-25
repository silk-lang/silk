// `.pipe` belongs to whoever defined it.
import { Context, Effect } from "effect"
class Out { log = []; pipe(...fs) { this.log.push(fs.length); return this } }
const o = new Out()
console.log(o.pipe(Effect.map((n) => n), Effect.asVoid) === o, o.log.join())
class Db extends Context.Service("Db") { static { this.pipe = (...fs) => fs.length } }
console.log(Db.pipe(Effect.asVoid))
