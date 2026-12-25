// An expression that mentions only globals is not a constant.
import { Effect, Schema } from "effect"
const { now } = Date
let clock = 1000; Date.now = () => clock
const NotFuture = () => Schema.Number.check(Schema.isLessThanOrEqualTo(Date.now()))
const ok = (v) => Schema.is(NotFuture())(v)
const failure = () => Effect.fail(new Error("fresh"))
console.log(ok(1500)); clock = 2000; console.log(ok(1500))
console.log(Effect.runSyncExit(failure()).cause.reasons[0].error === Effect.runSyncExit(failure()).cause.reasons[0].error)
Date.now = now
