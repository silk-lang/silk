// The whole error surface: typed failures, defects, causes, reasons, finalizer ordering, sync throws in callbacks.
import { Cause, Data, Effect, Exit, Option, Result, Schema } from "effect"

class NotFound extends Data.TaggedError("NotFound")<{ readonly id: number }> {}
class Forbidden extends Data.TaggedError("Forbidden")<{ readonly who: string }> {}
class RateLimited extends Schema.TaggedError<RateLimited>()("RateLimited", { retryAfter: Schema.Finite }) {}
class Overloaded extends Schema.TaggedError<Overloaded>()("Overloaded", {}) {}
class UpstreamError extends Schema.TaggedError<UpstreamError>()("UpstreamError", {
  reason: Schema.Union([RateLimited, Overloaded])
}) {}

const events: Array<string> = []
const note = (s: string) => Effect.sync(() => { events.push(s) })

const describe = <A, E>(exit: Exit.Exit<A, E>): string =>
  Exit.match(exit, {
    onSuccess: (a) => `Success(${JSON.stringify(a)})`,
    onFailure: (cause) =>
      `Failure(${
        cause.reasons.map((r) =>
          Cause.isFailReason(r)
            ? `Fail:${typeof r.error === "object" && r.error && "_tag" in r.error ? r.error._tag : String(r.error)}`
            : Cause.isDieReason(r)
            ? `Die:${r.defect instanceof Error ? r.defect.message : String(r.defect)}`
            : "Interrupt"
        ).join("+")
      })`
  })

const load = Effect.fnUntraced(function*(id: number) {
  if (id < 0) return yield* Effect.die(new Error("negative id"))
  if (id === 0) return yield* new NotFound({ id })
  if (id === 13) return yield* new Forbidden({ who: "mallory" })
  return { id, name: `item-${id}` }
})

const cases: Record<string, Effect.Effect<unknown, unknown>> = {
  ok: load(1),
  fail: load(0),
  die: load(-1),
  mapThrows: load(1).pipe(Effect.map(() => { throw new Error("in map") })),
  flatMapThrows: load(1).pipe(Effect.flatMap((): Effect.Effect<never> => { throw new Error("in flatMap") })),
  syncThrows: Effect.sync(() => { throw new Error("in sync") }),
  tryTyped: Effect.try({ try: () => JSON.parse("nope"), catch: () => new NotFound({ id: 7 }) }),
  tryPromise: Effect.tryPromise({ try: () => Promise.reject(new Error("async")), catch: (e) => (e as Error).message }),
  catchTag: load(0).pipe(Effect.catchTag("NotFound", (e) => Effect.succeed({ id: e.id, name: "fallback" }))),
  catchTagMiss: load(13).pipe(Effect.catchTag("NotFound", () => Effect.succeed("no"))),
  catchTags: load(13).pipe(Effect.catchTags({
    NotFound: () => Effect.succeed("nf"),
    Forbidden: ({ who }) => Effect.succeed(`denied ${who}`)
  })),
  catchDoesNotSeeDefect: load(-1).pipe(Effect.catch(() => Effect.succeed("no"))),
  catchCause: load(-1).pipe(Effect.catchCause((cause) => Effect.succeed(Cause.hasDies(cause)))),
  catchDefect: load(-1).pipe(Effect.catchDefect((d) => Effect.succeed((d as Error).message))),
  catchIf: load(0).pipe(Effect.catchIf((e) => e._tag === "NotFound" && e.id === 0, () => Effect.succeed("if"))),
  handlerFails: load(0).pipe(Effect.catchTag("NotFound", () => Effect.fail("second"))),
  orElseSucceed: load(0).pipe(Effect.orElseSucceed(() => null)),
  orDie: load(0).pipe(Effect.orDie),
  mapErrorThenMap: load(0).pipe(Effect.mapError((e) => e._tag.toUpperCase()), Effect.map(() => 1)),
  flip: load(0).pipe(Effect.flip, Effect.map((e) => e._tag)),
  result: load(0).pipe(Effect.result, Effect.map(Result.isFailure)),
  option: load(0).pipe(Effect.option, Effect.map(Option.isNone)),
  match: load(0).pipe(Effect.match({ onFailure: (e) => `F ${e._tag}`, onSuccess: (a) => `S ${a.name}` })),
  matchEffect: load(2).pipe(Effect.matchEffect({
    onFailure: () => Effect.succeed("F"),
    onSuccess: (a) => Effect.fail(a.name)
  })),
  reason: Effect.fail(new UpstreamError({ reason: new RateLimited({ retryAfter: 3 }) })).pipe(
    Effect.catchReason("UpstreamError", "RateLimited", (r) => Effect.succeed(r.retryAfter))
  ),
  unwrapReason: Effect.fail(new UpstreamError({ reason: new Overloaded() })).pipe(
    Effect.unwrapReason("UpstreamError"),
    Effect.catchTag("RateLimited", () => Effect.succeed("rl"))
  ),
  ensuringOrder: load(0).pipe(
    Effect.ensuring(note("inner")),
    Effect.tapError((e) => note(`tapError ${e._tag}`)),
    Effect.onExit((exit) => note(`onExit ${exit._tag}`)),
    Effect.ensuring(note("outer"))
  ),
  finalizerDies: load(0).pipe(Effect.ensuring(Effect.die("cleanup"))),
  filterOrFail: load(3).pipe(Effect.filterOrFail((x) => x.id > 5, () => "too small")),
  ignore: load(0).pipe(Effect.ignore),
  notAnEffect: Effect.gen(function*() { throw new Error("generator threw") }),
  interrupted: Effect.interrupt.pipe(Effect.catch(() => Effect.succeed("no")))
}

for (const [name, effect] of Object.entries(cases)) {
  console.log(name.padEnd(22), describe(await Effect.runPromiseExit(effect)))
}
console.log(events.join(" > "))
const sync = Effect.runSyncExit(Effect.promise(() => Promise.resolve(1)))
console.log("runSyncExit async", sync._tag)
await Effect.runPromise(Effect.fail(new NotFound({ id: 9 }))).catch((e) => console.log("rejects with", e._tag, e.id))
try {
  Effect.runSync(load(13))
} catch (e) {
  console.log("throws", (e as Forbidden)._tag, e instanceof Forbidden)
}
