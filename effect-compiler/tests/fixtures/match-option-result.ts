// Pure data-type code: Match, Option, Result, Array pipelines, and the generator syntax of Option/Result.
import { Array as Arr, Match, Option, Order, pipe, Predicate, Record, Result } from "effect"

type Command =
  | { readonly _tag: "Move"; readonly dx: number; readonly dy: number }
  | { readonly _tag: "Say"; readonly text: string }
  | { readonly _tag: "Stop" }

const render = Match.type<Command>().pipe(
  Match.tag("Move", ({ dx, dy }) => `move ${dx},${dy}`),
  Match.tag("Say", (c) => `say ${c.text}`),
  Match.tag("Stop", () => "stop"),
  Match.exhaustive
)

const classify = (input: unknown): string =>
  Match.value(input).pipe(
    Match.when(Match.number, (n) => (n > 10 ? "big" : "small")),
    Match.when(Match.string, (s) => `str:${s.length}`),
    Match.when({ kind: "event", payload: Match.defined }, (e) => `event:${String(e.payload)}`),
    Match.whenOr(null, undefined, () => "nothing"),
    Match.orElse(() => "other")
  )

const evaluate = (c: Command) =>
  Match.valueTags(c, {
    Move: ({ dx, dy }) => Math.hypot(dx, dy),
    Say: ({ text }) => text.length,
    Stop: () => 0
  })

const parseInt10 = Option.liftPredicate((n: number) => Number.isInteger(n))
const config: Record<string, string | undefined> = { port: "8080", host: "localhost", bad: "x1" }
const lookup = (key: string) => Option.fromUndefinedOr(config[key])
const port = (key: string) =>
  lookup(key).pipe(
    Option.map(Number),
    Option.flatMap(parseInt10),
    Option.filter((n) => n > 0),
    Option.match({ onNone: () => `${key}: none`, onSome: (n) => `${key}: ${n + 1}` })
  )

const address = Option.gen(function*() {
  const host = yield* lookup("host")
  const p = yield* Option.map(lookup("port"), Number)
  return `${host}:${p}`
})
const missing = Option.gen(function*() {
  yield* lookup("nope")
  return "unreachable"
})

const divide = (a: number, b: number): Result.Result<number, string> =>
  b === 0 ? Result.fail(`div ${a}/0`) : Result.succeed(a / b)
const computation = (b: number) =>
  Result.gen(function*() {
    const x = yield* divide(100, b)
    const y = yield* divide(x, 5)
    return x + y
  })

const words = ["pear", "fig", "apple", "kiwi", "banana", "date"]
const report = pipe(
  words,
  Arr.filter((w) => w.length > 3),
  Arr.sortBy(Order.mapInput(Order.Number, (w: string) => w.length), Order.String),
  Arr.map((w, i) => `${i}.${w}`),
  Arr.join(" ")
)
const grouped = Record.map(Arr.groupBy(words, (w) => String(w.length)), (ws) => ws.length)

for (const c of [{ _tag: "Move", dx: 3, dy: 4 }, { _tag: "Say", text: "hey" }, { _tag: "Stop" }] satisfies Array<Command>) {
  console.log(render(c), evaluate(c))
}
console.log([42, 1, "abc", { kind: "event", payload: 7 }, { kind: "event" }, null, undefined, true].map(classify).join(" | "))
console.log(port("port"), "/", port("bad"), "/", port("nope"))
console.log(Option.getOrElse(address, () => "?"), Option.isNone(missing))
console.log([computation(4), computation(0)].map(Result.match({ onSuccess: (n) => `S${n}`, onFailure: (e) => `F${e}` })).join(" "))
console.log(report, JSON.stringify(grouped))
console.log(Arr.findFirst(words, (w) => w.startsWith("k")).pipe(Option.map((w) => w.toUpperCase()), Option.getOrNull))
console.log(Predicate.isTagged("Stop")({ _tag: "Stop" }), Predicate.hasProperty("x")({ y: 1 }))
