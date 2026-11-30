import { createRequire } from 'node:module'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { assert, it } from './EffectTest.mjs'
import * as Effect from 'effect/Effect'
import * as Exit from 'effect/Exit'
import * as Cause from 'effect/Cause'
import * as Fiber from 'effect/Fiber'
import * as FileSystem from 'effect/FileSystem'
import * as NativeProcess from './NativeProcess.ts'

const require = createRequire(new URL('../../package.json', import.meta.url))
/** @type {typeof import('@effect/platform-node')} */
const { NodeServices } = await import(pathToFileURL(require.resolve('@effect/platform-node')).href)

const fixture = Effect.fnUntraced(
  /** @param {(root:string,fs:import('effect/FileSystem').FileSystem) => import('effect/Effect').Effect<void,import('./NativeProcess.ts').NativeProcessError|import('effect/PlatformError').PlatformError,import('effect/FileSystem').FileSystem|import('effect/Scope').Scope>} */
  function* (use) {
    const fs = yield* FileSystem.FileSystem
    const root = yield* fs.makeTempDirectoryScoped({ prefix: 'silk-process-deadline-' })
    yield* use(root, fs)
  },
)

it.layer(NodeServices.layer, { excludeTestServices: true })((it) => {
  it.effect('closes a same-group descendant and inherited pipes on deadline', () =>
    fixture(function* (root) {
      const source = `const {spawn}=require('node:child_process');spawn(process.execPath,['-e','console.log("descendant");setInterval(()=>{},60000)'],{stdio:['ignore','inherit','inherit']});console.log('parent');setInterval(()=>{},60000)`
      const result = yield* NativeProcess.execute(process.execPath, ['-e', source], {
        cwd: root,
        timeoutMs: 350,
      })
      assert.strictEqual(result.deadline.expired, true)
      assert.strictEqual(result.signal, 'SIGKILL')
      assert.deepStrictEqual(result.stdout.toString('utf8').trim().split('\n').sort(), [
        'descendant',
        'parent',
      ])
    }),
  )

  it.effect('carries closed-child partial bytes on typed stdin failure', () =>
    fixture(function* (root) {
      const source = `process.stdout.write('retained',()=>process.stderr.write('diagnostic',()=>{require('node:fs').closeSync(0);setInterval(()=>{},60000)}))`
      const error = yield* NativeProcess.execute(process.execPath, ['-e', source], {
        cwd: root,
        input: Buffer.alloc(8 * 1024 * 1024),
      }).pipe(Effect.flip)
      assert.strictEqual(error.operation, 'stdin')
      assert.strictEqual(error.partialOutcome.stdout.toString('utf8'), 'retained')
      assert.strictEqual(error.partialOutcome.stderr.toString('utf8'), 'diagnostic')
      assert.strictEqual(error.partialOutcome.signal, 'SIGKILL')
      assert.strictEqual(error.partialOutcome.deadline, null)
    }),
  )

  it.effect('releases an interrupted child group and returns no completed process value', () =>
    fixture(function* (root, fs) {
      const marker = join(root, 'started')
      const source = `require('node:fs').writeFileSync(${JSON.stringify(marker)},String(process.pid));setInterval(()=>{},60000)`
      const fiber = yield* NativeProcess.execute(process.execPath, ['-e', source], {
        cwd: root,
        timeoutMs: 300,
      }).pipe(Effect.forkScoped)
      while (!(yield* fs.exists(marker))) yield* Effect.sleep(5)
      const pid = Number(yield* fs.readFileString(marker))
      yield* Fiber.interrupt(fiber)
      const exit = yield* Fiber.await(fiber)
      assert.strictEqual(Exit.isFailure(exit), true)
      assert.strictEqual(Cause.hasInterrupts(exit.cause), true)
      const gone = yield* Effect.try({
        try: /** @returns {boolean} */ () => process.kill(-pid, 0),
        catch: (cause) =>
          new NativeProcess.NativeProcessError({
            operation: 'probe',
            reason: 'ExternalFailure',
            message: String(cause),
            cause,
          }),
      }).pipe(Effect.flip)
      assert.instanceOf(gone.cause, Error)
      assert.strictEqual('code' in gone.cause && gone.cause.code, 'ESRCH')
    }),
  )
})
