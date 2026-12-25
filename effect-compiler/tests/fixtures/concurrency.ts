// Fibers, Deferred, Queue, Semaphore, Latch, races, interruption and scheduling order.
import { Deferred, Effect, Exit, Fiber, Latch, Queue, Ref, Semaphore } from "effect"

const trace: Array<string> = []
const mark = (s: string) => Effect.sync(() => { trace.push(s) })
const show = (title: string) => {
  console.log(`${title}: ${trace.join(" ")}`)
  trace.length = 0
}

const forkOrder = Effect.gen(function*() {
  const worker = Effect.fnUntraced(function*(name: string) {
    yield* mark(`${name}1`)
    yield* Effect.yieldNow
    yield* mark(`${name}2`)
    return name
  })
  const a = yield* Effect.forkChild(worker("a"))
  const b = yield* Effect.forkChild(worker("b"))
  yield* mark("main")
  const names = [yield* Fiber.join(a), yield* Fiber.join(b)]
  yield* mark(names.join(""))
})

const producerConsumer = Effect.gen(function*() {
  const queue = yield* Queue.bounded<number>(2)
  const done = yield* Deferred.make<number>()
  yield* Effect.forkChild(Effect.gen(function*() {
    let sum = 0
    while (true) {
      const n = yield* Queue.take(queue)
      if (n < 0) break
      sum += n
      yield* mark(`took${n}`)
    }
    yield* Deferred.succeed(done, sum)
  }))
  for (const n of [1, 2, 3, 4, 5, -1]) {
    yield* Queue.offer(queue, n)
  }
  return yield* Deferred.await(done)
})

const limited = Effect.gen(function*() {
  const semaphore = yield* Semaphore.make(2)
  const active = yield* Ref.make(0)
  const peak = yield* Ref.make(0)
  yield* Effect.forEach([1, 2, 3, 4, 5, 6], (n) =>
    semaphore.withPermit(Effect.gen(function*() {
      const now = yield* Ref.updateAndGet(active, (x) => x + 1)
      yield* Ref.update(peak, (p) => Math.max(p, now))
      yield* Effect.sleep(2)
      yield* Ref.update(active, (x) => x - 1)
      return n
    })), { concurrency: "unbounded", discard: true })
  return [yield* Ref.get(active), yield* Ref.get(peak)]
})

const interruption = Effect.gen(function*() {
  const started = yield* Deferred.make<void>()
  const fiber = yield* Deferred.succeed(started, undefined).pipe(
    Effect.andThen(Effect.never),
    Effect.onInterrupt(() => mark("onInterrupt")),
    Effect.ensuring(mark("ensuring")),
    (self) => self.pipe(Effect.forkChild)
  )
  yield* Deferred.await(started)
  yield* Fiber.interrupt(fiber)
  const exit = yield* Fiber.await(fiber)
  return Exit.hasInterrupts(exit)
})

const masked = Effect.gen(function*() {
  const latch = yield* Latch.make()
  const fiber = yield* Effect.forkChild(Effect.uninterruptibleMask((restore) =>
    Effect.gen(function*() {
      yield* mark("acquire")
      yield* latch.open
      yield* Effect.sleep(5)
      yield* mark("critical-done")
      yield* restore(Effect.never)
      yield* mark("unreachable")
    })
  ))
  yield* latch.await
  yield* Fiber.interrupt(fiber)
  yield* mark("interrupted")
})

const racing = Effect.gen(function*() {
  const slow = Effect.never.pipe(Effect.as("slow"), Effect.onInterrupt(() => mark("slow-cancelled")))
  const winner = yield* Effect.race(slow, Effect.sleep(5).pipe(Effect.as("fast")))
  const timeout = yield* Effect.never.pipe(Effect.timeoutOption(5))
  const first = yield* Effect.raceFirst(Effect.fail("boom"), slow).pipe(Effect.exit)
  return [winner, timeout._tag, first._tag]
})

const failFast = Effect.all([
  Effect.sleep(50).pipe(Effect.andThen(mark("should-not-run"))),
  Effect.fail("first"),
  mark("third")
], { concurrency: 2 }).pipe(Effect.flip)

// A long run of synchronous steps must still yield to other fibers.
const fairness = Effect.gen(function*() {
  const flag = yield* Ref.make(false)
  yield* Effect.forkChild(Ref.set(flag, true))
  let spins = 0
  while (!(yield* Ref.get(flag))) spins++
  return spins > 0 && spins < 100_000
})

const program = Effect.gen(function*() {
  yield* forkOrder
  show("forkOrder")
  console.log("sum", yield* producerConsumer)
  show("queue")
  console.log("semaphore", (yield* limited).join("/"))
  console.log("interrupted", yield* interruption)
  show("interruption")
  yield* masked
  show("masked")
  console.log("racing", (yield* racing).join("/"))
  show("racing")
  console.log("failFast", yield* failFast)
  show("failFast")
  console.log("fair", yield* fairness)
})

await Effect.runPromise(program)
