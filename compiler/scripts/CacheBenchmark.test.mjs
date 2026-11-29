import { createRequire } from 'node:module'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { assert, it } from './EffectTest.mjs'
import * as Effect from 'effect/Effect'
import * as Exit from 'effect/Exit'
import * as FileSystem from 'effect/FileSystem'
import * as CacheBenchmark from './CacheBenchmark.ts'

const require = createRequire(new URL('../../package.json', import.meta.url))
/** @type {typeof import('@effect/platform-node')} */
const { NodeServices } = await import(pathToFileURL(require.resolve('@effect/platform-node')).href)

it.layer(NodeServices.layer, { excludeTestServices: true })((it) => {
  it.effect('parses silk check reuse counts, computes medians, and renders markdown summaries', () =>
    Effect.gen(function* () {
      assert.deepEqual(
        CacheBenchmark.parseCheckReuse('  cache     20,749 checks reused, 3 stale     0.61s\n'),
        { reused: 20749, stale: 3 },
      )
      assert.deepEqual(
        CacheBenchmark.parseCheckReuse('  cache     256 checks reused                 0.54s\n'),
        { reused: 256, stale: 0 },
      )
      assert.equal(CacheBenchmark.parseCheckReuse('no cache line here'), null)

      assert.equal(CacheBenchmark.median([]), 0)
      assert.equal(CacheBenchmark.median([30, 10, 20]), 20)
      assert.equal(CacheBenchmark.median([40, 10, 20, 30]), 25)

      const table = CacheBenchmark.formatSummaryMarkdown({
        schemaVersion: 1,
        silk: '/usr/bin/silk',
        commits: 3,
        gcMaxSize: '64M',
        results: [
          {
            scenario: 'two-worktree',
            backend: 'direct',
            gcEnabled: true,
            samples: [],
            peakCacheBytes: 2 * 1024 * 1024,
            finalCacheBytes: 1024 * 1024,
            medianNoopMs: 42.5,
            medianPruneScanMs: 8.2,
          },
        ],
      })
      assert.include(table, '| two-worktree | direct | on (64M) | 2.00 MiB | 1.00 MiB | 42.5 | 8.2 |')
    }),
  )

  it.effect('measures recursive directory sizes and returns zero for missing paths', () =>
    Effect.gen(function* () {
      const fs = yield* FileSystem.FileSystem
      const root = yield* fs.makeTempDirectoryScoped({ prefix: 'silk-cache-bench-size-' })
      assert.equal(yield* CacheBenchmark.measureDirectoryBytes(join(root, 'missing')), 0)
      yield* fs.makeDirectory(join(root, 'a/b'), { recursive: true })
      yield* fs.writeFile(join(root, 'a/one.bin'), new Uint8Array(120))
      yield* fs.writeFile(join(root, 'a/b/two.bin'), new Uint8Array(380))
      assert.equal(yield* CacheBenchmark.measureDirectoryBytes(root), 500)
    }),
  )

  it.effect('creates a multi-commit synthetic Silk and native-C git repository and rejects invalid options', () =>
    Effect.gen(function* () {
      const fs = yield* FileSystem.FileSystem
      const root = yield* fs.makeTempDirectoryScoped({ prefix: 'silk-cache-bench-synth-' })
      const shas = yield* CacheBenchmark.createSyntheticRepository(root, 3)
      assert.equal(shas.length, 3)
      assert.equal(yield* fs.exists(join(root, 'lib/silk.toml')), true)
      assert.equal(yield* fs.exists(join(root, 'app/build.silk')), true)
      assert.equal(yield* fs.exists(join(root, 'app/c/native_helper.c')), true)

      const invalid = yield* Effect.exit(
        CacheBenchmark.runBenchmark({
          silk: '/usr/bin/silk',
          stdlib: '/usr/lib/silk',
          commits: 0,
          backends: ['direct'],
          gcMaxSize: '64M',
        }),
      )
      assert.isTrue(Exit.isFailure(invalid))
    }),
  )
})
