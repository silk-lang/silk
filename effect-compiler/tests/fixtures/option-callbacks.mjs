// Callbacks get one argument and no receiver, and are evaluated even for None.
import { Option } from "effect"
const log = []; const mk = (s, f) => { log.push(s); return f }
const cur = { sym: "$", fmt(n) { return (this ? this.sym : "bare ") + n } }
console.log(Option.getOrElse(Option.map(Option.some(5), cur.fmt), () => "-"))
console.log(Option.some("7").pipe(Option.map(parseInt), Option.getOrElse(() => 0)))
console.log(Option.none().pipe(Option.map(mk("f", (x) => x)), Option.getOrElse(mk("d", () => "dflt"))), log.join())
