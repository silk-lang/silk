// Keys may hold quotes, and names of the file do not replace those the library uses.
import { Match } from "effect"
class Error { constructor(code) { this.code = code } }
const quote = (c) => Match.value(c).pipe(Match.literals({ '"': () => "double", "'": () => "single" }), Match.orElse(() => "none"))
console.log(['"', "'", "x"].map(quote).join())
const only = (x) => Match.value(x).pipe(Match.when("a", () => 1), Match.exhaustive)
try { only("z") } catch (e) { console.log(e instanceof Error, e.message) }
const seen = []
const any = (x) => Match.value(x).pipe(Match.whenOr((n) => { seen.push(n); return false }, Match.any, () => "any"), Match.orElse(() => "other"))
console.log(any(1), seen.join())
const fallback = (v) => Match.value(v).pipe(Match.orElse((h) => h.fn))()
console.log(fallback({ fn() { return this === undefined } }))
