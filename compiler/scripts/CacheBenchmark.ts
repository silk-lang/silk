import { createRequire } from 'node:module'
import { dirname, isAbsolute, join, resolve } from 'node:path'
import { performance } from 'node:perf_hooks'
import { pathToFileURL } from 'node:url'
import { parseArgs } from 'node:util'
import * as Data from 'effect/Data'
import * as Effect from 'effect/Effect'
import * as FileSystem from 'effect/FileSystem'
import type { PlatformError } from 'effect/PlatformError'
import * as Schema from 'effect/Schema'
import * as NativeProcess from './NativeProcess.ts'

export class CacheBenchmarkError extends Data.TaggedError('CacheBenchmarkError')<{
  readonly operation: string
  readonly message: string
  readonly reason: 'RejectedInput' | 'ExternalFailure'
  readonly cause?: unknown
}> {}

export type BackendKind = 'direct' | 'llvm'

export interface BenchmarkOptions {
  /** Fixed single installed `silk` binary used across all measured commits. */
  readonly silk: string
  readonly stdlib: string
  readonly clang?: string | undefined
  /** Existing git repository to replay; when omitted, generates a realistic synthetic Silk + C repo. */
  readonly repo?: string | undefined
  /** Number of commits to replay (or generate in synthetic mode). */
  readonly commits: number
  /** Backends to benchmark (`['direct', 'llvm']` by default). */
  readonly backends: ReadonlyArray<BackendKind>
  /** Optional `--max-size` passed to periodic `silk cache prune --force` in the GC-enabled run. */
  readonly gcMaxSize: string
  /** Relative manifest path inside the repository (e.g. `silk.toml`). */
  readonly manifest?: string | undefined
  /** Per-command timeout in milliseconds. */
  readonly timeoutMs?: number | undefined
}

export interface CommitSample {
  readonly index: number
  readonly commit: string
  readonly buildMs: number
  readonly noopMs: number
  readonly cacheBytes: number
  readonly buildBytes: number
  readonly secondWorktreeBuildMs: number | null
  readonly secondWorktreeReusedChecks: number | null
  readonly secondWorktreeStaleChecks: number | null
  readonly secondWorktreeBuildBytes: number | null
  readonly pruneDryRunMs: number | null
  readonly pruneForceMs: number | null
  readonly cacheBytesAfterPrune: number | null
}

export interface ScenarioResult {
  readonly scenario: 'single-checkout' | 'two-worktree'
  readonly backend: BackendKind
  readonly gcEnabled: boolean
  readonly samples: ReadonlyArray<CommitSample>
  readonly peakCacheBytes: number
  readonly finalCacheBytes: number
  readonly medianNoopMs: number
  readonly medianPruneScanMs: number
}

export interface BenchmarkReport {
  readonly schemaVersion: 1
  readonly silk: string
  readonly commits: number
  readonly gcMaxSize: string
  readonly results: ReadonlyArray<ScenarioResult>
}

export interface CheckReuseCounts {
  readonly reused: number
  readonly stale: number
}

const reject = (operation: string, message: string): CacheBenchmarkError =>
  new CacheBenchmarkError({ operation, message, reason: 'RejectedInput' })

const external = (operation: string, cause: unknown): CacheBenchmarkError =>
  new CacheBenchmarkError({
    operation,
    message: cause instanceof Error ? cause.message : String(cause),
    reason: 'ExternalFailure',
    cause,
  })

/** Parses `cache     20,749 checks reused, 3 stale` lines from `silk` progress output. */
export const parseCheckReuse = (output: string): CheckReuseCounts | null => {
  const match = output.match(/cache\s+([\d,]+)\s+checks reused(?:,\s+([\d,]+)\s+stale)?/)
  if (!match) return null
  const reusedRaw = match[1]
  if (reusedRaw === undefined) return null
  const reused = Number(reusedRaw.replaceAll(',', ''))
  const staleRaw = match[2]
  const stale = staleRaw === undefined ? 0 : Number(staleRaw.replaceAll(',', ''))
  if (!Number.isFinite(reused) || !Number.isFinite(stale)) return null
  return { reused, stale }
}

/** Computes the median of a non-empty array of numbers, or 0 when empty. */
export const median = (values: ReadonlyArray<number>): number => {
  if (values.length === 0) return 0
  const sorted = [...values].sort((a, b) => a - b)
  const mid = Math.floor(sorted.length / 2)
  const upper = sorted[mid]
  if (upper === undefined) return 0
  if (sorted.length % 2 === 1) return upper
  const lower = sorted[mid - 1]
  return lower === undefined ? upper : (lower + upper) / 2
}

/** Recursively sums logical byte sizes of regular files below `root` (0 when missing). */
export const measureDirectoryBytes = Effect.fn('CacheBenchmark.measureDirectoryBytes')(function* (
  root: string,
): Effect.fn.Return<number, PlatformError, FileSystem.FileSystem> {
  const fs = yield* FileSystem.FileSystem
  const exists = yield* fs.exists(root)
  if (!exists) return 0
  const stack: string[] = [root]
  let total = 0
  while (stack.length > 0) {
    const current = stack.pop()
    if (current === undefined) continue
    const entries = yield* fs.readDirectory(current).pipe(
      Effect.catch(() => Effect.succeed([] as ReadonlyArray<string>)),
    )
    for (const entry of entries) {
      const full = join(current, entry)
      const info = yield* fs.stat(full).pipe(Effect.catch(() => Effect.succeed(null)))
      if (info === null) continue
      if (info.type === 'Directory') {
        stack.push(full)
      } else if (info.type === 'File') {
        total += Number(info.size)
      }
    }
  }
  return total
})

const runCommand = Effect.fnUntraced(function* (
  file: string,
  args: ReadonlyArray<string>,
  cwd: string,
  env?: Readonly<Record<string, string | undefined>>,
  timeoutMs?: number,
) {
  const started = performance.now()
  const outcome = yield* NativeProcess.execute(file, args, { cwd, env, timeoutMs }).pipe(
    Effect.mapError((error) => external(file, error)),
  )
  const elapsedMs = Math.round((performance.now() - started) * 100) / 100
  const stdout = outcome.stdout.toString('utf8')
  const stderr = outcome.stderr.toString('utf8')
  if (outcome.status !== 0) {
    return yield* new CacheBenchmarkError({
      operation: `${file} ${args.join(' ')}`,
      message: `${file} exited ${String(outcome.status ?? outcome.signal)}: ${stderr.trim() || stdout.trim()}`,
      reason: 'ExternalFailure',
    })
  }
  return { stdout, stderr, elapsedMs }
})

/** Generates a self-contained multi-package Silk + native-C git repository with `commits` commits. */
export const createSyntheticRepository = Effect.fn('CacheBenchmark.createSyntheticRepository')(
  function* (
    directory: string,
    commits: number,
  ): Effect.fn.Return<ReadonlyArray<string>, CacheBenchmarkError | PlatformError, FileSystem.FileSystem> {
    if (!Number.isSafeInteger(commits) || commits < 1) {
      return yield* reject('createSyntheticRepository', 'commits must be a positive integer')
    }
    const fs = yield* FileSystem.FileSystem
    yield* fs.makeDirectory(join(directory, 'lib/src'), { recursive: true })
    yield* fs.makeDirectory(join(directory, 'app/src'), { recursive: true })
    yield* fs.makeDirectory(join(directory, 'app/c'), { recursive: true })

    yield* runCommand('git', ['init', '-b', 'main'], directory)
    yield* runCommand('git', ['config', 'user.email', 'bench@silk-lang.dev'], directory)
    yield* runCommand('git', ['config', 'user.name', 'Silk Benchmark'], directory)

    yield* fs.writeFileString(
      join(directory, 'lib/silk.toml'),
      '[package]\nname = "bench_lib"\nversion = "0.1.0"\nexports = ["lib"]\nsilk-version = "0.0.0"\n',
    )
    yield* fs.writeFileString(
      join(directory, 'lib/src/Stable.silk'),
      'pub fn base(x: i32) -> i32 {\n  return x * 3 + 7\n}\n',
    )
    yield* fs.writeFileString(
      join(directory, 'app/silk.toml'),
      '[package]\nname = "bench_app"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n\n[dependencies]\nbench_lib = { path = "../lib" }\n',
    )
    yield* fs.writeFileString(
      join(directory, 'app/build.silk'),
      [
        'import silk.build.plan { Plan }',
        'import silk.build.step { sourcePath }',
        '',
        'static fn make() -> Plan {',
        '  let mut plan = Plan.empty()',
        '  plan = Plan.compileC(plan, sourcePath("c/native_helper.c"))',
        '  return plan',
        '}',
        'pub const PLAN: Plan = make()',
        '',
      ].join('\n'),
    )
    yield* fs.writeFileString(
      join(directory, 'app/c/native_helper.c'),
      '#include "native_helper.h"\nint bench_native_add(int x) { return x + BENCH_NATIVE_OFFSET; }\n',
    )

    const shas: string[] = []
    for (let i = 0; i < commits; i++) {
      // Touch a library module on every commit, app main on every commit, and C header every 3rd commit.
      yield* fs.writeFileString(
        join(directory, 'lib/src/lib.silk'),
        `import Stable\n\npub fn compute(v: i32) -> i32 {\n  return Stable.base(v) + ${i}\n}\n`,
      )
      yield* fs.writeFileString(
        join(directory, 'app/c/native_helper.h'),
        `#define BENCH_NATIVE_OFFSET ${Math.floor(i / 3) + 1}\n`,
      )
      yield* fs.writeFileString(
        join(directory, 'app/src/main.silk'),
        [
          'import bench_lib.lib',
          'unsafe extern "C" fn bench_native_add(x: i32) -> i32',
          '',
          'pub fn main() -> i32 {',
          `  return lib.compute(${i + 1}) + unsafe bench_native_add(${i})`,
          '}',
          '',
        ].join('\n'),
      )
      yield* runCommand('git', ['add', '-A'], directory)
      yield* runCommand('git', ['commit', '-m', `commit ${i + 1}`], directory)
      const rev = yield* runCommand('git', ['rev-parse', 'HEAD'], directory)
      shas.push(rev.stdout.trim())
    }
    return shas
  },
)

const listCommits = Effect.fnUntraced(function* (repo: string, limit: number) {
  const rev = yield* runCommand('git', ['rev-list', '--reverse', '-n', String(limit), 'HEAD'], repo)
  const lines = rev.stdout
    .split('\n')
    .map((line) => line.trim())
    .filter((line) => line.length > 0)
  if (lines.length === 0) {
    return yield* reject('listCommits', `repository ${repo} has no commits`)
  }
  return lines
})

const acquireWorktree = Effect.fnUntraced(function* (repo: string, directory: string, commit: string) {
  return yield* Effect.acquireRelease(
    runCommand('git', ['worktree', 'add', '--detach', directory, commit], repo).pipe(
      Effect.as(directory),
    ),
    (dir) =>
      runCommand('git', ['worktree', 'remove', '--force', dir], repo).pipe(
        Effect.ignore,
      ),
  )
})

const runScenario = Effect.fnUntraced(function* (
  options: BenchmarkOptions,
  repo: string,
  commits: ReadonlyArray<string>,
  manifestRelative: string,
  scenario: 'single-checkout' | 'two-worktree',
  backend: BackendKind,
  gcEnabled: boolean,
) {
  const fs = yield* FileSystem.FileSystem
  const scratch = yield* fs.makeTempDirectoryScoped({
    prefix: `silk-cache-bench-${scenario}-${backend}-`,
  })
  const silkHome = join(scratch, 'silk-home')
  const cacheRoot = join(silkHome, 'cache/v1')
  const wt1 = yield* acquireWorktree(repo, join(scratch, 'wt1'), commits[0] ?? 'HEAD')
  const wt2 =
    scenario === 'two-worktree'
      ? yield* acquireWorktree(repo, join(scratch, 'wt2'), commits[0] ?? 'HEAD')
      : null

  const env: Record<string, string | undefined> = {
    ...process.env,
    SILK_HOME: silkHome,
    ...(options.clang ? { SILK_CLANG: options.clang } : {}),
  }
  delete env.SILK_CACHE_DIR
  delete env.SILK_CACHE_MODE

  const buildArgs = (worktree: string): string[] => [
    'build',
    '--backend',
    backend,
    '--manifest-path',
    join(worktree, manifestRelative),
    '--stdlib',
    options.stdlib,
  ]

  const samples: CommitSample[] = []
  let peakCacheBytes = 0

  for (let index = 0; index < commits.length; index++) {
    const commit = commits[index]
    if (commit === undefined) continue
    yield* runCommand('git', ['checkout', '--detach', '--force', commit], wt1)
    const built = yield* runCommand(options.silk, buildArgs(wt1), wt1, env, options.timeoutMs)
    const noop = yield* runCommand(options.silk, buildArgs(wt1), wt1, env, options.timeoutMs)

    let secondWorktreeBuildMs: number | null = null
    let secondWorktreeReusedChecks: number | null = null
    let secondWorktreeStaleChecks: number | null = null
    let secondWorktreeBuildBytes: number | null = null
    if (wt2 !== null) {
      yield* runCommand('git', ['checkout', '--detach', '--force', commit], wt2)
      const built2 = yield* runCommand(options.silk, buildArgs(wt2), wt2, env, options.timeoutMs)
      secondWorktreeBuildMs = built2.elapsedMs
      const reuse = parseCheckReuse(`${built2.stdout}\n${built2.stderr}`)
      if (reuse !== null) {
        secondWorktreeReusedChecks = reuse.reused
        secondWorktreeStaleChecks = reuse.stale
      }
      secondWorktreeBuildBytes = yield* measureDirectoryBytes(
        join(dirname(join(wt2, manifestRelative)), 'build'),
      )
    }

    const cacheBytes = yield* measureDirectoryBytes(cacheRoot)
    const buildBytes = yield* measureDirectoryBytes(
      join(dirname(join(wt1, manifestRelative)), 'build'),
    )
    if (cacheBytes > peakCacheBytes) peakCacheBytes = cacheBytes

    const dryRun = yield* runCommand(
      options.silk,
      ['cache', 'prune', '--dry-run', '--force', '--max-size', options.gcMaxSize],
      wt1,
      env,
      options.timeoutMs,
    )
    let pruneForceMs: number | null = null
    let cacheBytesAfterPrune: number | null = null
    if (gcEnabled) {
      const pruned = yield* runCommand(
        options.silk,
        ['cache', 'prune', '--force', '--max-size', options.gcMaxSize],
        wt1,
        env,
        options.timeoutMs,
      )
      pruneForceMs = pruned.elapsedMs
      cacheBytesAfterPrune = yield* measureDirectoryBytes(cacheRoot)
    }

    samples.push({
      index,
      commit: commit.slice(0, 12),
      buildMs: built.elapsedMs,
      noopMs: noop.elapsedMs,
      cacheBytes,
      buildBytes,
      secondWorktreeBuildMs,
      secondWorktreeReusedChecks,
      secondWorktreeStaleChecks,
      secondWorktreeBuildBytes,
      pruneDryRunMs: dryRun.elapsedMs,
      pruneForceMs,
      cacheBytesAfterPrune,
    })
  }

  const finalCacheBytes = yield* measureDirectoryBytes(cacheRoot)
  const noopTimes = samples.map((s) => s.noopMs)
  const pruneScanTimes = samples
    .map((s) => s.pruneDryRunMs)
    .filter((value): value is number => value !== null)

  return {
    scenario,
    backend,
    gcEnabled,
    samples,
    peakCacheBytes,
    finalCacheBytes,
    medianNoopMs: median(noopTimes),
    medianPruneScanMs: median(pruneScanTimes),
  } satisfies ScenarioResult
})

/** Runs the full multi-commit single-checkout and two-worktree cache benchmark. */
export const runBenchmark = Effect.fn('CacheBenchmark.runBenchmark')(function* (
  options: BenchmarkOptions,
): Effect.fn.Return<
  BenchmarkReport,
  CacheBenchmarkError | PlatformError,
  FileSystem.FileSystem
> {
  if (!options.silk || !isAbsolute(resolve(options.silk))) {
    return yield* reject('runBenchmark', 'silk must name an executable path')
  }
  if (!Number.isSafeInteger(options.commits) || options.commits < 1) {
    return yield* reject('runBenchmark', 'commits must be a positive integer')
  }
  if (options.backends.length === 0) {
    return yield* reject('runBenchmark', 'at least one backend must be selected')
  }

  return yield* Effect.scoped(
    Effect.gen(function* () {
      const fs = yield* FileSystem.FileSystem
      let repoPath: string
      let commits: ReadonlyArray<string>
      let manifestRelative: string
      if (options.repo !== undefined) {
        repoPath = resolve(options.repo)
        commits = yield* listCommits(repoPath, options.commits)
        manifestRelative = options.manifest ?? 'silk.toml'
      } else {
        const generated = yield* fs.makeTempDirectoryScoped({ prefix: 'silk-cache-bench-repo-' })
        commits = yield* createSyntheticRepository(generated, options.commits)
        repoPath = generated
        manifestRelative = options.manifest ?? 'app/silk.toml'
      }

      const results: ScenarioResult[] = []
      const scenarios: ReadonlyArray<'single-checkout' | 'two-worktree'> = [
        'single-checkout',
        'two-worktree',
      ]
      for (const backend of options.backends) {
        for (const scenario of scenarios) {
          for (const gcEnabled of [false, true]) {
            const result = yield* runScenario(
              options,
              repoPath,
              commits,
              manifestRelative,
              scenario,
              backend,
              gcEnabled,
            )
            results.push(result)
          }
        }
      }

      return {
        schemaVersion: 1,
        silk: resolve(options.silk),
        commits: commits.length,
        gcMaxSize: options.gcMaxSize,
        results,
      } satisfies BenchmarkReport
    }),
  )
})

const formatBytes = (bytes: number): string => {
  if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(2)} MiB`
  if (bytes >= 1024) return `${(bytes / 1024).toFixed(1)} KiB`
  return `${bytes} B`
}

/** Renders a concise Markdown summary table from a `BenchmarkReport`. */
export const formatSummaryMarkdown = (report: BenchmarkReport): string => {
  const lines = [
    '| Scenario | Backend | GC | Peak Cache | Final Cache | Median No-Op (ms) | Median Prune Scan (ms) |',
    '| --- | --- | --- | ---: | ---: | ---: | ---: |',
  ]
  for (const r of report.results) {
    lines.push(
      `| ${r.scenario} | ${r.backend} | ${r.gcEnabled ? `on (${report.gcMaxSize})` : 'off'} | ${formatBytes(r.peakCacheBytes)} | ${formatBytes(r.finalCacheBytes)} | ${r.medianNoopMs.toFixed(1)} | ${r.medianPruneScanMs.toFixed(1)} |`,
    )
  }
  return `${lines.join('\n')}\n`
}

const encodeReport = Schema.encodeEffect(Schema.fromJsonString(Schema.Unknown))

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const usage =
    'usage: node compiler/scripts/CacheBenchmark.ts --silk /path/to/silk --stdlib /path/to/stdlib [--clang /path/to/clang] [--repo /path/to/git-repo] [--manifest silk.toml] [--commits 5] [--backends direct,llvm] [--gc-max-size 64M] [--json /path/to/report.json]'
  const cli = Effect.gen(function* () {
    const { values } = yield* Effect.try({
      try: () =>
        parseArgs({
          options: {
            silk: { type: 'string' },
            stdlib: { type: 'string' },
            clang: { type: 'string' },
            repo: { type: 'string' },
            manifest: { type: 'string' },
            commits: { type: 'string', default: '5' },
            backends: { type: 'string', default: 'direct,llvm' },
            'gc-max-size': { type: 'string', default: '64M' },
            json: { type: 'string' },
            'timeout-ms': { type: 'string' },
          },
        }),
      catch: (cause) => external('parseArgs', cause),
    })
    if (!values.silk || !values.stdlib) {
      return yield* reject('cli', usage)
    }
    const commits = Number(values.commits)
    const rawBackends = (values.backends ?? 'direct,llvm')
      .split(',')
      .map((s) => s.trim())
      .filter((s) => s.length > 0)
    const backends: BackendKind[] = []
    for (const entry of rawBackends) {
      if (entry !== 'direct' && entry !== 'llvm') {
        return yield* reject('cli', `unsupported backend '${entry}' (expected 'direct' or 'llvm')`)
      }
      backends.push(entry)
    }
    const report = yield* runBenchmark({
      silk: values.silk,
      stdlib: values.stdlib,
      clang: values.clang,
      repo: values.repo,
      manifest: values.manifest,
      commits,
      backends,
      gcMaxSize: values['gc-max-size'] ?? '64M',
      timeoutMs: values['timeout-ms'] === undefined ? undefined : Number(values['timeout-ms']),
    })
    if (values.json !== undefined) {
      const fs = yield* FileSystem.FileSystem
      const encoded = yield* encodeReport(report)
      yield* fs.writeFileString(values.json, `${encoded}\n`)
    }
    yield* Effect.sync(() => {
      process.stdout.write(formatSummaryMarkdown(report))
    })
  })
  const require = createRequire(new URL('../../package.json', import.meta.url))
  const { NodeServices }: typeof import('@effect/platform-node') = await import(
    pathToFileURL(require.resolve('@effect/platform-node')).href
  )
  await Effect.runPromise(
    cli.pipe(
      Effect.provide(NodeServices.layer),
      Effect.catch((error) =>
        Effect.sync(() => {
          process.stderr.write(`${error.message}\n`)
          process.exitCode = 1
        }),
      ),
    ),
  )
}
