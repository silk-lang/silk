// Tracer.context makes the active span visible to code that does not use Effect, as OpenTelemetry does.
import { Effect, Tracer } from "effect"
import { AsyncLocalStorage } from "node:async_hooks"
const als = new AsyncLocalStorage()
const tracer = Tracer.make({
  span: (o) => new Tracer.NativeSpan(o),
  context: (primitive, fiber) => als.run(fiber.cache.span?.name ?? fiber.cache.span?.spanId ?? "none", () => primitive["~effect/Effect/evaluate"](fiber))
})
const httpCall = (label) => Effect.sync(() => { console.log(label, "active span =", als.getStore()) })   // e.g. an auto-instrumented fetch
const job = Tracer.externalSpan({ traceId: "t", spanId: "job-span" })
const child = httpCall("in child").pipe(Effect.withParentSpan(job))
const program = Effect.gen(function*() { yield* child; yield* httpCall("after child"); yield* child; yield* httpCall("again") }).pipe(Effect.withSpan("parent"))
Effect.runSync(program.pipe(Effect.withTracer(tracer)))
