// A larger, multi-pattern app: config, KV repository, tagged-template "SQL", caching, PubSub events, and a
// CPU-heavy generator interpreter (the kind of hot loop an optimiser should visibly improve).
import * as Cache from "effect/Cache"
import * as Config from "effect/Config"
import * as ConfigProvider from "effect/ConfigProvider"
import * as Context from "effect/Context"
import * as Data from "effect/Data"
import * as Effect from "effect/Effect"
import { flow } from "effect/Function"
import * as Layer from "effect/Layer"
import * as Match from "effect/Match"
import * as PubSub from "effect/PubSub"
import * as Ref from "effect/Ref"

type Op =
  | { readonly _tag: "Push"; readonly value: number }
  | { readonly _tag: "Add" }
  | { readonly _tag: "Mul" }
  | { readonly _tag: "Dup" }
  | { readonly _tag: "Mod"; readonly by: number }
  | { readonly _tag: "JumpNZ"; readonly to: number }
  | { readonly _tag: "Dec" }
  | { readonly _tag: "Swap" }

class VmError extends Data.TaggedError("VmError")<{ readonly pc: number; readonly message: string }> {}
class QueryError extends Data.TaggedError("QueryError")<{ readonly text: string }> {}

class Settings extends Context.Service<Settings, { readonly fuel: number; readonly table: string }>()("app/Settings") {
  static readonly layer = Layer.effect(
    Settings,
    Effect.gen(function*() {
      const fuel = yield* Config.Int("FUEL").pipe(Config.withDefault(1000))
      const table = yield* Config.String("TABLE")
      return { fuel, table }
    })
  )
}

const makeDatabase = Effect.gen(function*() {
  const { table } = yield* Settings
  const rows = yield* Ref.make<ReadonlyArray<{ readonly id: number; readonly source: string }>>([])
  const sql = (strings: TemplateStringsArray, ...params: ReadonlyArray<string | number>) => {
    const text = strings.join("?")
    return Match.value(text.split(" ")[0]).pipe(
      Match.when("INSERT", () =>
        Ref.modify(rows, (all) => {
          const row = { id: all.length + 1, source: String(params[0]) }
          return [[row], [...all, row]] as const
        })),
      Match.when("SELECT", () => Ref.get(rows).pipe(Effect.map((all) => all.filter((r) => r.id === params[0])))),
      Match.orElse(() => Effect.fail(new QueryError({ text: `${table}: ${text}` })))
    )
  }
  return { sql }
})
class Database extends Context.Service<Database, Effect.Success<typeof makeDatabase>>()("app/Database") {
  static readonly layer = Layer.effect(Database, makeDatabase).pipe(Layer.provide(Settings.layer))
}

const compile = (source: string): Effect.Effect<ReadonlyArray<Op>, VmError> =>
  Effect.forEach(source.split(/\s+/), (token, pc): Effect.Effect<Op, VmError> => {
    if (/^\d+$/.test(token)) return Effect.succeed({ _tag: "Push", value: Number(token) })
    const [name, arg] = token.split(":")
    switch (name) {
      case "add": return Effect.succeed({ _tag: "Add" })
      case "mul": return Effect.succeed({ _tag: "Mul" })
      case "dup": return Effect.succeed({ _tag: "Dup" })
      case "dec": return Effect.succeed({ _tag: "Dec" })
      case "swap": return Effect.succeed({ _tag: "Swap" })
      case "mod": return Effect.succeed({ _tag: "Mod", by: Number(arg) })
      case "jnz": return Effect.succeed({ _tag: "JumpNZ", to: Number(arg) })
      default: return Effect.fail(new VmError({ pc, message: `unknown op ${token}` }))
    }
  })

const execute = Effect.fnUntraced(function*(ops: ReadonlyArray<Op>, fuel: number) {
  const stack: Array<number> = []
  const steps = yield* Ref.make(0)
  const pop = Effect.suspend(() => {
    const value = stack.pop()
    return value === undefined ? Effect.fail("stack underflow" as const) : Effect.succeed(value)
  })
  let pc = 0
  while (pc < ops.length) {
    const op = ops[pc]!
    const used = yield* Ref.updateAndGet(steps, (n) => n + 1)
    if (used > fuel) {
      return yield* new VmError({ pc, message: "out of fuel" })
    }
    pc++
    switch (op._tag) {
      case "Push":
        stack.push(op.value)
        break
      case "Add":
        stack.push((yield* pop) + (yield* pop))
        break
      case "Mul": {
        const b = yield* pop
        const a = yield* pop
        stack.push(a * b)
        break
      }
      case "Dup": {
        const top = yield* pop
        stack.push(top, top)
        break
      }
      case "Swap": {
        const [b, a] = [yield* pop, yield* pop]
        stack.push(b, a)
        break
      }
      case "Mod":
        stack.push((yield* pop) % op.by)
        break
      case "Dec":
        stack.push((yield* pop) - 1)
        break
      case "JumpNZ":
        if ((yield* pop) !== 0) pc = op.to
        break
    }
  }
  return { result: stack.at(-1) ?? 0, steps: yield* Ref.get(steps) }
}, Effect.mapError((e) => (typeof e === "string" ? new VmError({ pc: -1, message: e }) : e)))

const program = Effect.gen(function*() {
  const settings = yield* Settings
  const { sql } = yield* Database
  const events = yield* PubSub.unbounded<string>()
  const subscription = yield* PubSub.subscribe(events)
  let compilations = 0
  const programs = yield* Cache.make({
    capacity: 16,
    lookup: (id: number) =>
      sql`SELECT source WHERE id = ${id}`.pipe(
        Effect.flatMap(([row]) => {
          compilations++
          return row ? compile(row.source) : Effect.fail(new VmError({ pc: 0, message: `no program ${id}` }))
        })
      )
  })
  const runProgram = flow(
    (id: number) => Cache.get(programs, id),
    Effect.flatMap((ops) => execute(ops, settings.fuel)),
    Effect.tap((r) => PubSub.publish(events, `done ${r.result}`)),
    Effect.map((r) => `result=${r.result} steps=${r.steps}`),
    Effect.catchTag("VmError", (e) => Effect.succeed(`vm error at ${e.pc}: ${e.message}`))
  )
  const sources = [
    "2 3 add 4 mul",
    // acc = 1; n = 20000; do { acc = acc * 31 % 65521 } while (--n)
    "1 20000 swap 31 mul mod:65521 swap dec dup jnz:2 swap",
    "1 1 jnz:0",
    "add",
    "1 frob"
  ]
  for (const source of sources) {
    const [row] = yield* sql`INSERT INTO programs VALUES (${source})`
    console.log(row!.id, yield* runProgram(row!.id))
  }
  console.log(yield* runProgram(1), "|", yield* runProgram(42), "| compilations", compilations)
  console.log((yield* PubSub.takeAll(subscription)).join(", "))
  console.log(yield* Effect.flip(sql`DROP TABLE x`).pipe(Effect.map((e) => (e instanceof QueryError ? e.text : "?"))))
}).pipe(Effect.scoped)

const MainLayer = Layer.mergeAll(Database.layer, Settings.layer).pipe(
  Layer.provide(ConfigProvider.layer(ConfigProvider.fromUnknown({ FUEL: "200000", TABLE: "programs" })))
)

await Effect.runPromise(program.pipe(Effect.provide(MainLayer)))
