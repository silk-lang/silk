import { spawn, type ChildProcess, type SpawnOptions } from 'node:child_process'
import * as Data from 'effect/Data'
import * as Deferred from 'effect/Deferred'
import * as Effect from 'effect/Effect'

export class NativeProcessError extends Data.TaggedError('NativeProcessError')<{
  readonly operation: string
  readonly message: string
  readonly reason: 'RejectedInput' | 'ExternalFailure'
  readonly cause?: unknown
  readonly partialOutcome?: ProcessOutcome
}> {}
const failure = (operation: string, cause: unknown): NativeProcessError =>
  new NativeProcessError({
    operation,
    message: cause instanceof Error ? cause.message : String(cause),
    reason: 'ExternalFailure',
    cause,
  })
export interface Deadline {
  readonly timeoutMs: number
  readonly expired: boolean
}
export interface ProcessOutcome {
  readonly stdout: Buffer
  readonly stderr: Buffer
  readonly status: number | null
  readonly signal: string | null
  readonly deadline: Deadline | null
}
export interface ProcessOptions {
  readonly cwd?: string
  readonly env?: Readonly<Record<string, string | undefined>> | undefined
  readonly stdio?: SpawnOptions['stdio']
  readonly input?: Uint8Array
  readonly timeoutMs?: number | undefined
}
/** A per-child deadline, not a whole-build timer. Omission leaves runtime unbounded. */
export const validateTimeout = Effect.fn('NativeProcess.validateTimeout')(function* (
  timeoutMs: number | undefined,
): Effect.fn.Return<void, NativeProcessError> {
  if (
    timeoutMs !== undefined &&
    (!Number.isSafeInteger(timeoutMs) || timeoutMs <= 0 || timeoutMs > 2147483647)
  )
    return yield* new NativeProcessError({
      operation: 'timeout',
      message: 'timeoutMs must be an integer between 1 and 2147483647',
      reason: 'RejectedInput',
    })
})
interface ChildResource {
  readonly child: ChildProcess
  readonly completion: Promise<ProcessOutcome>
  readonly failureSignal: Deferred.Deferred<NativeProcessError>
  readonly state: {
    closed: boolean
    expired: boolean
    error: NativeProcessError | null
  }
}
// This boundary registers Node's pipe/close events once; inward consumers await one outcome.
const acquire = Effect.fnUntraced(function* (
  file: string,
  args: ReadonlyArray<string>,
  options: ProcessOptions,
) {
  const failureSignal = yield* Deferred.make<NativeProcessError>()
  return yield* Effect.try({
    try: (): ChildResource => {
      const child = spawn(file, args, {
        cwd: options.cwd,
        env: options.env,
        stdio: options.stdio ?? 'pipe',
        detached: process.platform === 'linux',
      })
      const state: ChildResource['state'] = { closed: false, expired: false, error: null }
      const stdout: Buffer[] = []
      const stderr: Buffer[] = []
      const output = (chunk: Buffer) => stdout.push(chunk)
      const diagnostic = (chunk: Buffer) => stderr.push(chunk)
      const failed = (cause: unknown) => {
        state.error ??= failure('execute', cause)
        Deferred.doneUnsafe(failureSignal, Effect.succeed(state.error))
      }
      const inputFailed = (cause: unknown) => {
        state.error ??= failure('stdin', cause)
        Deferred.doneUnsafe(failureSignal, Effect.succeed(state.error))
      }
      const completion = new Promise<ProcessOutcome>((resolve) => {
        child.stdout?.on('data', output)
        child.stderr?.on('data', diagnostic)
        child.once('error', failed)
        child.stdin?.once('error', inputFailed)
        child.once('close', (status, signal) => {
          state.closed = true
          child.stdout?.removeListener('data', output)
          child.stderr?.removeListener('data', diagnostic)
          child.removeListener('error', failed)
          child.stdin?.removeListener('error', inputFailed)
          resolve({
            stdout: Buffer.concat(stdout),
            stderr: Buffer.concat(stderr),
            status,
            signal,
            deadline:
              options.timeoutMs === undefined
                ? null
                : {
                    timeoutMs: options.timeoutMs,
                    expired: state.expired,
                  },
          })
        })
      })
      return { child, state, completion, failureSignal }
    },
    catch: (cause) => failure('spawn', cause),
  })
})
const kill = Effect.fnUntraced(function* (resource: ChildResource) {
  return yield* Effect.try({
    try: () => {
      const { child } = resource
      if (child.pid === undefined) return
      // Kill the owned Linux group, including compiler grandchildren that still hold pipes.
      if (process.platform === 'linux') process.kill(-child.pid, 'SIGKILL')
      else if (child.exitCode === null && child.signalCode === null) child.kill('SIGKILL')
    },
    catch: (cause) => failure('kill', cause),
  }).pipe(
    Effect.catch((error) => {
      // ESRCH means that the owned group has already gone, not a failed deadline action.
      if (error.cause instanceof Error && 'code' in error.cause && error.cause.code === 'ESRCH')
        return Effect.void
      return Effect.sync(() => {
        resource.state.error ??= error
      })
    }),
  )
})
const awaitClose = Effect.fnUntraced(function* (resource: ChildResource) {
  return yield* Effect.tryPromise({
    try: () => resource.completion,
    catch: (cause) => failure('close', cause),
  })
})
const awaitCompletion = Effect.fnUntraced(function* (resource: ChildResource) {
  return yield* Effect.raceFirst(
    awaitClose(resource),
    Effect.gen(function* () {
      yield* Deferred.await(resource.failureSignal)
      yield* kill(resource)
      return yield* awaitClose(resource)
    }),
  )
})
/** Deadline owns kill→close; interruption releases the group but returns no complete evidence. */
export const execute = Effect.fn('NativeProcess.execute')(function* (
  file: string,
  args: ReadonlyArray<string>,
  options: ProcessOptions = {},
): Effect.fn.Return<ProcessOutcome, NativeProcessError> {
  yield* validateTimeout(options.timeoutMs)
  return yield* Effect.scoped(
    Effect.gen(function* () {
      const resource = yield* Effect.acquireRelease(
        acquire(file, args, options),
        Effect.fnUntraced(function* (resource) {
          yield* kill(resource)
          yield* awaitClose(resource).pipe(Effect.ignore)
        }),
      )
      yield* Effect.try({
        try: () => resource.child.stdin?.end(options.input),
        catch: (cause) => failure('stdin', cause),
      }).pipe(
        Effect.catch(
          Effect.fnUntraced(function* (error) {
            resource.state.error ??= error
            yield* kill(resource)
          }),
        ),
      )
      const timeoutMs = options.timeoutMs
      const outcome =
        timeoutMs === undefined
          ? yield* awaitCompletion(resource)
          : yield* Effect.raceFirst(
              awaitCompletion(resource),
              Effect.gen(function* () {
                yield* Effect.sleep(timeoutMs)
                if (!resource.state.closed) {
                  resource.state.expired = true
                  yield* kill(resource)
                }
                return yield* awaitClose(resource)
              }),
            )
      const error = resource.state.error
      if (error !== null)
        return yield* new NativeProcessError({
          operation: error.operation,
          message: error.message,
          reason: error.reason,
          cause: error.cause,
          ...(resource.child.pid === undefined ? {} : { partialOutcome: outcome }),
        })
      return outcome
    }),
  )
})
