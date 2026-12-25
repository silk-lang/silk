// retry/repeat/timeout with schedules under a virtual clock, so waits are free and output is exact.
import { Clock, Duration, Effect, Fiber, Ref, Schedule, Schema } from "effect"
import { TestClock } from "effect/testing"

class HttpError extends Schema.TaggedError<HttpError>()("HttpError", {
  status: Schema.Int,
  retryable: Schema.Boolean
}) {}

const backoff = Schedule.min([Schedule.exponential("100 millis"), Schedule.spaced("1 second")]).pipe(
  Schedule.upTo({ times: 5 }),
  Schedule.setInputType<HttpError>(),
  Schedule.while(({ input }) => input.retryable)
)

const flaky = (failures: number, status = 503) =>
  Effect.gen(function*() {
    const attempts = yield* Ref.make(0)
    const times: Array<number> = []
    const request = Effect.gen(function*() {
      times.push(yield* Clock.currentTimeMillis)
      const n = yield* Ref.updateAndGet(attempts, (x) => x + 1)
      if (n <= failures) {
        return yield* new HttpError({ status, retryable: status >= 500 })
      }
      return `ok after ${n}`
    })
    return { request, times }
  })

const run = Effect.fn("run")(function*(label: string, failures: number, status?: number) {
  const { request, times } = yield* flaky(failures, status)
  const start = yield* Clock.currentTimeMillis
  const fiber = yield* request.pipe(
    Effect.retry(backoff),
    Effect.catchTag("HttpError", (e) => Effect.succeed(`gave up ${e.status}`)),
    Effect.forkChild
  )
  yield* TestClock.adjust("1 minute")
  const result = yield* Fiber.join(fiber)
  console.log(label, result, times.map((t) => t - start).join(","))
})

const program = Effect.gen(function*() {
  yield* run("recovers", 3)
  yield* run("exhausts", 99)
  yield* run("fatal", 99, 404)

  const ticks: Array<number> = []
  const poll = yield* Effect.gen(function*() {
    ticks.push(yield* Clock.currentTimeMillis)
  }).pipe(Effect.repeat(Schedule.spaced("10 seconds")), Effect.forkChild)
  const origin = yield* Clock.currentTimeMillis
  yield* TestClock.adjust(Duration.seconds(35))
  yield* Fiber.interrupt(poll)
  console.log("poll", ticks.map((t) => t - origin).join(","))

  const slow = yield* Effect.sleep("5 seconds").pipe(
    Effect.as("late"),
    Effect.timeoutOrElse({ duration: "2 seconds", orElse: () => Effect.succeed("timed out") }),
    Effect.forkChild
  )
  yield* TestClock.adjust("2 seconds")
  console.log(yield* Fiber.join(slow))

  let n = 0
  const repeated = yield* Effect.sync(() => ++n).pipe(Effect.repeat({ times: 3 }))
  const until = yield* Effect.sync(() => ++n).pipe(Effect.repeat({ until: (x) => x >= 10 }))
  const byTimes = yield* Effect.sync(() => ++n).pipe(
    Effect.flatMap((x) => (x < 13 ? Effect.fail(x) : Effect.succeed(x))),
    Effect.retry({ times: 5 })
  )
  console.log(repeated, until, byTimes)
})

await Effect.runPromise(program.pipe(Effect.provide(TestClock.layer())))
