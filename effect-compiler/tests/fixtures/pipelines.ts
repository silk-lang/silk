// .pipe chains, pipe(), flow(), data-first calls, point-free operators, short pipelines on known constructors.
import { Array as Arr, Effect, flow, identity, Option, pipe, Record, Schema } from "effect"
import * as Eff from "effect/Effect"

class BadInput extends Schema.TaggedError<BadInput>()("BadInput", { raw: Schema.String }) {}

const parse = (raw: string) =>
  Effect.suspend(() => {
    const n = Number(raw)
    return Number.isNaN(n) ? Effect.fail(new BadInput({ raw })) : Effect.succeed(n)
  })

const mapChain = (raw: string) =>
  parse(raw).pipe(
    Effect.map((n) => n + 1),
    Effect.map((n) => n * 2),
    Effect.map(String),
    Effect.map((s) => `<${s}>`)
  )

const mixed = (raw: string) =>
  parse(raw).pipe(
    Effect.flatMap((n) => (n > 10 ? Effect.succeed(n) : parse("oops"))),
    Effect.tap((n) => Effect.sync(() => console.log("tap", n))),
    Effect.andThen((n) => Effect.succeed({ n })),
    Effect.map(({ n }) => n),
    Effect.mapError((e) => `bad:${e.raw}`),
    Effect.catch((message) => Effect.succeed(message))
  )

const dataFirst = Eff.flatMap(Eff.map(Eff.succeed(20), (n) => n + 1), (n) => Eff.as(Eff.void, n * 2))
const viaPipe = pipe(
  Effect.succeed([3, 1, 2]),
  Effect.map(Arr.map((n) => String(n * n))),
  Effect.map(Arr.join("+")),
  Effect.tap(Effect.void)
)
const slug = flow((s: string) => s.trim(), (s) => s.toLowerCase(), (s) => s.replace(/[^a-z0-9]+/g, "-"))
const lengthOf = flow(parse, Effect.map((n) => n.toFixed(2)), Effect.map((s) => s.length))
const effects = { a: Effect.succeed(1), b: parse("2"), c: Effect.succeedNone }

const wrap = <A, E, R>(self: Effect.Effect<A, E, R>) => Effect.map(self, (a) => [a] as const)
const table = Record.map({ x: 1, y: 2 }, (n) => n + 0.5)

const program = Effect.gen(function*() {
  console.log(yield* mapChain("20"))
  console.log(yield* mapChain("x").pipe(Effect.catchTag("BadInput", (e) => Effect.succeed(`recovered ${e.raw}`))))
  console.log(yield* mixed("42"), yield* mixed("4"), yield* mixed("zz"))
  console.log(yield* dataFirst, yield* viaPipe)
  console.log(slug("  Hello, Effect World "), yield* lengthOf("3.14159"))
  console.log(JSON.stringify(yield* Effect.all(effects)))
  console.log(JSON.stringify(yield* Effect.all([Effect.succeed("p"), Effect.sync(() => "q")])))
  console.log(yield* parse("5").pipe(wrap, wrap, Effect.map(JSON.stringify)))
  console.log(yield* Effect.succeed(1).pipe(Effect.asVoid, Effect.as("replaced"), Effect.map(identity)))
  console.log(yield* Effect.zipWith(Effect.succeed(2), Effect.succeed(3), (a, b) => a ** b))
  console.log(yield* Effect.forEach(["1", "2", "3"], parse).pipe(Effect.map(Arr.reduce(0, (a, b) => a + b))))
  console.log(yield* Effect.forEach([1, 2], (n) => Effect.sync(() => { console.log("each", n) }), { discard: true }))
  console.log(JSON.stringify(table), Option.getOrNull(yield* Effect.option(parse("nope"))))
  console.log(yield* Effect.succeed(undefined).pipe(Effect.andThen(Effect.succeed("then"))))
})

await Effect.runPromise(program)
