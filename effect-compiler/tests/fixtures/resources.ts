// acquireRelease, Scope, addFinalizer, scoped layers, memoised layers, ManagedRuntime.
import { Context, Effect, Exit, Layer, ManagedRuntime, Scope } from "effect"

const events: Array<string> = []
const note = (s: string) => Effect.sync(() => { events.push(s) })
const show = (title: string) => {
  console.log(`${title}\n  ${events.join("\n  ")}`)
  events.length = 0
}

const resource = (name: string) =>
  Effect.acquireRelease(
    note(`open ${name}`).pipe(Effect.as({ name, read: (key: string) => Effect.succeed(`${name}:${key}`) })),
    ({ name }, exit) => note(`close ${name} ${exit._tag}`)
  )

const nested = Effect.gen(function*() {
  const a = yield* resource("a")
  yield* Effect.addFinalizer(() => note("custom finalizer"))
  const inner = yield* Effect.scoped(Effect.gen(function*() {
    const b = yield* resource("b")
    return yield* b.read("k")
  }))
  yield* note(`used ${inner}`)
  return yield* a.read("z")
})

class Connection extends Context.Service<Connection, {
  query(sql: string): Effect.Effect<string>
}>()("res/Connection") {
  static readonly layer = Layer.effect(
    Connection,
    Effect.gen(function*() {
      const conn = yield* resource("connection")
      const query = Effect.fn("Connection.query")(function*(sql: string) {
        yield* note(`query ${sql}`)
        return yield* conn.read(sql)
      })
      return Connection.of({ query })
    })
  )
}

const makeRepo = (name: string) => Effect.map(Connection, (c) => ({ get: (id: number) => c.query(`${name}#${id}`) }))

class Users extends Context.Service<Users>()("res/Users", { make: makeRepo("users") }) {
  static readonly layer = Layer.effect(this, this.make)
}
class Posts extends Context.Service<Posts>()("res/Posts", { make: makeRepo("posts") }) {
  static readonly layer = Layer.effect(this)(this.make)
}

const Repos = Layer.mergeAll(Users.layer, Posts.layer).pipe(Layer.provide(Connection.layer))

const useRepos = Effect.gen(function*() {
  const [users, posts] = [yield* Users, yield* Posts]
  const user = yield* users.get(1)
  const post = yield* posts.get(2)
  return `${user} ${post}`
})

const useRelease = (outcome: "ok" | "fail") =>
  Effect.acquireUseRelease(
    note("acquire").pipe(Effect.as(outcome)),
    (o) => (o === "ok" ? Effect.succeed("used") : Effect.fail("use failed")),
    (_, exit) => note(`release ${exit._tag}`)
  )

console.log(await Effect.runPromise(Effect.scoped(nested)))
show("nested")

const failed = await Effect.runPromiseExit(Effect.scoped(resource("x").pipe(Effect.andThen(Effect.fail("late")))))
console.log(failed._tag)
show("failure")

console.log(await Effect.runPromise(useRepos.pipe(Effect.provide(Repos))))
show("layers share one connection")

console.log(await Effect.runPromise(useRelease("ok")), (await Effect.runPromiseExit(useRelease("fail")))._tag)
show("acquireUseRelease")

const manual = Effect.gen(function*() {
  const scope = yield* Scope.make()
  const r = yield* resource("manual").pipe(Scope.provide(scope))
  yield* note(`have ${r.name}`)
  yield* Scope.close(scope, Exit.void)
  yield* note("after close")
})
await Effect.runPromise(manual)
show("manual scope")

const runtime = ManagedRuntime.make(Repos)
console.log(await runtime.runPromise(useRepos), await runtime.runPromise(Effect.flatMap(Users, (u) => u.get(9))))
await runtime.dispose()
show("managed runtime")
