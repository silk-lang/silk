// Every yield* position and control-flow form seen in the corpus, with evaluation order made visible.
import { Context, Effect } from "effect"

const log: Array<string> = []
const step = <A>(label: string, value: A) =>
  Effect.sync(() => {
    log.push(label)
    return value
  })
const flush = (title: string) => {
  console.log(`${title}: ${log.join(",")}`)
  log.length = 0
}

class Tenant extends Context.Service<Tenant, { readonly name: string; readonly limits: { readonly max: number } }>()(
  "shapes/Tenant"
) {}
const Tag = step("inner-tag", Tenant)

const positions = Effect.gen(function*() {
  const a = yield* step("a", 1)
  const { b, ...rest } = yield* step("b", { b: 2, c: 3, d: 4 })
  const [x, , z = 9] = yield* step("arr", [10, 11] as [number, number, number?])
  let acc = yield* step("let", 0)
  acc = yield* step("assign", acc + a)
  acc += yield* step("plus", b)
  const object = { left: yield* step("left", "L"), [yield* step("key", "k")]: yield* step("value", "v") }
  const array = [yield* step("e0", 0), ...(yield* step("spread", [7, 8])), acc]
  const max = Math.max(yield* step("arg0", 3), yield* step("arg1", 4))
  const template = `${yield* step("t0", "x")}-${yield* step("t1", "y")}`
  const member = (yield* Tenant).limits.max
  const called = (yield* step("fn", (n: number) => n * 2))(yield* step("fnarg", 21))
  const nested = yield* yield* Tag
  const fallback = (yield* step("nullish", undefined as string | undefined)) ?? (yield* step("rhs", "default"))
  const shortAnd = (yield* step("and", false)) && (yield* step("never-and", true))
  const picked = (yield* step("test", a > 0)) ? yield* step("then", "T") : yield* step("else", "E")
  const negated = !(yield* step("not", false))
  return { a, b, rest, x, z, acc, object, array, max, template, member, called, nested: nested.name, fallback, shortAnd, picked, negated }
})

const loops = Effect.gen(function*() {
  const out: Array<string> = []
  outer: for (let i = 0; i < 4; i++) {
    for (const j of [0, 1, 2]) {
      if (j === 2) continue outer
      if (i === 2) break outer
      out.push(yield* step(`${i}${j}`, `${i}/${j}`))
    }
  }
  let n = 3
  while ((yield* step(`w${n}`, n)) > 0) n--
  do {
    n++
    if (n === 1) continue
    yield* step(`do${n}`, void 0)
  } while (n < 3)
  for (const key in { p: 1, q: 2 }) out.push(yield* step(key, key.toUpperCase()))
  const thunks: Array<() => number> = []
  for (let i = 0; i < 3; i++) {
    yield* Effect.void
    thunks.push(() => i * 10)
  }
  return [...out, ...thunks.map((f) => f())]
})

const branching = Effect.fnUntraced(function*(kind: "ok" | "early" | "fail" | "default" | "throw", times = 2) {
  yield* step(`start:${kind}`, void 0)
  if (kind === "early") return "early"
  switch (kind) {
    case "fail":
      return yield* Effect.fail(`failed after ${times}` as const)
    case "throw":
      throw new Error("boom")
    case "ok": {
      const r = yield* step("case-ok", "OK")
      return r.repeat(times)
    }
    default:
      yield* step("fallthrough", 0)
  }
  return "end"
})

// Typed failures do not unwind through the generator: catch/finally only see synchronous throws.
const tryCatch = Effect.gen(function*() {
  try {
    yield* step("in-try", 1)
    JSON.parse("{")
    return "unreachable"
  } catch (e) {
    return `caught ${(e as Error).name} ${yield* step("in-catch", "c")}`
  } finally {
    yield* step("in-finally", "f")
  }
})
const finallyOnFailure = Effect.gen(function*() {
  try {
    yield* Effect.fail("typed")
  } catch {
    log.push("catch-ran")
  } finally {
    log.push("finally-ran")
  }
})

class Counter {
  count = 0
  readonly step = 5
  readonly bump = (times: number) =>
    Effect.gen({ self: this }, function*() {
      for (let i = 0; i < times; i++) {
        this.count += yield* Effect.succeed(this.step)
        yield* Effect.sync(() => { this.count++ })
      }
      return this.count
    })
  add = Effect.fnUntraced(function*(this: Counter, ...ns: Array<number>) {
    for (const n of ns) this.count += yield* Effect.succeed(n)
    return `${this.count}/${ns.length}`
  })
}

const reentrant = Effect.gen(function*() {
  let calls = 0
  const local = Effect.gen(function*() {
    calls++
    return yield* step(`local${calls}`, calls)
  })
  const first = yield* local
  const second = yield* local
  return [first, second, calls]
})

const program = Effect.gen(function*() {
  console.log(JSON.stringify(yield* positions))
  flush("positions")
  console.log(JSON.stringify(yield* loops))
  flush("loops")
  for (const kind of ["ok", "early", "fail", "default", "throw"] as const) {
    const exit = yield* Effect.exit(branching(kind, kind === "ok" ? undefined : 7))
    console.log(kind, exit._tag, exit._tag === "Success" ? exit.value : exit.cause.reasons.map((r) => r._tag).join())
  }
  flush("branching")
  console.log(yield* tryCatch)
  flush("tryCatch")
  console.log((yield* Effect.exit(finallyOnFailure))._tag)
  flush("finallyOnFailure")
  const counter = new Counter()
  console.log(yield* counter.bump(3), yield* counter.add(1, 2, 3), branching.length, counter.add.length)
  console.log(JSON.stringify(yield* reentrant))
  flush("reentrant")
})

await Effect.runPromise(program.pipe(Effect.provideService(Tenant, { name: "acme", limits: { max: 99 } })))
