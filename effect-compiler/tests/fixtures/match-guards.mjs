// Match compares with ===, accepts only `true` from a guard and evaluates every argument of when.
import { Match } from "effect"
const log = []; const pat = (p) => { log.push(p); return p }
const f = (x) => Match.value(x).pipe(Match.when((n) => n & 1, () => "odd"), Match.when(pat(2), () => "two"), Match.when(pat(3), () => "three"), Match.orElse(() => "other"))
console.log(f(1), f(2), log.join())
const g = (x) => Match.value(x).pipe(Match.when(NaN, () => "nan"), Match.when(0, () => "zero"), Match.orElse(() => "other"))
console.log(g(NaN), g(-0), g(null))
const h = (x) => Match.value(x).pipe(Match.tag("A", (a) => a.v), Match.orElse(() => "other"))
console.log(h(null), h({ _tag: "A", v: 1 }), h("A"))
