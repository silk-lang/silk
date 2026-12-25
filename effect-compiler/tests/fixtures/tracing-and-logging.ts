// Observability is behaviour: span names, nesting, attributes, status, log annotations and levels must survive.
import { Context, Effect, Exit, Layer, Logger, Option, References, Tracer } from "effect"

const spans: Array<{ readonly span: Tracer.Span; status: string }> = []
const recording = Tracer.make({
  span(options) {
    const span = new Tracer.NativeSpan(options)
    const entry = { span, status: "open" }
    spans.push(entry)
    const end = span.end.bind(span)
    span.end = (time, exit) => {
      entry.status = Exit.isSuccess(exit) ? "ok" : "error"
      end(time, exit)
    }
    return span
  }
})

const depth = (span: Tracer.AnySpan): number =>
  span._tag === "Span" && Option.isSome(span.parent) ? 1 + depth(span.parent.value) : 0

const logs: Array<string> = []
const TestLogger = Logger.layer([
  Logger.make(({ fiber, logLevel, message }) => {
    const annotations = Object.entries(fiber.getRef(References.CurrentLogAnnotations)).map(([k, v]) => `${k}=${v}`)
    logs.push([logLevel, Array.isArray(message) ? message.join(" ") : message, ...annotations].join(" "))
  })
])

const RequestId = Context.Reference<string>("trace/RequestId", { defaultValue: () => "none" })

const query = Effect.fn("db.query", { attributes: { system: "memory" } })(function*(table: string, id: number) {
  yield* Effect.annotateCurrentSpan({ table, id })
  yield* Effect.logDebug("querying", table)
  if (id > 2) return yield* Effect.fail("not found" as const)
  return { id, table }
})

const untraced = Effect.fnUntraced(function*(id: number) {
  return yield* query("untraced", id)
})

const anonymous = Effect.fn(function*(id: number) {
  return yield* query("anonymous", id)
})

const handler = Effect.fn("handler")(
  function*(ids: ReadonlyArray<number>) {
    const requestId = yield* RequestId
    yield* Effect.logInfo("handling", requestId)
    const rows = yield* Effect.forEach(ids, (id) => query("users", id), { concurrency: "unbounded" })
    yield* untraced(1)
    yield* anonymous(2)
    const label = yield* Effect.succeed(rows.length).pipe(Effect.map((n) => `rows=${n}`), Effect.withSpan("format"))
    return label
  },
  Effect.annotateLogs({ route: "/users" }),
  Effect.catch((e) => Effect.logWarning(`recovered ${e}`).pipe(Effect.as("fallback")))
)

const program = Effect.gen(function*() {
  console.log(yield* handler([1, 2]))
  console.log(yield* handler([1, 3]).pipe(Effect.provideService(RequestId, "req-2")))
  console.log(yield* Effect.exit(query("top", 9)).pipe(Effect.map((e) => e._tag)))
  const current = yield* Effect.currentSpan.pipe(Effect.map((s) => s.name), Effect.withSpan("outer", { root: true }))
  console.log(current, handler.length, query.length)
}).pipe(
  Effect.annotateLogs("app", "demo"),
  Effect.provideService(References.MinimumLogLevel, "Debug")
)

await Effect.runPromise(program.pipe(
  Effect.withSpan("root"),
  Effect.provide(Layer.mergeAll(TestLogger, Layer.succeed(Tracer.Tracer, recording)))
))

for (const { span, status } of spans) {
  const attributes = [...span.attributes].filter(([k]) => !k.startsWith("code.")).map(([k, v]) => `${k}=${v}`).join(",")
  console.log(`${"  ".repeat(depth(span))}${span.name} [${status}] ${attributes}`.trimEnd())
}
console.log(logs.join("\n"))
