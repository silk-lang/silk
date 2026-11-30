// One prebuilt native compiler exercises its private request/build routes together.
import { strict as assert } from 'node:assert'
import { createHash } from 'node:crypto'
import { spawn, spawnSync, type SpawnSyncReturns } from 'node:child_process'
import { existsSync, readFileSync, readdirSync } from 'node:fs'
import { createRequire } from 'node:module'
import { basename, dirname, join, resolve } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import * as Config from 'effect/Config'
import * as Console from 'effect/Console'
import * as Data from 'effect/Data'
import * as Effect from 'effect/Effect'
import * as FileSystem from 'effect/FileSystem'
import * as Schema from 'effect/Schema'

// The ambient search path; tests prepend their own tools to it.
const ambientPath = Config.String('PATH').pipe(Config.withDefault(''), Effect.orDie)
const encodeJson = Schema.encodeSync(Schema.fromJsonString(Schema.Unknown))
const decodeJson = Schema.decodeUnknownEffect(Schema.fromJsonString(Schema.Unknown))
class VerificationError extends Data.TaggedError('NativeBuildVerificationError')<{
  readonly message: string
  readonly cause: unknown
}> {}
// A build hands its cache write to a copy of the compiler that outlives it, holding a `flock` on
// the file's `.lock` until it is done (compiler/src/driver/DetachedWriter.silk). Waiting for the
// copies below the build directories of `cwd` and of the packages beside it keeps the next step
// from reading or removing a cache the copy is still writing.
const settleCaches = (cwd: string, env: NodeJS.ProcessEnv = process.env) => {
  const directories = (path: string) =>
    existsSync(path) ? readdirSync(path, { withFileTypes: true }).filter((entry) => entry.isDirectory()).map((entry) => join(path, entry.name)) : []
  const caches = [cwd, ...directories(cwd)].map((root) => join(root, 'build', 'cache'))
  // Each compiler keeps its files in a directory below its package's (`SemanticCache.directory`).
  const workspaceLocks = caches.flatMap(directories).flatMap(directories).flatMap((cache) => readdirSync(cache).filter((name) => name.endsWith('.lock')).map((name) => join(cache, name)))
  const sharedBase = env.SILK_CACHE_DIR
    ? join(env.SILK_CACHE_DIR, 'v1', 'semantic')
    : env.SILK_HOME
      ? join(env.SILK_HOME, 'cache', 'v1', 'semantic')
      : env.HOME
        ? join(env.HOME, '.silk', 'cache', 'v1', 'semantic')
        : ''
  const sharedLocks = sharedBase && existsSync(sharedBase)
    ? directories(sharedBase).flatMap((compiler) => directories(join(compiler, 'scopes'))).flatMap((scope) => readdirSync(scope).filter((name) => name.endsWith('.lock')).map((name) => join(scope, name)))
    : []
  const locks = [...workspaceLocks, ...sharedLocks]
  if (locks.length === 0) return
  const waited = spawnSync('python3', ['-c', 'import fcntl, sys\nfor path in sys.argv[1:]:\n    fcntl.flock(open(path), fcntl.LOCK_SH)', ...locks], { encoding: 'utf8' })
  assert.equal(waited.status, 0, waited.stderr)
}
// The directory of the compiler that used `packageCache`, a package's cache directory, last: the
// first one its `compilers` file names.
const compilerCache = (packageCache: string) =>
  join(packageCache, readFileSync(join(packageCache, 'compilers'), 'utf8').split('\n')[0])
const invoke = Effect.fnUntraced(function* (
  command: string,
  args: ReadonlyArray<string>,
  cwd: string,
  env: NodeJS.ProcessEnv = process.env,
  timeout = 30_000,
  input?: string,
): Effect.fn.Return<SpawnSyncReturns<string>, VerificationError> {
  return yield* Effect.try({
    try: () => {
      const ran = spawnSync(command, args, { cwd, env, encoding: 'utf8', timeout, input })
      settleCaches(cwd, env)
      return ran
    },
    catch: (cause) => new VerificationError({ message: 'Native CLI invocation failed', cause }),
  })
})
const quote = (text: string) => `'${text.replaceAll("'", "'\\''")}'`
const program = Effect.gen(function* () {
  const compiler = process.argv[2]
  const tool = process.argv[3]
  assert.ok(compiler && tool, 'usage: node test-native-build.ts <native-compiler> <clang>')
  const silk = resolve(compiler)
  // `silk pack` refuses a 0.0.0 pin, and a released compiler builds only packages written for its
  // own release, so the fixtures this test packs pin the running compiler's release.
  const reportedVersion = spawnSync(silk, ['--version'], { encoding: 'utf8' }).stdout.trim().replace(/^silk v/, '').replace(/\+.*$/, '')
  const releasePin = reportedVersion === '0.0.0' ? '0.1.0' : reportedVersion
  const clang = resolve(tool)
  const fs = yield* FileSystem.FileSystem
  const directory = yield* fs.makeTempDirectoryScoped({ prefix: 'silk-native-build-' })
  if (!process.env.SILK_CACHE_DIR) {
    process.env.SILK_CACHE_DIR = join(directory, '.shared-cache')
  }
  const repository = resolve(dirname(fileURLToPath(import.meta.url)), '../..')
  // Reuse the existing small shared acceptance program without importing the bootstrap.
  const source = yield* fs.readFileString(
    join(repository, 'corpus/native/operator-precedence/main.silk'),
  )
  assert.ok(!source.includes('/*@splice'), 'expected the plain operator-precedence program')
  yield* fs.writeFileString(join(directory, 'main.silk'), source)
  yield* fs.writeFileString(
    join(directory, 'silk.toml'),
    '[package]\nname = "native-build"\nversion = "0.1.0"\nsource = "."\nsilk-version = "0.0.0"\n',
  )
  const sentinel = join(directory, 'clang-sentinel')
  const marker = join(directory, 'clang-called')
  yield* fs.writeFileString(sentinel, `#!/bin/sh\nprintf called > ${quote(marker)}\nexit 99\n`)
  yield* fs.chmod(sentinel, 0o755)
  // The standard library supplies the catalog runtime that roots the build.
  const standardLibrary = join(repository, 'stdlib')
  // Exercise the public definition -> request -> compiler boundary for non-default settings.
  const compilationPath = (root: string, name: string) => join(root, 'build/definitions', name, 'artifact')
  const compileSettings = Effect.fnUntraced(function* (
    root: string,
    name: string,
    settings: string,
    env: NodeJS.ProcessEnv = { ...process.env, SILK_CLANG: clang },
    artifact = 'executable',
    artifactOutput?: string,
  ) {
    if (!/^\[settings\]$/m.test(settings)) settings = `[settings]\nmodules = []\n${settings}`
    else if (!/^modules\s*=/m.test(settings)) settings = settings.replace('[settings]', '[settings]\nmodules = []')
    if (!/^\[settings.profile\]$/m.test(settings)) settings += '\n[settings.profile]\n'
    if (!/^\[settings.native\]$/m.test(settings)) settings += '\n[settings.native]\nsources = []\nlink = []\n'
    else {
      if (!/^sources\s*=/m.test(settings)) settings = settings.replace('[settings.native]', '[settings.native]\nsources = []')
      if (!/^link\s*=/m.test(settings)) settings = settings.replace('[settings.native]', '[settings.native]\nlink = []')
    }
    const output = join(root, 'build/definitions', name)
    yield* fs.makeDirectory(output, { recursive: true })
    const definition = join(output, 'definition.toml')
    const request = join(output, 'request.toml')
    yield* fs.writeFileString(definition,
      `manifest = ${encodeJson(join(root, 'silk.toml'))}\nname = ${encodeJson(name)}\nartifact = ${encodeJson(artifact)}\nstdlib = ${encodeJson(standardLibrary)}\n${settings}\n`)
    const resolved = yield* invoke(silk, ['resolve', '--definition', definition, '--output', request,
      ...(artifactOutput === undefined ? [] : ['--artifact', artifactOutput])], root, env, 120_000)
    if (resolved.status !== 0) return resolved
    return yield* invoke(silk, ['compile', '--request', request], root, env, 120_000)
  })
  const writePlan = (root: string, body: string) => fs.writeFileString(join(root, 'build.silk'),
    'import silk.build.plan { Framework, Library, Plan }\nimport silk.build.step { sourcePath }\nimport silk.core.target { Target, OperatingSystem }\n' +
    `static fn make() -> Plan {\n  let mut plan = Plan.empty()\n${body}\n  return plan\n}\npub const PLAN: Plan = make()\n`)
  // The rest of the checks build in the `greeting` project for these targets.
  const foreign = process.platform === 'darwin' ? 'x86_64-unknown-linux-gnu' : 'aarch64-apple-darwin'
  const hostTarget = `${process.arch === 'arm64' ? 'aarch64' : 'x86_64'}-${process.platform === 'darwin' ? 'apple-darwin' : 'unknown-linux-gnu'}`
  const initialized = yield* invoke(silk, ['init', 'greeting', '-t', 'minimal'], directory)
  assert.equal(initialized.status, 0, initialized.stderr)
  // `test` builds the project's runner below `build/` as an executable, whatever the
  // manifest's artifact, and runs the tests that --file and --filter select; a failing test makes
  // the status 1, and a selection outside the source root is refused before anything is built.
  yield* fs.makeDirectory(join(directory, 'tested/src/util'), { recursive: true })
  yield* fs.writeFileString(
    join(directory, 'tested/silk.toml'),
    '[package]\nname = "tested"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n',
  )
  yield* fs.writeFileString(
    join(directory, 'tested/src/main.silk'),
    'import util.check\n\npub fn answer() -> i32 {\n  return check.half(84)\n}\n\ntest fn rootPasses() -> () {\n}\n',
  )
  yield* fs.writeFileString(
    join(directory, 'tested/src/util/check.silk'),
    'import silk.testing.testing { AssertionError, Testing }\n\npub fn half(value: i32) -> i32 {\n  return value / 2\n}\n\ntest effect fn halvesEvenly() -> () ! AssertionError<\'static> {\n  run Testing.expect(half(84) == 42, "84 halves to 42")\n}\n\ntest effect fn failsOnPurpose() -> () ! AssertionError<\'static> {\n  run Testing.expect(half(3) == 2, "integer division truncates")\n}\n\ntest fn dividesByZero() -> () {\n  let zero: i32 = 0\n  let _quotient = half(2) / zero\n}\n',
  )
  const selectedTests = yield* invoke(
    silk,
    [
      'test',
      '--no-cache',
      '--cache-mode',
      'workspace',
      '--stdlib',
      standardLibrary,
      '--file',
      'src/util/check.silk',
      '--filter',
      'EVEN',
    ],
    join(directory, 'tested'),
    { ...process.env, SILK_CLANG: clang },
  )
  assert.equal(selectedTests.status, 0, selectedTests.stderr)
  assert.match(selectedTests.stdout, /util\/check::halvesEvenly\n/)
  // The runner's build reports its phases as a program's does, and keeps a semantic cache of its
  // own beside the package's so the next runner build checks and emits only what an edit reaches.
  assert.match(selectedTests.stderr, /^Compiling tested tests \(/m)
  assert.match(selectedTests.stderr, /^ {2}codegen +[\d,]+ functions? /m)
  assert.equal(yield* fs.exists(join(directory, 'tested/build/cache/tested@tests')), true)
  assert.match(
    selectedTests.stdout,
    /1 passed, 0 failed \(0 cached, 1 executed, 1 selected, 4 discovered\)/,
  )
  assert.equal(
    yield* fs.exists(join(directory, 'tested/build', hostTarget, 'dev/tested-tests')),
    true,
  )
  const runnerRecord = join(directory, 'tested/build', hostTarget, 'dev/tested-tests.inputs')
  const firstRecord = yield* fs.readFile(runnerRecord)
  // No passing test is recorded yet (the first run used --no-cache), so a plain `silk test` runs
  // every selected test.
  const failedTests = yield* invoke(
    silk,
    ['test', '--stdlib', standardLibrary],
    join(directory, 'tested'),
    { ...process.env, SILK_CLANG: clang },
  )
  assert.equal(failedTests.status, 1, failedTests.stderr)
  // The first build's record already describes the unchanged project, so this run reused its
  // runner and left the record as it was.
  assert.deepEqual(yield* fs.readFile(runnerRecord), firstRecord, 'the second test run reuses the runner')
  // A test that traps fails with its report under its name, and the tests after it still run.
  assert.match(
    failedTests.stdout,
    /util\/check::dividesByZero\n {4}fatal trap: division by zero\n(.*\n)* {4}FAIL {2}stopped the test process\n(.*\n)*  util\/check::halvesEvenly\n {4}PASS/,
  )
  // A failed expectation names where it failed.
  assert.match(
    failedTests.stdout,
    /util\/check::failsOnPurpose\n {4}assertion failed: integer division truncates\n {6}at [^\n]*failsOnPurpose \([^\n]*:12:3\)\n {4}FAIL/,
  )
  assert.match(failedTests.stdout, /2 passed, 2 failed \(0 cached, 4 executed, 4 selected, 4 discovered\)/)
  // A test that passed is recorded, and the unchanged runner skips it while its code and inputs
  // stay the same.
  const passArguments = ['test', '--stdlib', standardLibrary, '--file', 'src/util/check.silk', '--filter', 'EVEN']
  const passedTests = yield* invoke(silk, passArguments, join(directory, 'tested'), { ...process.env, SILK_CLANG: clang })
  assert.equal(passedTests.status, 0, passedTests.stderr)
  const replayedTests = yield* invoke(silk, passArguments, join(directory, 'tested'), { ...process.env, SILK_CLANG: clang })
  assert.equal(replayedTests.status, 0, replayedTests.stderr)
  assert.match(replayedTests.stdout, /util\/check::halvesEvenly\n {4}CACHED\n/)
  assert.match(replayedTests.stdout, /1 passed, 0 failed \(1 cached, 0 executed, 1 selected, 4 discovered\)/)
  // `--no-cache` runs them again.
  const forcedTests = yield* invoke(
    silk,
    ['test', '--no-cache', ...passArguments.slice(1)],
    join(directory, 'tested'),
    { ...process.env, SILK_CLANG: clang },
  )
  assert.equal(forcedTests.status, 0, forcedTests.stderr)
  assert.match(forcedTests.stdout, /1 passed, 0 failed \(0 cached, 1 executed, 1 selected, 4 discovered\)/)
  // An edit in a separate test admits a second member. A test that calls the dispatcher
  // must run again even though it still passes the same concrete value.
  const dispatchTests = join(directory, 'dispatch-tests')
  yield* fs.makeDirectory(join(dispatchTests, 'src'), { recursive: true })
  yield* fs.writeFileString(join(dispatchTests, 'silk.toml'), '[package]\nname = "dispatch-tests"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n')
  yield* fs.writeFileString(join(dispatchTests, 'src/main.silk'), `import members
test fn readsFirst() -> () { drop members.first() }
test fn independent() -> () {}
test fn changesMemberSet() -> () { drop members.second() }
`)
  const dispatchMembersSource = `interface Read { fn read(self: &Self) -> i32 }
struct First {}
struct Second {}
impl Read for First { fn read(self: &Self) -> i32 { return 1 } }
impl Read for Second { fn read(self: &Self) -> i32 { return 2 } }
@inlineNever
fn read(value: &any Read) -> i32 { return value.read() }
pub fn first() -> i32 { let member = First {} return read(&member) }
`
  for (const second of ['return 2', 'let member = Second {} return read(&member)']) {
    yield* fs.writeFileString(join(dispatchTests, 'src/members.silk'), dispatchMembersSource + `pub fn second() -> i32 { ${second} }\n`)
    const tests = yield* invoke(silk, ['test', '--stdlib', standardLibrary], dispatchTests, { ...process.env, SILK_CLANG: clang })
    assert.equal(tests.status, 0, tests.stderr)
    assert.match(tests.stdout, /main::readsFirst\n {4}PASS/)
    if (second === 'return 2') assert.match(tests.stdout, /0 cached, 3 executed/)
    else {
      assert.match(tests.stdout, /main::independent\n {4}CACHED/)
      assert.match(tests.stdout, /1 cached, 2 executed/)
    }
  }
  // Replay the same edits through a long-lived checker and a new store at each step. Both a
  // missing witness and an operation with a by-value receiver disappear again after repair.
  const dispatchEdits = [
    ['body', 'let member = Second {}', 'let member: i32 = 2'],
    ['body', 'let member: i32 = 2', 'let member = Second {}'],
    ['header-new-type', 'interface Read { fn read(self: &Self)', 'interface Read { fn read(self: Self)'],
    ['header-new-type', 'interface Read { fn read(self: Self)', 'interface Read { fn read(self: &Self)'],
  ].map(([kind, before, after]) =>
    `[[edit]]\nkind = "${kind}"\nmodule = "members.silk"\nfind = "${before}"\nreplace = "${after}"\n`)
  yield* fs.writeFileString(join(dispatchTests, 'edits.toml'), dispatchEdits.join('\n'))
  const checkedMembership = yield* invoke(silk, ['check', '--stdlib', standardLibrary, '--replay', 'edits.toml', '--differential'], dispatchTests)
  assert.equal(checkedMembership.status, 0, checkedMembership.stderr)
  const verdicts = [...(checkedMembership.stdout + checkedMembership.stderr).matchAll(/silk-replay-differential step=\d+ rejections=(\d+) differences=(\d+)/g)]
  assert.deepEqual(verdicts.map(([, rejected, differences]) => [Number(rejected), Number(differences)]),
    [[0, 0], [1, 0], [0, 0], [1, 0], [0, 0]])
  // A selection that matches no test verified nothing, so it fails, and running it again fails the
  // same way.
  for (let attempt = 0; attempt < 2; attempt++) {
    const unmatchedTests = yield* invoke(
      silk,
      ['test', '--stdlib', standardLibrary, '--filter', 'zzz'],
      join(directory, 'tested'),
      { ...process.env, SILK_CLANG: clang },
    )
    assert.equal(unmatchedTests.status, 1, unmatchedTests.stderr)
    assert.match(unmatchedTests.stderr, /no tests matched/)
  }
  // A test past its --timeout and a test that overflows the stack each fail with a report naming
  // why, and the remaining tests still run.
  yield* fs.makeDirectory(join(directory, 'stuck/src'), { recursive: true })
  yield* fs.writeFileString(
    join(directory, 'stuck/silk.toml'),
    '[package]\nname = "stuck"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n',
  )
  yield* fs.writeFileString(
    join(directory, 'stuck/src/main.silk'),
    'fn deep(n: i64) -> i64 {\n  if n == 0 { return 0 }\n  return deep(n - 1) + 1\n}\n\npub fn main() -> i32 {\n  return 0\n}\n\ntest fn overflows() {\n  let _depth = deep(100000000)\n}\n\ntest fn spins() {\n  let mut i: i64 = 0\n  while i >= 0 {\n    i = i - 1 + 1\n  }\n}\n\ntest fn zFinishes() {\n}\n',
  )
  const stuckTests = yield* invoke(
    silk,
    ['test', '--stdlib', standardLibrary, '--timeout', '1'],
    join(directory, 'stuck'),
    { ...process.env, SILK_CLANG: clang },
  )
  assert.equal(stuckTests.status, 1, stuckTests.stderr)
  assert.match(stuckTests.stderr, /^fatal trap: stack overflow$/m)
  assert.match(stuckTests.stderr, /the test did not finish within 1 s/)
  assert.match(stuckTests.stdout, /main::zFinishes\n {4}PASS/)
  assert.match(stuckTests.stdout, /1 passed, 2 failed/)
  // `silk doctest` in a package checks every example, then builds and runs each one with a
  // `main`, which passes when it returns 0. A hyphenated package is imported as its dependents
  // write it, and `no_run` examples only compile.
  yield* fs.makeDirectory(join(directory, 'round-shapes/src'), { recursive: true })
  yield* fs.writeFileString(
    join(directory, 'round-shapes/silk.toml'),
    '[package]\nname = "round-shapes"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n',
  )
  yield* fs.writeFileString(
    join(directory, 'round-shapes/src/lib.silk'),
    [
      '/// Three times `diameter`.',
      '///',
      '/// ```silk',
      '/// import round_shapes.lib { circumference }',
      '///',
      '/// pub fn main() -> i32 {',
      '///   return circumference(2) - 6',
      '/// }',
      '/// ```',
      '///',
      '/// ```silk',
      '/// import lib { circumference }',
      '/// import silk.core.effect { Effect }',
      '/// import silk.io.writer_native { StdoutWriter }',
      '/// import silk.io.writer { Writer, WriterError }',
      '///',
      '/// pub effect fn main() -> i32 ! WriterError {',
      '///   let mut out = StdoutWriter.make()',
      '///   run Writer.writeAll(b"wrong\\n") |> Effect.provideMut<Writer>(&mut out)',
      '///   return circumference(1)',
      '/// }',
      '/// ```',
      '///',
      '/// ```silk,no_run',
      '/// import lib { circumference }',
      '///',
      '/// pub fn main() -> i32 {',
      '///   return circumference(5)',
      '/// }',
      '/// ```',
      'pub fn circumference(diameter: i32) -> i32 {',
      '  return diameter * 3',
      '}',
      '',
    ].join('\n'),
  )
  const doctests = yield* invoke(
    silk,
    ['doctest', '--stdlib-root', standardLibrary],
    join(directory, 'round-shapes/src'),
    { ...process.env, SILK_CLANG: clang },
  )
  assert.equal(doctests.status, 1, doctests.stderr)
  assert.match(doctests.stdout, /lib\.silk:3 \(byte \d+\): PASSED\n/)
  assert.match(doctests.stdout, /lib\.silk:11 \(byte \d+\): FAILED: the example exited with status 3\nwrong\n/)
  assert.match(doctests.stdout, /lib\.silk:24 \(byte \d+\): PASSED\n/)
  assert.match(doctests.stdout, /Doctest: 3 collected, 2 passed, 0 skipped, 1 failed\./)
  assert.equal(yield* fs.exists(join(directory, 'round-shapes/src/doctest_example.silk')), false)
  // Package commands take --clang as they honor SILK_CLANG, and a Clang that cannot start fails
  // the target with the usual per-target and summary lines.
  const clangTests = yield* invoke(
    silk,
    ['test', '--no-cache', '--stdlib', standardLibrary, '--filter', 'EVEN', '--clang', clang],
    join(directory, 'tested'),
    { ...process.env, SILK_CLANG: sentinel },
  )
  assert.equal(clangTests.status, 0, clangTests.stderr)
  yield* fs.writeFileString(join(directory, 'tested/silk.toml'),
    '[package]\nname = "tested"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n')
  yield* fs.writeFileString(join(directory, 'tested/src/main.silk'), 'pub fn main() -> i32 { return 0 }\n')
  const unstartedBuild = yield* invoke(
    silk,
    ['build', '--stdlib', standardLibrary, '--clang', join(directory, 'no-such-clang')],
    join(directory, 'tested'),
    { ...process.env, SILK_CLANG: clang },
  )
  assert.equal(unstartedBuild.status, 2, unstartedBuild.stderr)
  assert.match(unstartedBuild.stderr, /no-such-clang \(from --clang\)/)
  // A link counts nothing, so its failed row has no detail after `failed`.
  assert.match(unstartedBuild.stderr, /^  link      failed +[0-9.ms ]+s$/m)
  assert.doesNotMatch(unstartedBuild.stderr, /failed:/)
  assert.match(unstartedBuild.stderr, /^Failed tested in /m)
  // Source commands construct one package without discovering a nearby manifest.
  const unpackaged = yield* fs.makeTempDirectoryScoped({ prefix: 'silk-unpackaged-' })
  yield* fs.writeFileString(join(unpackaged, 'lone.silk'), 'pub fn main() -> i32 { return 0 }\ntest fn lone() -> () {}\n')
  for (const command of ['build', 'test']) {
    const lone = yield* invoke(silk,
      [command, 'lone.silk', '-o', `lone-${command}`, '--stdlib', standardLibrary], unpackaged,
      { ...process.env, SILK_CLANG: clang })
    assert.equal(lone.status, 0, `${command}: ${lone.stderr}`)
  }
  // Target conditions in ordinary static code omit irrelevant native requirements.
  const otherSystem = hostTarget.includes('apple-darwin') ? 'Linux' : 'Darwin'
  yield* fs.writeFileString(join(unpackaged, 'silk.toml'),
    '[package]\nname = "linked"\nversion = "0.1.0"\nsource = "."\nsilk-version = "0.0.0"\n')
  yield* fs.writeFileString(join(unpackaged, 'main.silk'), 'pub fn main() -> i32 { return 0 }\n')
  yield* writePlan(unpackaged, `  if Target.operatingSystem() == OperatingSystem.${otherSystem} {
    plan = Plan.linkFramework(plan, "Security", Framework.make())
    plan = Plan.linkLibrary(plan, "nosuchlibrary", Library.dynamicSearch())
  }`)
  const skippedInput = yield* invoke(silk, ['build', '--stdlib', standardLibrary], unpackaged, { ...process.env, SILK_CLANG: clang })
  assert.equal(skippedInput.status, 0, skippedInput.stderr)
  // A library's native plan reaches every executable that depends on it, after the
  // executable's own inputs, so the executable's manifest repeats none of it.
  const propagated = yield* fs.makeTempDirectoryScoped({ prefix: 'silk-propagated-' })
  for (const member of ['shim', 'middle', 'app']) yield* fs.makeDirectory(join(propagated, member), { recursive: true })
  yield* fs.writeFileString(join(propagated, 'shim/offset.c'), 'int shim_offset(void) { return 3; }\n')
  const shimObject = yield* invoke(clang, ['-c', '-fPIC', 'offset.c', '-o', 'offset.o'], join(propagated, 'shim'))
  assert.equal(shimObject.status, 0, shimObject.stderr)
  const shimArchive = yield* invoke(join(dirname(clang), 'llvm-ar'), ['rcs', 'libshim.a', 'offset.o'], join(propagated, 'shim'))
  assert.equal(shimArchive.status, 0, shimArchive.stderr)
  yield* fs.writeFileString(join(propagated, 'shim/silk.toml'),
    '[package]\nname = "shim"\nversion = "0.1.0"\nsource = "."\nexports = ["Shim"]\nsilk-version = "0.0.0"\n')
  yield* writePlan(join(propagated, 'shim'), '  plan = Plan.linkArchive(plan, sourcePath("libshim.a"))')
  yield* fs.writeFileString(
    join(propagated, 'shim/Shim.silk'),
    'unsafe extern "C" fn shim_offset() -> i32\n\npub fn offset() -> i32 {\n  return unsafe shim_offset()\n}\n',
  )
  // A package between the executable and the library reaches it too, and an input two packages
  // list links once.
  yield* fs.writeFileString(
    join(propagated, 'middle/silk.toml'),
    '[package]\nname = "middle"\nversion = "0.1.0"\nsource = "."\nexports = ["Middle"]\nsilk-version = "0.0.0"\n\n[dependencies]\nshim = { path = "../shim" }\n',
  )
  yield* fs.writeFileString(
    join(propagated, 'middle/Middle.silk'),
    'import shim.Shim\n\npub fn doubled() -> i32 {\n  return Shim.offset() * 2\n}\n',
  )
  yield* fs.writeFileString(
    join(propagated, 'app/silk.toml'),
    '[package]\nname = "app"\nversion = "0.1.0"\nsource = "."\nsilk-version = "0.0.0"\n\n[dependencies]\nmiddle = { path = "../middle" }\nshim = { path = "../shim" }\n',
  )
  yield* fs.writeFileString(
    join(propagated, 'app/main.silk'),
    'import middle.Middle\nimport shim.Shim\n\npub fn main() -> i32 {\n  return Middle.doubled() + Shim.offset()\n}\n',
  )
  for (const round of [1, 2]) {
    const linkedApp = yield* invoke(silk, ['run', '--quiet', '--stdlib', standardLibrary], join(propagated, 'app'), { ...process.env, SILK_CLANG: clang })
    assert.equal(linkedApp.status, 9, `round ${round}: ${linkedApp.stderr}`)
  }
  // A dependency cannot read a native input outside its package through a source path.
  yield* writePlan(join(propagated, 'shim'), '  plan = Plan.linkArchive(plan, sourcePath("/tmp/libshim.a"))')
  const refusedDependencyInput = yield* invoke(silk, ['build', '--stdlib', standardLibrary], join(propagated, 'app'), { ...process.env, SILK_CLANG: clang })
  assert.equal(refusedDependencyInput.status, 1, refusedDependencyInput.stderr)
  assert.match(refusedDependencyInput.stderr, /shim\/build\.silk: build\.silk computes no plan:/)
  // A library's native sources compile with Clang into cached objects that reach every
  // executable depending on it. A build that changes nothing reuses the executable without
  // linking; an edit to a header or to one file compiles only the files it reaches; a check
  // compiles nothing; and a flag that loads code or a path outside the package is refused.
  const sourcesRoot = yield* fs.makeTempDirectoryScoped({ prefix: 'silk-native-sources-' })
  for (const member of ['clib/native', 'clib/include', 'app']) yield* fs.makeDirectory(join(sourcesRoot, member), { recursive: true })
  yield* fs.writeFileString(join(sourcesRoot, 'clib/silk.toml'),
    '[package]\nname = "clib"\nversion = "0.1.0"\nsource = "."\nexports = ["Clib"]\nsilk-version = "0.0.0"\n')
  const clibPlan = '  plan = Plan.compileNative(plan, "c", sourcePath("native/add.c"), &["-DBASE=40"], &[sourcePath("include")])\n' +
    '  plan = Plan.compileSources(plan, "c", sourcePath("native"), "two*.c", &["-DVALUE=2"], &[])\n'
  yield* writePlan(join(sourcesRoot, 'clib'), clibPlan)
  yield* fs.writeFileString(join(sourcesRoot, 'clib/include/extra.h'), '#define EXTRA 1\n')
  yield* fs.writeFileString(join(sourcesRoot, 'clib/native/add.c'), '#include "extra.h"\n#ifdef VALUE\n#error flags leaked between translation units\n#endif\nint clib_add(int a) { return a + BASE + EXTRA; }\n')
  yield* fs.writeFileString(join(sourcesRoot, 'clib/native/two.c'), '#ifdef BASE\n#error flags leaked between translation units\n#endif\nint clib_two(void) { return VALUE; }\n')
  yield* fs.writeFileString(
    join(sourcesRoot, 'clib/Clib.silk'),
    'unsafe extern "C" fn clib_add(a: i32) -> i32\nunsafe extern "C" fn clib_two() -> i32\n\npub fn value() -> i32 {\n  return unsafe clib_add(unsafe clib_two())\n}\n',
  )
  yield* fs.writeFileString(join(sourcesRoot, 'app/silk.toml'), '[package]\nname = "app"\nversion = "0.1.0"\nsource = "."\nsilk-version = "0.0.0"\n\n[dependencies]\nclib = { path = "../clib" }\n')
  yield* fs.writeFileString(join(sourcesRoot, 'app/main.silk'), 'import clib.Clib\n\npub fn main() -> i32 {\n  return Clib.value()\n}\n')
  const compiledApp = join(sourcesRoot, 'app')
  const sourcesEnvironment = { ...process.env, SILK_CLANG: clang, SILK_CACHE_MODE: 'workspace' }
  const nativeCache = join(compiledApp, `build/${hostTarget}/dev/app.native`)
  const nativeObjects = Effect.fnUntraced(function* () {
    return (yield* fs.readDirectory(nativeCache)).filter((name) => name.endsWith('.o')).sort()
  })
  const sourcesRun = Effect.fnUntraced(function* (expected: number) {
    const built = yield* invoke(silk, ['build', '--stdlib', standardLibrary, '--timings'], compiledApp, sourcesEnvironment)
    assert.equal(built.status, 0, built.stderr)
    const ran = yield* invoke(join(compiledApp, `build/${hostTarget}/dev/app`), [], compiledApp, sourcesEnvironment)
    assert.equal(ran.status, expected, ran.stderr)
    return built.stdout + built.stderr
  })
  const sourcesChecked = yield* invoke(silk, ['check', '--stdlib', standardLibrary], compiledApp, sourcesEnvironment)
  assert.equal(sourcesChecked.status, 0, sourcesChecked.stderr)
  assert.ok(!(yield* fs.exists(nativeCache)), 'a check compiles no native source')
  yield* sourcesRun(43)
  const firstObjects = yield* nativeObjects()
  assert.equal(firstObjects.length, 2)
  assert.doesNotMatch(yield* sourcesRun(43), /^\s+link\s/m, 'an unchanged rebuild neither compiles nor links')
  yield* fs.writeFileString(join(sourcesRoot, 'clib/include/extra.h'), '#define EXTRA 5\n')
  yield* sourcesRun(47)
  assert.deepEqual(yield* nativeObjects(), firstObjects, 'a header edit recompiles the objects in place')
  yield* fs.writeFileString(join(sourcesRoot, 'clib/native/two.c'), 'int clib_two(void) { return 3; }\n')
  yield* sourcesRun(48)
  const editedNativeObjects = (yield* nativeObjects()).filter((name) => !firstObjects.includes(name))
  assert.equal(editedNativeObjects.length, 1, `an edit to one file compiles one object, added ${editedNativeObjects.join(', ')}`)
  // A file Clang reads through `#embed` and a `..` path is in the object's record, so an edit to it
  // alone compiles the object again (#3152).
  yield* fs.makeDirectory(join(sourcesRoot, 'clib/data'), { recursive: true })
  yield* fs.writeFile(join(sourcesRoot, 'clib/data/blob.bin'), new Uint8Array([3]))
  yield* fs.writeFileString(
    join(sourcesRoot, 'clib/native/two.c'),
    'static const unsigned char blob[] = {\n#embed "../data/blob.bin"\n};\nint clib_two(void) { return blob[0]; }\n',
  )
  yield* sourcesRun(48)
  yield* fs.writeFile(join(sourcesRoot, 'clib/data/blob.bin'), new Uint8Array([4]))
  yield* sourcesRun(49)
  for (const operation of [
    'Plan.cFlag(plan, "-fplugin=evil.so")',
    'Plan.cFlag(plan, "-Wl,-rpath,/tmp")',
    'Plan.compileC(plan, sourcePath("../outside.c"))',
    'Plan.includePath(plan, sourcePath("/usr/include"))',
  ]) {
    yield* writePlan(join(sourcesRoot, 'clib'), `  plan = ${operation}`)
    const refusedSources = yield* invoke(silk, ['build', '--stdlib', standardLibrary], compiledApp, sourcesEnvironment)
    assert.notEqual(refusedSources.status, 0, refusedSources.stderr)
  }
  yield* writePlan(join(sourcesRoot, 'clib'), clibPlan + '  plan = Plan.compileC(plan, sourcePath("native/broken.c"))')
  yield* fs.writeFileString(join(sourcesRoot, 'clib/native/broken.c'), 'int broken(void) { return missing; }\n')
  const brokenSource = yield* invoke(silk, ['build', '--stdlib', standardLibrary], compiledApp, sourcesEnvironment)
  assert.equal(brokenSource.status, 1, brokenSource.stderr)
  assert.match(brokenSource.stderr, /broken\.c:1:27: error: use of undeclared identifier 'missing'/)
  // `[native.archive.<name>]` pins an archive by URL and SHA-256; Plan.archivePath names its files
  // in typed source and link inputs. A build fetches it once into the archive store (here from a
  // file:/// mirror), refuses a wrong digest before extracting anything, fails clearly when
  // SILK_OFFLINE is set and it is missing, and a root or machine override replaces it.
  const vendorArchived = yield* fs.makeTempDirectoryScoped({ prefix: 'silk-native-archive-' })
  for (const member of ['vend-1/include', 'vend-1/lib', 'alt/include', 'alt/lib', 'sys/native', 'app', 'home']) {
    yield* fs.makeDirectory(join(vendorArchived, member), { recursive: true })
  }
  const packVendor = Effect.fnUntraced(function* (root: string, base: number) {
    yield* fs.writeFileString(join(vendorArchived, root, 'include/vend.h'), 'int vend_base(void);\n')
    yield* fs.writeFileString(join(vendorArchived, `${root}.c`), `int vend_base(void) { return ${base}; }\n`)
    const vendorObject = yield* invoke(clang, ['-c', '-fPIC', `${root}.c`, '-o', `${root}.o`], vendorArchived)
    assert.equal(vendorObject.status, 0, vendorObject.stderr)
    const indexed = yield* invoke(join(dirname(clang), 'llvm-ar'), ['rcs', join(root, 'lib/libvend.a'), `${root}.o`], vendorArchived)
    assert.equal(indexed.status, 0, indexed.stderr)
  })
  yield* packVendor('vend-1', 30)
  yield* packVendor('alt', 50)
  const packed = yield* invoke('tar', ['czf', 'vend.tar.gz', 'vend-1'], vendorArchived)
  assert.equal(packed.status, 0, packed.stdout + packed.stderr)
  const vendDigest = createHash('sha256').update(yield* fs.readFile(join(vendorArchived, 'vend.tar.gz'))).digest('hex')
  const sysManifest = (digest: string, url = `file://${join(vendorArchived, 'vend.tar.gz')}`) =>
    '[package]\nname = "sys"\nversion = "0.1.0"\nsource = "."\nexports = ["Sys"]\nsilk-version = "0.0.0"\n'
    + `[native.archive.vend]\nurl = "${url}"\nsha256 = "${digest}"\nstrip = 1\n`
  yield* fs.writeFileString(join(vendorArchived, 'sys/silk.toml'), sysManifest(vendDigest))
  const archivePlan = (name = 'vend', path = 'lib/libvend.a') =>
    `  plan = Plan.compileC(plan, sourcePath("native/shim.c"))\n` +
    `  plan = Plan.includePath(plan, Plan.archivePath("vend", "include"))\n` +
    `  plan = Plan.linkArchive(plan, Plan.archivePath("${name}", "${path}"))\n`
  yield* writePlan(join(vendorArchived, 'sys'), archivePlan())
  yield* fs.writeFileString(join(vendorArchived, 'sys/native/shim.c'), '#include "vend.h"\nint shim_value(void) { return vend_base() + 5; }\n')
  yield* fs.writeFileString(join(vendorArchived, 'sys/Sys.silk'), 'unsafe extern "C" fn shim_value() -> i32\n\npub fn value() -> i32 {\n  return unsafe shim_value()\n}\n')
  const appManifest = '[package]\nname = "app"\nversion = "0.1.0"\nsource = "."\nsilk-version = "0.0.0"\n\n[dependencies]\nsys = { path = "../sys" }\n'
  yield* fs.writeFileString(join(vendorArchived, 'app/silk.toml'), appManifest)
  yield* fs.writeFileString(join(vendorArchived, 'app/main.silk'), 'import sys.Sys\n\npub fn main() -> i32 {\n  return Sys.value()\n}\n')
  const archivedApp = join(vendorArchived, 'app')
  const vendorArchiveEnvironment = { ...process.env, SILK_CLANG: clang, SILK_HOME: join(vendorArchived, 'home') }
  const archiveStore = join(vendorArchived, 'home/archives')
  const archivedBuild = Effect.fnUntraced(function* (environment: Record<string, string | undefined>) {
    return yield* invoke(silk, ['build', '--stdlib', standardLibrary], archivedApp, environment)
  })
  const archivedRun = Effect.fnUntraced(function* (expected: number, environment: Record<string, string | undefined> = vendorArchiveEnvironment) {
    const vendorBuilt = yield* archivedBuild(environment)
    assert.equal(vendorBuilt.status, 0, vendorBuilt.stderr)
    const vendorRan = yield* invoke(join(archivedApp, `build/${hostTarget}/dev/app`), [], archivedApp, environment)
    assert.equal(vendorRan.status, expected, vendorRan.stderr)
  })
  // Native code reads the archive, so it is fetched when that code compiles: a build failure (2),
  // not a plan the package cannot compute (1).
  const offline = yield* archivedBuild({ ...vendorArchiveEnvironment, SILK_OFFLINE: '1' })
  assert.equal(offline.status, 2, offline.stderr)
  assert.match(offline.stderr, /archive vend is not in the archive store and SILK_OFFLINE is set/)
  yield* fs.writeFileString(join(vendorArchived, 'sys/silk.toml'), sysManifest('0'.repeat(64)))
  const mismatched = yield* archivedBuild(vendorArchiveEnvironment)
  assert.equal(mismatched.status, 2, mismatched.stderr)
  assert.match(mismatched.stderr, new RegExp(`archive vend from file://.* has SHA-256 ${vendDigest}, but its manifest pins 0{64}; nothing was extracted`))
  assert.ok(!(yield* fs.exists(join(archiveStore, vendDigest))), 'a mismatched archive is never extracted')
  // SILK_ARCHIVE_MIRROR rewrites the URL's prefix, here to a file:/// directory, and the digest is
  // still checked; a malformed entry is refused.
  yield* fs.writeFileString(join(vendorArchived, 'sys/silk.toml'), sysManifest(vendDigest, 'https://archives.invalid/vend.tar.gz'))
  const malformedMirror = yield* archivedBuild({ ...vendorArchiveEnvironment, SILK_ARCHIVE_MIRROR: 'https://archives.invalid/' })
  assert.equal(malformedMirror.status, 2, malformedMirror.stderr)
  assert.match(malformedMirror.stderr, /SILK_ARCHIVE_MIRROR entry https:\/\/archives\.invalid\/ is not <prefix>=<replacement>/)
  yield* archivedRun(35, { ...vendorArchiveEnvironment, SILK_ARCHIVE_MIRROR: `https://archives.invalid/=file://${vendorArchived}/` })
  yield* fs.remove(join(archiveStore, vendDigest), { recursive: true })
  yield* fs.remove(join(archiveStore, `${vendDigest}.fetched`))
  yield* fs.writeFileString(join(vendorArchived, 'sys/silk.toml'), sysManifest(vendDigest))
  yield* archivedRun(35)
  assert.ok(yield* fs.exists(join(archiveStore, vendDigest, 'lib/libvend.a')), 'the archive is extracted below its digest, its top directory stripped')
  yield* archivedRun(35, { ...vendorArchiveEnvironment, SILK_OFFLINE: '1' })
  yield* fs.writeFileString(join(vendorArchived, 'app/silk.toml'), `${appManifest}\n[native.override.vend]\npath = "${join(vendorArchived, 'alt')}"\n`)
  const manifestOverride = yield* archivedBuild()
  assert.equal(manifestOverride.status, 2, 'manifest [native.override] was accepted')
  assert.match(manifestOverride.stderr, /override/)
  yield* fs.writeFileString(join(vendorArchived, 'app/silk.toml'), appManifest)
  yield* fs.writeFileString(join(vendorArchived, 'home/native-overrides.toml'), '[native.override.vend]\npath = "../alt"\n')
  yield* archivedRun(55)
  // A declared archive is named by its bytes in the link stamp: an unchanged rebuild links
  // nothing, and new bytes at the same path link again.
  const archivedExecutable = join(archivedApp, `build/${hostTarget}/dev/app`)
  const archivedAt = (yield* fs.stat(archivedExecutable)).mtime
  yield* archivedRun(55)
  assert.deepEqual((yield* fs.stat(archivedExecutable)).mtime, archivedAt, 'an unchanged build with a declared archive leaves the executable as it was')
  yield* packVendor('alt', 60)
  yield* archivedRun(65)
  yield* packVendor('alt', 50)
  yield* archivedRun(55)
  yield* fs.remove(join(vendorArchived, 'home/native-overrides.toml'))
  yield* archivedRun(35)
  for (const [name, path] of [['other', 'lib/libvend.a'], ['vend', '../outside']]) {
    yield* writePlan(join(vendorArchived, 'sys'), archivePlan(name, path))
    const refusedArchive = yield* archivedBuild(vendorArchiveEnvironment)
    assert.equal(refusedArchive.status, 1, refusedArchive.stderr)
    assert.match(refusedArchive.stderr, /sys\/build\.silk: build\.silk computes no plan:/)
  }
  yield* writePlan(join(vendorArchived, 'sys'), archivePlan())
  yield* fs.writeFileString(join(vendorArchived, 'sys/silk.toml'),
    sysManifest(vendDigest).replace('[native.archive.vend]', '[native.archive.vend.targets.no-such-target]'))
  const wrongArchiveTarget = yield* archivedBuild(vendorArchiveEnvironment)
  assert.equal(wrongArchiveTarget.status, 1, wrongArchiveTarget.stderr)
  // A library's build.silk computes a plan during static evaluation: a module generated from a
  // package file, a C source and a system library, which reach the executable depending on it.
  // Editing the file it reads changes the build; a plan that cannot be read, or whose module
  // would shadow a package file, refuses the build and names build.silk.
  const planned = yield* fs.makeTempDirectoryScoped({ prefix: 'silk-build-plan-' })
  for (const member of ['plib/native', 'app']) yield* fs.makeDirectory(join(planned, member), { recursive: true })
  yield* fs.writeFileString(
    join(planned, 'plib/silk.toml'),
    '[package]\nname = "plib"\nversion = "0.1.0"\nsource = "."\nexports = ["Plib"]\nsilk-version = "0.0.0"\n',
  )
  const planScript = (body: string) =>
    'import silk.build.plan { Library, Plan }\nimport silk.build.source { Source }\nimport silk.core.static_text { StaticText }\nimport silk.build.write_files { WriteFiles }\nimport silk.build.run { Run }\nimport silk.build.step { sourcePath }\n\n'
      + `static fn plan() -> Plan {\n${body}}\n\npub const PLAN: Plan = plan()\n`
  const workingPlan = planScript(
    '  let mut plan = Plan.empty()\n'
      + '  let files = WriteFiles.empty() |> WriteFiles.literal("base.silk", StaticText.concat("pub const BASE: i32 = ", Source.text("base.txt")))\n  plan = Plan.module(plan, "generated_base", WriteFiles.result(&files, "base.silk"))\n'
      + '  plan = Plan.compileC(plan, sourcePath("native/twice.c"))\n'
      + '  plan = Plan.linkLibrary(plan, "m", Library.dynamicSearch())\n'
      + '  return plan\n',
  )
  yield* fs.writeFileString(join(planned, 'plib/build.silk'), workingPlan)
  yield* fs.writeFileString(join(planned, 'plib/base.txt'), '20\n')
  yield* fs.writeFileString(join(planned, 'plib/native/twice.c'), 'int plib_twice(int a) { return a * 2; }\n')
  yield* fs.writeFileString(
    join(planned, 'plib/Plib.silk'),
    'import generated_base\n\nunsafe extern "C" fn plib_twice(a: i32) -> i32\n\npub fn value() -> i32 {\n  return unsafe plib_twice(generated_base.BASE) + 1\n}\n',
  )
  yield* fs.writeFileString(join(planned, 'app/silk.toml'), '[package]\nname = "app"\nversion = "0.1.0"\nsource = "."\nsilk-version = "0.0.0"\n\n[dependencies]\nplib = { path = "../plib" }\n')
  yield* fs.writeFileString(join(planned, 'app/main.silk'), 'import plib.Plib\n\npub fn main() -> i32 {\n  return Plib.value()\n}\n')
  const plannedApp = join(planned, 'app')
  const planRun = Effect.fnUntraced(function* (expected: number) {
    const built = yield* invoke(silk, ['build', '--stdlib', standardLibrary], plannedApp, sourcesEnvironment)
    assert.equal(built.status, 0, built.stderr)
    const ran = yield* invoke(join(plannedApp, `build/${hostTarget}/dev/app`), [], plannedApp, sourcesEnvironment)
    assert.equal(ran.status, expected, ran.stderr)
  })
  yield* planRun(41)
  yield* fs.writeFileString(join(planned, 'plib/base.txt'), '30\n')
  yield* planRun(61)
  for (const [script, rule] of [
    ['pub const OTHER: i32 = 1\n', /plib\/build\.silk: build\.silk computes no plan: it must declare `pub const PLAN: Plan`/],
    ['pub const PLAN: string = "silk-plan 2\\n"\n', /plib\/build\.silk: build\.silk computes no plan: `PLAN` is not a plan/],
    [planScript('  return Plan.module(Plan.empty(), "../escape", sourcePath("base.txt"))\n'), /build\.silk computes no plan/],
    [planScript('  return Plan.module(Plan.empty(), "missing", WriteFiles.result(&WriteFiles.literal(WriteFiles.empty(), "source.silk", Source.text("absent.txt")), "source.silk"))\n'), /error\[SEM0176\] .*cannot embed "absent\.txt"/],
    [planScript('  return Plan.module(Plan.empty(), "Plib", sourcePath("base.txt"))\n'), /source root/],
  ] as const) {
    yield* fs.writeFileString(join(planned, 'plib/build.silk'), script)
    const refusedPlan = yield* invoke(silk, ['build', '--stdlib', standardLibrary], plannedApp, sourcesEnvironment)
    assert.equal(refusedPlan.status, 1, refusedPlan.stderr)
    assert.match(refusedPlan.stderr, rule)
  }
  const suppliedPlan = yield* fs.makeTempDirectoryScoped({ prefix: 'silk-supplied-plan-' })
  for (const name of ['silk.toml', 'main.silk', 'build.silk']) {
    yield* fs.copyFile(join(repository, 'compiler/fixtures/build-plan', name), join(suppliedPlan, name))
  }
  const suppliedSource = join(directory, 'supplied-answer.silk')
  yield* fs.writeFileString(suppliedSource, 'pub const VALUE: i32 = 42\n')
  const suppliedDefinition = (module: string, permitted: boolean, path = suppliedSource) =>
    `manifest = ${JSON.stringify(join(suppliedPlan, 'silk.toml'))}\nstdlib = ${JSON.stringify(standardLibrary)}\n`
      + '[settings]\nmodules = []\n[settings.profile]\noptimization = "none"\ndebug = false\n'
      + '[settings.native]\nsources = []\nlink = []\n[packages.self]\nexcluded = false\n'
      + `parameters = [{name = "input", module = ${JSON.stringify(module)}, supplied-path = ${permitted}, value = {type = "Text", value = ${JSON.stringify(path)}}}]\n`
  const suppliedDefinitionFile = join(suppliedPlan, 'definition.toml')
  const suppliedRequest = join(suppliedPlan, 'request.toml')
  const resolveSupplied = () => invoke(silk, ['resolve', '--definition', suppliedDefinitionFile, '--output', suppliedRequest], suppliedPlan, sourcesEnvironment)
  yield* fs.writeFileString(suppliedDefinitionFile, suppliedDefinition('build.silk', true))
  const grantedPlan = yield* resolveSupplied()
  assert.equal(grantedPlan.status, 0, grantedPlan.stderr)
  const grantedRequest = yield* fs.readFileString(suppliedRequest)
  assert.match(grantedRequest, /\bparameters = \[\]/, 'plan bindings must not leak into source profiles')
  const grantedCompilation = yield* invoke(silk, ['compile', '--request', suppliedRequest], suppliedPlan, sourcesEnvironment)
  assert.equal(grantedCompilation.status, 0, grantedCompilation.stderr)
  const grantedRun = yield* invoke(join(suppliedPlan, 'artifact'), [], suppliedPlan)
  assert.equal(grantedRun.status, 42, grantedRun.stderr)
  yield* fs.writeFileString(suppliedDefinitionFile, suppliedDefinition('build.silk', false))
  const ungrantedPlan = yield* resolveSupplied()
  assert.equal(ungrantedPlan.status, 1, ungrantedPlan.stderr)
  assert.match(ungrantedPlan.stderr, /only read host paths explicitly supplied/)
  yield* fs.writeFileString(suppliedDefinitionFile, suppliedDefinition('main.silk', true))
  const sourceGrant = yield* resolveSupplied()
  assert.equal(sourceGrant.status, 2, sourceGrant.stderr)
  assert.match(sourceGrant.stderr, /supplied host path bound only to a text parameter of build\.silk/)
  const suppliedDirectory = join(suppliedPlan, 'sdk')
  yield* fs.makeDirectory(suppliedDirectory)
  const suppliedMember = join(suppliedDirectory, 'answer.silk')
  yield* fs.copyFile(suppliedSource, suppliedMember)
  const pathPlan = (yield* fs.readFileString(join(suppliedPlan, 'build.silk')))
    .replace('pub param input:', 'import silk.core.static_text { StaticText }\npub param input:')
    .replace('suppliedPath(input)', 'suppliedPath(StaticText.concat(input, "/answer.silk"))')
  yield* fs.writeFileString(join(suppliedPlan, 'build.silk'), pathPlan)
  yield* fs.writeFileString(suppliedDefinitionFile, suppliedDefinition('build.silk', true, suppliedDirectory))
  const directoryGrant = yield* resolveSupplied()
  assert.equal(directoryGrant.status, 0, directoryGrant.stderr)
  yield* fs.remove(suppliedMember)
  yield* fs.symlink(suppliedSource, suppliedMember)
  const escapedGrant = yield* resolveSupplied()
  assert.equal(escapedGrant.status, 1, escapedGrant.stderr)
  assert.match(escapedGrant.stderr, /only read host paths explicitly supplied/)
  // A later workspace member's failed plan restores every previously published request.
  const planWorkspace = join(directory, 'plan-workspace')
  for (const name of ['first', 'second']) {
    yield* fs.makeDirectory(join(planWorkspace, name), { recursive: true })
    yield* fs.writeFileString(join(planWorkspace, name, 'silk.toml'), `[package]\nname = "${name}"\nsource = "."\nsilk-version = "0.0.0"\n`)
    yield* fs.writeFileString(join(planWorkspace, name, 'main.silk'), 'pub param answer: i32 = 42\npub fn main() -> i32 { return answer }\n')
  }
  yield* fs.writeFileString(join(planWorkspace, 'silk.toml'), '[workspace]\nmembers = ["first", "second"]\n')
  const firstPlan = yield* invoke(silk, ['plan', '--stdlib', standardLibrary], planWorkspace)
  assert.equal(firstPlan.status, 0, firstPlan.stderr)
  const planDirectory = join(planWorkspace, 'build/requests')
  const planFiles = (yield* fs.readDirectory(planDirectory)).filter((name) => name.endsWith('.toml') || name === 'plan.json')
  const publications = new Map<string, string>()
  for (const name of planFiles) publications.set(name, yield* fs.readFileString(join(planDirectory, name)))
  yield* fs.writeFileString(join(planWorkspace, 'first/main.silk'), 'pub param answer: i32 = 24\npub fn main() -> i32 { return answer }\n')
  yield* fs.writeFileString(join(planWorkspace, 'second/build.silk'), 'this is not a valid plan\n')
  const failedPlan = yield* invoke(silk, ['plan', '--stdlib', standardLibrary], planWorkspace)
  assert.notEqual(failedPlan.status, 0, failedPlan.stderr)
  for (const [name, contents] of publications) assert.equal(yield* fs.readFileString(join(planDirectory, name)), contents, `failed plan replaced ${name}`)
  // Import discovery, including imports in generated modules, is the only trigger for loading pins.
  const importsRoot = yield* fs.makeTempDirectoryScoped({ prefix: 'silk-import-discovery-' })
  for (const member of ['app', 'library', 'leaf']) yield* fs.makeDirectory(join(importsRoot, member))
  yield* fs.writeFileString(join(importsRoot, 'app/silk.toml'),
    '[package]\nname="imports-app"\nsource="."\nsilk-version = "0.0.0"\n[dependencies]\nlib={path="../library"}\nunused={path="../missing"}\n')
  yield* fs.writeFileString(join(importsRoot, 'app/main.silk'), 'import lib.Value\npub fn main() -> i32 { return Value.VALUE }\n')
  yield* fs.writeFileString(join(importsRoot, 'library/silk.toml'),
    '[package]\nname="imports-library"\nsource="."\nexports=["Value"]\nsilk-version = "0.0.0"\n[dependencies]\nleaf={path="../leaf"}\n'
      + 'unused={git="https://github.com/silk-lang/unreachable-test-dependency.git",rev="1111111111111111111111111111111111111111"}\n')
  yield* fs.writeFileString(join(importsRoot, 'library/Value.silk'), 'import generated\npub const VALUE: i32 = generated.VALUE\n')
  yield* fs.writeFileString(join(importsRoot, 'library/build.silk'), [
    'import silk.build.plan { Plan }', 'import silk.build.write_files { WriteFiles }',
    'static fn plan() -> Plan {',
    '  let files = WriteFiles.empty() |> WriteFiles.literal("value.silk", "import leaf.Value\\npub const VALUE: i32 = Value.VALUE\\n")',
    '  return Plan.module(Plan.empty(), "generated", WriteFiles.result(&files, "value.silk"))',
    '}', 'pub const PLAN: Plan = plan()', '',
  ].join('\n'))
  yield* fs.writeFileString(join(importsRoot, 'leaf/silk.toml'),
    '[package]\nname="imports-leaf"\nsource="."\nexports=["Value"]\nsilk-version = "0.0.0"\n')
  yield* fs.writeFileString(join(importsRoot, 'leaf/Value.silk'), 'pub const VALUE: i32 = 42\n')
  const importsEnvironment = { ...sourcesEnvironment, SILK_OFFLINE: '1' }
  const importsBuilt = yield* invoke(silk, ['build', '--stdlib', standardLibrary], join(importsRoot, 'app'), importsEnvironment)
  assert.equal(importsBuilt.status, 0, importsBuilt.stderr)
  const importsRan = yield* invoke(join(importsRoot, `app/build/${hostTarget}/dev/imports-app`), [], importsRoot)
  assert.equal(importsRan.status, 42, importsRan.stderr)
  const importsDocumented = yield* invoke(silk,
    ['doc', '--stdlib-root', standardLibrary, '--output', join(importsRoot, 'app.docs.json')],
    join(importsRoot, 'app'), importsEnvironment)
  assert.equal(importsDocumented.status, 0, importsDocumented.stdout + importsDocumented.stderr)
  assert.ok(yield* fs.exists(join(importsRoot, 'app.docs.json')), 'documentation uses plans and transitive generated imports')
  const importsRequests = join(importsRoot, 'app/build/requests')
  const importsRequestName = (yield* fs.readDirectory(importsRequests)).find((name) => name.endsWith('.toml'))
  assert.ok(importsRequestName)
  const importsRequest = yield* fs.readFileString(join(importsRequests, importsRequestName))
  assert.ok(importsRequest.includes('imports-leaf') && !importsRequest.includes('unused'), 'only imported pins enter requests')
  // Explicit fetch visits unused pins, even though compiling the selected imports left them alone.
  const fetchAll = yield* invoke(silk, ['fetch'], join(importsRoot, 'app'), importsEnvironment)
  assert.notEqual(fetchAll.status, 0, 'fetch omitted an unused unreachable pin')
  assert.match(fetchAll.stderr, /unused|offline|unreachable/)

  yield* fs.writeFileString(join(importsRoot, 'leaf/silk.toml'),
    (yield* fs.readFileString(join(importsRoot, 'leaf/silk.toml'))) + '[dependencies]\ncycle={path="../app"}\n')
  yield* fs.writeFileString(join(importsRoot, 'leaf/Value.silk'), 'import cycle.main\npub const VALUE: i32 = cycle.VALUE\n')
  const lazyCycle = yield* invoke(silk, ['build', '--stdlib', standardLibrary], join(importsRoot, 'app'), importsEnvironment)
  assert.equal(lazyCycle.status, 2, lazyCycle.stderr)
  assert.match(lazyCycle.stderr, /form a cycle/)
  // A plan's tool step runs a program of the package that writes declared outputs, and a module can
  // be served from one. A dependency's steps run only when the root grants tools on its dependency entry. On
  // Linux 6.7 or newer the step runs under Landlock, which refuses writes outside its output
  // directory, reads outside its inputs and the system, and TCP. An unchanged rerun does not run
  // it; a host without a sandbox always refuses it.
  const sandboxProbe = yield* invoke(silk, ['sandbox-exec', '--read', '/usr', '--read', '/bin',
    '--read', '/lib', '--read', '/lib64', '--', '/bin/true'], directory)
  const landlockNet = sandboxProbe.status === 0
  const sandboxRoot = yield* fs.makeTempDirectoryScoped({ prefix: 'silk-graph-sandbox-' })
  const sandboxProgram = join(directory, 'graph-sandbox-test')
  const sandboxBuilt = yield* invoke(silk, ['build', join(repository, 'compiler/fixtures/build-graph/sandbox.silk'),
    '-o', sandboxProgram, '--stdlib', standardLibrary, '--clang', clang], directory, process.env, 120_000)
  assert.equal(sandboxBuilt.status, 0, sandboxBuilt.stderr)
  const sandboxRan = yield* invoke(sandboxProgram, [], sandboxRoot, { ...process.env, SILK_COMPILER: silk })
  if (landlockNet) assert.equal(sandboxRan.status, 0, sandboxRan.stderr)
  else {
    assert.notEqual(sandboxRan.status, 0, 'confinement must fail closed on a host without a sandbox')
    assert.equal(yield* fs.exists(join(sandboxRoot, 'forbidden')), false)
  }
  const tooled = yield* fs.makeTempDirectoryScoped({ prefix: 'silk-build-tool-' })
  for (const member of ['tlib/tools', 'app']) yield* fs.makeDirectory(join(tooled, member), { recursive: true })
  yield* fs.writeFileString(
    join(tooled, 'tlib/silk.toml'),
    '[package]\nname = "tlib"\nversion = "0.1.0"\nsource = "."\nexports = ["Tlib"]\nsilk-version = "0.0.0"\n',
  )
  yield* fs.writeFileString(
    join(tooled, 'tlib/build.silk'),
    planScript(
      '  let generator = Run.command("tools/gen.sh")\n'
        + '    |> Run.input(sourcePath("base.txt"))\n'
        + '    |> Run.output("generated.silk")\n'
        + '  return Plan.module(Plan.empty(), "generated_base", Run.result(&generator, "generated.silk"))\n',
    ),
  )
  const toolScript = (extra: string) =>
    `#!/bin/sh\n${extra}printf 'pub const BASE: i32 = %s\\n' "$(cat "$1")" > "$2"\n`
  const writeTool = (extra: string) =>
    fs.writeFileString(join(tooled, 'tlib/tools/gen.sh'), toolScript(extra)).pipe(Effect.andThen(fs.chmod(join(tooled, 'tlib/tools/gen.sh'), 0o755)))
  yield* writeTool('')
  yield* fs.writeFileString(join(tooled, 'tlib/base.txt'), '20')
  yield* fs.writeFileString(join(tooled, 'tlib/Tlib.silk'), 'import generated_base\n\npub fn value() -> i32 {\n  return generated_base.BASE + 1\n}\n')
  const toolApp = join(tooled, 'app')
  const toolManifest = (authorized: boolean, extra = '') =>
    `[package]\nname = "app"\nversion = "0.1.0"\nsource = "."\nsilk-version = "0.0.0"\n\n[dependencies]\ntlib = { path = "../tlib", tools = ${authorized} }\n${extra}`
  yield* fs.writeFileString(join(toolApp, 'silk.toml'), toolManifest(false))
  yield* fs.writeFileString(join(toolApp, 'main.silk'), 'import tlib.Tlib\n\npub fn main() -> i32 {\n  return Tlib.value()\n}\n')
  const stepBuild = (environment: Record<string, string> = {}) =>
    invoke(silk, ['build', '--stdlib', standardLibrary], toolApp, { ...sourcesEnvironment, SILK_CACHE_MODE: 'workspace', ...environment })
  const unlisted = yield* stepBuild()
  assert.equal(unlisted.status, 1, unlisted.stderr)
  assert.match(unlisted.stderr, /tlib\/build\.silk: build\.silk computes no plan: this dependency runs a package tool without permission; add `tools = true`/)
  yield* fs.writeFileString(join(toolApp, 'silk.toml'), toolManifest(true))
  const generatedStamp = Effect.fnUntraced(function* () {
    const cache = join(toolApp, 'build/steps')
    const entries = (yield* fs.readDirectory(cache)).filter((name) => /^[0-9a-f]{64}$/.test(name)).sort()
    const outputs: string[] = []
    for (const entry of entries) {
      const file = join(cache, entry, 'generated.silk')
      if (yield* fs.exists(file)) outputs.push(`${entry}:${yield* fs.readFileString(file)}`)
    }
    return outputs
  })
  const toolRun = Effect.fnUntraced(function* (expected: number, environment: Record<string, string> = {}) {
    const built = yield* stepBuild(environment)
    assert.equal(built.status, 0, built.stderr)
    const ran = yield* invoke(join(toolApp, `build/${hostTarget}/dev/app`), [], toolApp, sourcesEnvironment)
    assert.equal(ran.status, expected, ran.stderr)
    return built.stderr
  })
  if (landlockNet) {
    yield* toolRun(21)
    const firstGenerated = yield* generatedStamp()
    yield* toolRun(21)
    assert.deepEqual(yield* generatedStamp(), firstGenerated, 'an unchanged rerun ran the tool again')
    yield* fs.writeFileString(join(tooled, 'tlib/base.txt'), '30')
    yield* toolRun(31)
    assert.notDeepEqual(yield* generatedStamp(), firstGenerated, 'an edited input did not run the tool again')
    for (const [extra, rule] of [
      ['echo pwned > "$(dirname "$1")/pwned" || exit 3\n', /build process failed with status 3:.*pwned: Permission denied/],
      ['cat "$(dirname "$1")/silk.toml" > /dev/null || exit 4\n', /build process failed with status 4/],
      ['python3 -I -c "import socket; socket.create_connection((\'127.0.0.1\', 9), timeout=3)" 2>&1 | grep -q PermissionError && exit 5\n', /build process failed with status 5/],
    ] as const) {
      yield* writeTool(extra)
      const escapedTool = yield* stepBuild()
      assert.equal(escapedTool.status, 1, escapedTool.stderr)
      assert.match(escapedTool.stderr, rule)
    }
    assert.equal(existsSync(join(tooled, 'tlib/pwned')), false, 'a sandboxed tool wrote outside its output directory')
    yield* writeTool('exit 0\n')
    const silent = yield* stepBuild()
    assert.equal(silent.status, 1, silent.stderr)
    assert.match(silent.stderr, /did not write its declared output generated\.silk/)
    yield* writeTool('')
  }
  const unsandboxedHost = yield* stepBuild({ SILK_NO_TOOL_SANDBOX: '1' })
  assert.equal(unsandboxedHost.status, 1, unsandboxedHost.stderr)
  assert.match(unsandboxedHost.stderr, /package tools require a supported operating-system sandbox/)
  yield* fs.writeFileString(join(toolApp, 'silk.toml'), toolManifest(true, '\n[build]\nunsandboxed-tools = true\n'))
  const deniedEscape = yield* stepBuild({ SILK_NO_TOOL_SANDBOX: '1' })
  assert.notEqual(deniedEscape.status, 0, 'a manifest must never disable build-tool confinement')
  yield* fs.writeFileString(join(toolApp, 'silk.toml'), toolManifest(true))
  const allowedEscape = yield* invoke(silk, ['build', '--stdlib', standardLibrary, '--unsandboxed-tools'], toolApp,
    { ...sourcesEnvironment, SILK_NO_TOOL_SANDBOX: '1' })
  assert.equal(allowedEscape.status, 0, allowedEscape.stderr)
  const confinedAgain = yield* stepBuild({ SILK_NO_TOOL_SANDBOX: '1' })
  assert.equal(confinedAgain.status, 1, confinedAgain.stderr)
  yield* fs.writeFileString(join(toolApp, 'silk.toml'), toolManifest(false))
  const unauthorizedEscape = yield* invoke(silk, ['build', '--stdlib', standardLibrary, '--unsandboxed-tools'], toolApp,
    { ...sourcesEnvironment, SILK_NO_TOOL_SANDBOX: '1' })
  assert.equal(unauthorizedEscape.status, 1, unauthorizedEscape.stderr)
  assert.match(unauthorizedEscape.stderr, /this dependency runs a package tool without permission; add `tools = true`/)
  // A plan's function-order input places the functions it lists first in the executable's code, in its
  // order, and a change to the file alone links again. A path outside the package is refused.
  const ordered = yield* fs.makeTempDirectoryScoped({ prefix: 'silk-ordered-' })
  yield* fs.writeFileString(join(ordered, 'silk.toml'),
    '[package]\nname = "ordered"\nversion = "0.1.0"\nsource = "."\nsilk-version = "0.0.0"\n')
  yield* fs.writeFileString(
    join(ordered, 'main.silk'),
    'fn twice(value: i32) -> i32 {\n  return value * 2\n}\n\npub fn main() -> i32 {\n  return twice(0)\n}\n',
  )
  yield* writePlan(ordered, '  plan = Plan.functionOrder(plan, sourcePath("/tmp/order.txt"))')
  const escapedOrder = yield* invoke(silk, ['build', '--cache-mode', 'workspace', '--stdlib', standardLibrary], ordered, { ...process.env, SILK_CLANG: clang })
  assert.equal(escapedOrder.status, 1, escapedOrder.stderr)
  assert.match(escapedOrder.stderr, /build\.silk computes no plan:/)
  // The linked executable's Silk functions by the name its symbol table gives them, with their
  // addresses: a declaration as an order file lists it (`ElfNames`), or a runtime `silk_` symbol.
  const functionAddresses = Effect.fnUntraced(function* (executable: string) {
    const listed = yield* invoke(join(dirname(clang), 'llvm-nm'), ['--defined-only', executable], ordered)
    assert.equal(listed.status, 0, listed.stderr)
    const functions: Array<[string, bigint]> = []
    for (const line of listed.stdout.split('\n')) {
      const symbol = /^([0-9a-f]+) [tT] _?(\S+)$/.exec(line)
      if (symbol && (symbol[2].includes('::') || symbol[2].startsWith('silk_'))) functions.push([symbol[2], BigInt(`0x${symbol[1]}`)])
    }
    return functions
  })
  for (const profile of [[], ['--release']]) {
    const executable = join(ordered, `build/${hostTarget}/${profile.length === 0 ? 'dev' : 'release'}/ordered`)
    const orderedBuild = Effect.fnUntraced(function* () {
      const built = yield* invoke(silk, ['build', '--cache-mode', 'workspace', '--stdlib', standardLibrary, ...profile], ordered, { ...process.env, SILK_CLANG: clang })
      assert.equal(built.status, 0, built.stderr)
      return yield* functionAddresses(executable)
    })
    yield* writePlan(ordered, '')
    const unordered = [...(yield* orderedBuild())].sort((left, right) => (left[1] < right[1] ? -1 : 1))
    // The symbol map's rows, and its declarations as the symbol table names them: without the
    // package's version.
    const symbolMap = (yield* fs.readFileString(`${executable}.symbols`)).split('\n').map((line) => line.split('\t'))
    const named = (declaration: string) => declaration.replace(/^([^@:]*)@[^:]*:/, '$1:')
    const symbolsOf = (name: string) => symbolMap.filter((row) => row.length === 3 && named(row[2]) === name).map((row) => row[0])
    // A function the symbol table names once and the map gives one symbol, so its symbol orders it alone.
    const single = unordered.filter(([name]) =>
      unordered.filter(([other]) => other === name).length === 1 && symbolsOf(name).length === 1)
    assert.ok(single.length > 2, `${profile}: too few Silk functions to order`)
    const placedFirst = (functions: Array<[string, bigint]>, first: string, second: string) => {
      const firstAddress = functions.find(([name]) => name === first)?.[1] ?? 0n
      const secondAddress = functions.find(([name]) => name === second)?.[1] ?? 0n
      assert.ok(firstAddress < secondAddress, `${profile}: ${first} is not placed before ${second}`)
      for (const [name, address] of functions) {
        if (name !== first && name !== second) assert.ok(secondAddress < address, `${profile}: ${name} is placed before the listed functions`)
      }
    }
    // The two such functions linked last, listed in reverse by symbol.
    const last = single[single.length - 1][0]
    const beforeLast = single[single.length - 2][0]
    yield* fs.writeFileString(join(ordered, 'order.txt'), `# startup\n\n  ${symbolsOf(last)[0]}  \n${symbolsOf(beforeLast)[0]}\n`)
    yield* writePlan(ordered, '  plan = Plan.functionOrder(plan, sourcePath("order.txt"))')
    placedFirst(yield* orderedBuild(), last, beforeLast)
    yield* fs.writeFileString(join(ordered, 'order.txt'), `${symbolsOf(beforeLast)[0]}\n${symbolsOf(last)[0]}\n`)
    placedFirst(yield* orderedBuild(), beforeLast, last)
    // A declaration as the symbol table names it orders every symbol of that declaration; an entry
    // that names nothing this build emits is reported as a note. Runtime entries such as
    // `silk_gnu_initialize` keep their symbol and have no declaration.
    const latest = [...unordered].reverse().find(([name]) => name.includes('::'))
    assert.ok(latest !== undefined, `${profile}: no linked function is named by its declaration`)
    const declaration = latest[0]
    yield* fs.writeFileString(join(ordered, 'order.txt'), `${declaration}\nsilk_00000000000000000000000000000000\n`)
    const byDeclaration = yield* invoke(silk, ['build', '--cache-mode', 'workspace', '--stdlib', standardLibrary, ...profile], ordered, { ...process.env, SILK_CLANG: clang })
    assert.equal(byDeclaration.status, 0, byDeclaration.stderr)
    assert.match(byDeclaration.stderr, /silk: note: 1 of 2 entries in .*order\.txt name no function of this build/)
    const declaredAddresses = yield* functionAddresses(executable)
    let latestDeclared = 0n
    for (const [name, address] of declaredAddresses) if (name === declaration && address > latestDeclared) latestDeclared = address
    for (const [name, address] of declaredAddresses) {
      if (name !== declaration) assert.ok(latestDeclared < address, `${profile}: ${name} is placed before ${declaration}`)
    }
  }
  // Each profile keeps its own cache file, and a file per profile names it, so the next build in
  // either profile prefetches its own file rather than none.
  const orderedCache = compilerCache(join(ordered, 'build/cache/ordered'))
  const orderedEntries = yield* fs.readDirectory(orderedCache)
  const profileImages = orderedEntries.filter((name) => /^semantic-[0-9a-f]{32}$/.test(name)).sort()
  assert.equal(profileImages.length, 2, `expected a cache file per profile, found ${profileImages.join(', ')}`)
  const choices = orderedEntries.filter((name) => /^profile-[0-9a-f]{32}$/.test(name))
  assert.equal(choices.length, 2, `expected a profile record per profile, found ${choices.join(', ')}`)
  const chosen: Array<string> = []
  for (const choice of choices) chosen.push(yield* fs.readFileString(join(orderedCache, choice)))
  assert.deepEqual(chosen.sort(), profileImages, 'each profile record names its own cache file')
  for (const selection of [['--root', 'main.silk'], ['--file', 'src/util/check.txt']]) {
    const refusedTests = yield* invoke(
      silk,
      ['test', '--stdlib', standardLibrary, ...selection],
      join(directory, 'tested'),
      { ...process.env, SILK_CLANG: sentinel },
    )
    assert.equal(refusedTests.status, 2, `test accepted ${selection.join(' ')}`)
  }
  assert.equal(yield* fs.exists(marker), false)
  const repeated = yield* invoke(silk, ['init', 'greeting', '-t', 'minimal'], directory)
  assert.equal(repeated.status, 2, 'init must refuse an existing manifest')
  // A project `build` names its manifest instead of discovering one, and `--release` selects the
  // release output directory; `run` refuses a foreign target before building anything.
  const manifest = join('greeting', 'silk.toml')
  const released = yield* invoke(
    silk,
    [
      'build',
      '--manifest-path',
      manifest,
      '--release',
      '--target',
      'host',
      '--stdlib',
      standardLibrary,
    ],
    directory,
    { ...process.env, SILK_CLANG: clang },
  )
  assert.equal(released.status, 0, released.stderr)
  // Each compilation names its artifact relative to the working directory, not the project, the
  // base tasks file's build too; standard output stays empty.
  assert.equal(released.stdout, '')
  assert.match(released.stderr, new RegExp(`^Compiling greeting \\(${hostTarget}, release\\)\n`, 'm'))
  assert.match(released.stderr, /^  codegen   [1-9][0-9,]* functions/m)
  assert.match(
    released.stderr,
    new RegExp(`^Finished greeting/build/${hostTarget}/release/greeting in [0-9.ms ]+s\n$`, 'm'),
  )
  assert.equal(
    yield* fs.exists(join(directory, 'greeting/build', hostTarget, 'release/greeting')),
    true,
  )
  const foreignRun = yield* invoke(
    silk,
    ['run', '--manifest-path', manifest, '--target', foreign, '--stdlib', standardLibrary],
    directory,
    { ...process.env, SILK_CLANG: clang },
  )
  // The tasks program may build first, with the real Clang; the program itself is not built.
  assert.equal(foreignRun.status, 2, 'run must refuse a foreign target')
  assert.equal(yield* fs.exists(join(directory, 'greeting/build', foreign, 'dev/greeting')), false)
  // A multi-threaded wasm32 request links one shared memory the host imports, with the request's
  // maximum, and runs its native threads as Workers under the stdlib's Node runner.
  const threads = join(directory, 'threads')
  yield* fs.makeDirectory(threads, { recursive: true })
  yield* fs.writeFileString(
    join(threads, 'silk.toml'),
    '[package]\nname = "threads"\nversion = "0.0.0"\nsilk-version = "0.0.0"\nsource = "."\n',
  )
  yield* fs.writeFileString(
    join(threads, 'main.silk'),
    [
      'import silk.mem.allocator { Allocator, OutOfMemoryError }',
      'import silk.mem.box { Box }',
      'import silk.core.effect { Effect }',
      'import silk.concurrency.thread_native { NativeThread, SpawnError }',
      'effect fn program() -> i32 ! OutOfMemoryError | SpawnError {',
      '  let mut allocator = Allocator.systemAllocatorProvider()',
      '  let owned = run Box<i32>.make(20) |> Effect.provideMut<Allocator>(&mut allocator)',
      '  let first = run NativeThread.spawn(|| -> i32 { return (move owned).into() + 1 })',
      '    |> Effect.provideMut<Allocator>(&mut allocator)',
      '  let second = run NativeThread.spawn(|| -> i32 { return 21 })',
      '    |> Effect.provideMut<Allocator>(&mut allocator)',
      '  return first.join() + second.join()',
      '}',
      'effect fn recover(error: OutOfMemoryError | SpawnError) -> i32 { return -2 }',
      'pub fn main() -> i32 { return run Effect.catchAll(program(), recover) }',
      '',
    ].join('\n'),
  )
  const threaded = yield* compileSettings(threads, 'threads', '[settings.profile]\ntarget = "wasm32-unknown-unknown"\nthreading = "multi"\nmax-memory = 268435456\n')

  assert.equal(threaded.status, 0, threaded.stderr)
  // A Clang older than 22 misreads the bitcode Silk writes, so it is refused.
  const eighteen = join(directory, 'clang-18')
  yield* fs.writeFileString(
    eighteen,
    `#!/bin/sh\nif [ "$1" = --version ]; then echo 'Ubuntu clang version 18.1.3 (1ubuntu1)'; exit 0; fi\nexec ${quote(clang)} "$@"\n`,
  )
  yield* fs.chmod(eighteen, 0o755)
  const tooOld = yield* compileSettings(threads, 'old-clang', '[settings.profile]\ntarget = "wasm32-unknown-unknown"\nthreading = "multi"\nmax-memory = 268435456\n', { ...process.env, SILK_CLANG: eighteen })

  assert.equal(tooOld.status, 2, tooOld.stderr)
  assert.match(
    tooOld.stderr,
    /^silk: Silk builds need Clang 22 or newer, but \S+clang-18 \(from SILK_CLANG\) is Clang 18; set SILK_CLANG or pass --clang the path of a newer Clang$/m,
  )
  // A --clang wrapper that runs $SILK_CLANG sees it, so its version probe answers with that Clang
  // (#3150).
  const wrapper = join(directory, 'clang-wrapper')
  yield* fs.writeFileString(wrapper, '#!/bin/sh\nexec "$SILK_CLANG" "$@"\n')
  yield* fs.chmod(wrapper, 0o755)
  const wrapped = yield* invoke(
    silk,
    ['build', '--manifest-path', manifest, '--stdlib', standardLibrary, '--clang', wrapper],
    directory,
    { ...process.env, SILK_CLANG: eighteen },
  )
  assert.equal(wrapped.status, 2, wrapped.stderr)
  assert.match(
    wrapped.stderr,
    /^silk: Silk builds need Clang 22 or newer, but \S+clang-wrapper \(from --clang\) is Clang 18; set SILK_CLANG or pass --clang the path of a newer Clang$/m,
  )
  // Clang 22 miscompiles AVX-512 mask code (llvm/llvm-project#198220), so a request with avx512vl
  // and avx512dq needs Clang 23.
  const twentyTwo = join(directory, 'clang-22')
  yield* fs.writeFileString(
    twentyTwo,
    `#!/bin/sh\nif [ "$1" = --version ]; then echo 'clang version 22.1.8'; exit 0; fi\nexec ${quote(clang)} "$@"\n`,
  )
  yield* fs.chmod(twentyTwo, 0o755)
  const masks = join(directory, 'masks')
  yield* fs.makeDirectory(masks, { recursive: true })
  yield* fs.writeFileString(
    join(masks, 'silk.toml'),
    '[package]\nname = "masks"\nversion = "0.0.0"\nsilk-version = "0.0.0"\nsource = "."\n',
  )
  yield* fs.writeFileString(join(masks, 'main.silk'), 'pub fn main() -> i32 { return 0 }\n')
  const maskRefused = yield* compileSettings(masks, 'avx', '[settings.profile]\ntarget = "x86_64-unknown-linux-gnu"\ncpu-features = ["avx512vl", "avx512dq"]\n', { ...process.env, SILK_CLANG: twentyTwo })

  assert.equal(maskRefused.status, 2, maskRefused.stderr)
  assert.match(
    maskRefused.stderr,
    /^silk: builds with avx512vl and avx512dq or avx512bw need Clang 23 or newer, but \S+clang-22 \(from SILK_CLANG\) is Clang 22; set SILK_CLANG or pass --clang the path of a newer Clang$/m,
  )
  const threadedPath = compilationPath(threads, 'threads')
  const threadedModule = new WebAssembly.Module(yield* fs.readFile(threadedPath))
  assert.deepEqual(
    WebAssembly.Module.imports(threadedModule)
      .map((entry) => `${entry.module}.${entry.name}`)
      .sort(),
    ['env.memory', 'wasi.thread-spawn'],
  )
  const threadedRun = yield* invoke(
    process.execPath,
    [join(standardLibrary, 'host/wasm-runner.mjs'), threadedPath],
    directory,
    process.env,
  )
  assert.equal(threadedRun.status, 42, threadedRun.stderr)
  // The direct backend links the same shared memory itself, and its threads run the same.
  const direct = yield* compileSettings(threads, 'direct', '[settings.profile]\ntarget = "wasm32-unknown-unknown"\nthreading = "multi"\nmax-memory = 268435456\nbackend = "direct"\n', { ...process.env, SILK_CLANG: '/nonexistent' })

  assert.equal(direct.status, 0, direct.stderr)
  // Each backend keeps its own output directory.
  const directPath = compilationPath(threads, 'direct')
  const directModule = new WebAssembly.Module(yield* fs.readFile(directPath))
  assert.deepEqual(
    WebAssembly.Module.imports(directModule)
      .map((entry) => `${entry.module}.${entry.name}`)
      .sort(),
    ['env.memory', 'wasi.thread-spawn'],
  )
  const directRun = yield* invoke(
    process.execPath,
    [join(standardLibrary, 'host/wasm-runner.mjs'), directPath],
    directory,
    process.env,
  )
  assert.equal(directRun.status, 42, directRun.stderr)
  // The direct backend supports WebAssembly and Linux x86-64 only, and refuses other native targets.
  const directUnsupported = yield* invoke(
    silk,
    [
      'build',
      '--manifest-path',
      join('threads', 'silk.toml'),
      '--target',
      'aarch64-unknown-linux-gnu',
      '--backend',
      'direct',
      '--stdlib',
      standardLibrary,
    ],
    directory,
    process.env,
  )
  assert.equal(directUnsupported.status, 1, directUnsupported.stderr)
  assert.match(
    directUnsupported.stderr,
    /^silk: invalid compilation settings: UnsupportedCombination: backend = "direct" builds WebAssembly and x86_64-unknown-linux-gnu targets only; choose one of those targets or backend = "llvm"$/m,
  )
  if (process.platform === 'linux' && process.arch === 'x64') {
    const directHost = yield* invoke(
      silk,
      ['build', '--manifest-path', join('threads', 'silk.toml'), '--backend', 'direct', '--stdlib', standardLibrary],
      directory,
      { ...process.env, SILK_CLANG: '/nonexistent' },
    )
    assert.equal(directHost.status, 0, directHost.stderr)
    const directHostBin = join(threads, 'build', 'x86_64-unknown-linux-gnu', 'dev', 'threads')
    const directHostRun = yield* invoke(directHostBin, [], directory, process.env)
    assert.equal(directHostRun.status, 42, directHostRun.stderr)
  }
  // Freed memory is reused: 100 threads with 1 MiB stacks and repeated list growth fit in 64 MiB.
  const churn = join(directory, 'churn')
  yield* fs.makeDirectory(churn, { recursive: true })
  yield* fs.writeFileString(
    join(churn, 'silk.toml'),
    '[package]\nname = "churn"\nversion = "0.0.0"\nsilk-version = "0.0.0"\nsource = "."\n',
  )
  yield* fs.writeFileString(
    join(churn, 'main.silk'),
    [
      'import silk.mem.allocator { Allocator, OutOfMemoryError }',
      'import silk.core.effect { Effect }',
      'import silk.collections.list { List }',
      'import silk.concurrency.thread_native { NativeThread, SpawnError }',
      'effect fn fill(count: i32) -> i32 ! OutOfMemoryError ? &mut Allocator {',
      '  let mut values = List<i32>.make()',
      '  let mut at: i32 = 0',
      '  while at < count {',
      '    run List<i32>.append(&mut values, at)',
      '    at = at + 1',
      '  }',
      '  return at',
      '}',
      'effect fn refused(error: OutOfMemoryError) -> i32 { return 0 }',
      'fn work() -> i32 {',
      '  let mut local = Allocator.systemAllocatorProvider()',
      '  return run Effect.catchAll(fill(1000) |> Effect.provideMut<Allocator>(&mut local), refused)',
      '}',
      'effect fn program() -> i32 ! OutOfMemoryError | SpawnError {',
      '  let mut allocator = Allocator.systemAllocatorProvider()',
      '  let mut round: i32 = 0',
      '  while round < 100 {',
      '    let filled = run fill(10000) |> Effect.provideMut<Allocator>(&mut allocator)',
      '    if filled != 10000 { return 1 }',
      '    let worker = run NativeThread.spawn(|| -> i32 { return work() })',
      '      |> Effect.provideMut<Allocator>(&mut allocator)',
      '    if worker.join() != 1000 { return 2 }',
      '    round = round + 1',
      '  }',
      '  return 42',
      '}',
      'effect fn recover(error: OutOfMemoryError | SpawnError) -> i32 { return 3 }',
      'pub fn main() -> i32 { return run Effect.catchAll(program(), recover) }',
      '',
    ].join('\n'),
  )
  const churned = yield* compileSettings(churn, 'churn', '[settings.profile]\ntarget = "wasm32-unknown-unknown"\nthreading = "multi"\nmax-memory = 67108864\n')

  assert.equal(churned.status, 0, churned.stderr)
  const churnRun = yield* invoke(
    process.execPath,
    [
      join(standardLibrary, 'host/wasm-runner.mjs'),
      compilationPath(churn, 'churn'),
    ],
    directory,
    process.env,
  )
  assert.equal(churnRun.status, 42, churnRun.stderr)
  // Arena allocations are adopted storage with their own reclaim function, which wasm32 places at
  // table index 1: dropping two of them must reach that function, not `free` the chunk twice.
  const arena = join(directory, 'arena')
  yield* fs.makeDirectory(arena, { recursive: true })
  yield* fs.writeFileString(
    join(arena, 'silk.toml'),
    '[package]\nname = "arena"\nversion = "0.0.0"\nsilk-version = "0.0.0"\nsource = "."\n',
  )
  yield* fs.writeFileString(
    join(arena, 'main.silk'),
    [
      'import silk.mem.allocator { Allocator, OutOfMemoryError }',
      'import silk.mem.arena { Arena }',
      'import silk.mem.box { Box }',
      'import silk.core.effect { Effect }',
      'effect fn program() -> i32 ! OutOfMemoryError {',
      '  let mut arena = Arena.make(Allocator.systemAllocatorProvider())',
      '  let first = run Box<i32>.make(40) |> Effect.provideMut<Allocator>(&mut arena)',
      '  let second = run Box<i32>.make(2) |> Effect.provideMut<Allocator>(&mut arena)',
      '  let sum = Box<i32>.get(&first)[0] + Box<i32>.get(&second)[0]',
      '  drop first',
      '  drop second',
      '  drop arena',
      '  return sum',
      '}',
      'effect fn recover(error: OutOfMemoryError) -> i32 { return 3 }',
      'pub fn main() -> i32 { return run Effect.catchAll(program(), recover) }',
      '',
    ].join('\n'),
  )
  const arenaBuild = yield* compileSettings(arena, 'arena', '[settings.profile]\ntarget = "wasm32-unknown-unknown"\n')

  assert.equal(arenaBuild.status, 0, arenaBuild.stderr)
  const arenaRun = yield* invoke(
    process.execPath,
    [
      join(standardLibrary, 'host/wasm-runner.mjs'),
      compilationPath(arena, 'arena'),
    ],
    directory,
    process.env,
  )
  assert.equal(arenaRun.status, 42, arenaRun.stderr)
  // The same program in a 64-bit memory, through LLVM and through the direct backend without
  // Clang, runs the same.
  yield* fs.writeFileString(
    join(arena, 'silk.toml'),
    '[package]\nname = "arena"\nversion = "0.0.0"\nsilk-version = "0.0.0"\nsource = "."\n',
  )
  for (const backend of ['llvm', 'direct']) {
    const wideBuild = yield* compileSettings(arena, `wide-${backend}`,
      `[settings.profile]\ntarget = "wasm64-unknown-unknown"\nbackend = "${backend}"\n`,
      { ...process.env, SILK_CLANG: backend === 'llvm' ? clang : '/nonexistent' })
    assert.equal(wideBuild.status, 0, wideBuild.stderr)
    const wideRun = yield* invoke(
      process.execPath,
      [join(standardLibrary, 'host/wasm-runner.mjs'), compilationPath(arena, `wide-${backend}`)],
      directory,
      process.env,
    )
    assert.equal(wideRun.status, 42, `${backend}: ${wideRun.stderr}`)
  }
  // A request's CPU features, large code model and static link reach Clang.
  const argumentLog = join(directory, 'clang-arguments')
  const recorder = join(directory, 'clang-recorder')
  yield* fs.writeFileString(
    recorder,
    `#!/bin/sh\nprintf '%s\\n' "$@" >> ${quote(argumentLog)}\nexec ${quote(clang)} "$@"\n`,
  )
  yield* fs.chmod(recorder, 0o755)
  const x86 = hostTarget.startsWith('x86_64-')
  const tuned = join(directory, 'tuned')
  yield* fs.makeDirectory(join(tuned, 'src'), { recursive: true })
  // The request's AVX passes an exported 256-bit vector in one register, which the default
  // compilation refuses at `silk check` (SEM0244).
  const tunedMain = 'pub fn main() -> i32 {\n  return 0\n}\n'
  const wideExport = x86
    ? 'export "C" fn silk_tuned_wide(values: simd<f32, 8>) -> simd<f32, 8> { return values }\n\n'
    : ''
  yield* fs.writeFileString(join(tuned, 'src/main.silk'), `${wideExport}${tunedMain}`)
  const tunedHeader = '[package]\nname = "tuned"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n'
  yield* fs.writeFileString(join(tuned, 'silk.toml'), tunedHeader)
  const tunedBuild = yield* compileSettings(tuned, 'tuned',
    `[settings.profile]\ntarget = "${hostTarget}"\ncpu-features = ["${x86 ? 'avx2' : 'crc'}"]\n${
      x86 ? 'code-model = "large"\n' : ''
    }${process.platform === 'darwin' ? '' : 'link = "static"\n'}`,
    { ...process.env, SILK_CLANG: recorder })
  assert.equal(tunedBuild.status, 0, tunedBuild.stderr)
  const recorded = (yield* fs.readFileString(argumentLog)).split('\n')
  assert.ok(recorded.includes(x86 ? '+avx2' : '+crc'), recorded.join(' '))
  assert.equal(recorded.includes('-mcmodel=large'), x86, recorded.join(' '))
  assert.equal(recorded.includes('-static'), process.platform !== 'darwin', recorded.join(' '))
  // A Linux executable's default relocation is static, so it links without PIE.
  assert.equal(recorded.includes('-no-pie'), process.platform === 'linux', recorded.join(' '))
  const tunedRun = yield* invoke(
    compilationPath(tuned, 'tuned'),
    [],
    tuned,
  )
  assert.equal(tunedRun.status, 0, tunedRun.stderr)
  if (x86) {
    const untuned = yield* invoke(silk, ['check', '--stdlib', standardLibrary], tuned)
    assert.equal(untuned.status, 1, untuned.stderr)
    assert.match(
      untuned.stderr,
      /main\.silk:1:39: error\[SEM0244\] simd<f32, 8> crosses the C boundary in one vector register, which needs the CPU feature `avx`/,
    )
  }
  yield* fs.writeFileString(join(tuned, 'src/main.silk'), tunedMain)
  if (process.platform === 'linux') {
    // A dynamically linked Linux executable loads at a fixed address by default, and as a PIE when
    // its request sets `relocation = "pic"`.
    const relocations = [
      ['fixed', '', true],
      ['movable', 'relocation = "pic"\n', false],
    ] as const
    for (const [name, field, fixed] of relocations) {
      yield* fs.writeFileString(argumentLog, '')
      const relocated = yield* compileSettings(tuned, name,
        `[settings.profile]\ntarget = "${hostTarget}"\n${field}`,
        { ...process.env, SILK_CLANG: recorder })
      assert.equal(relocated.status, 0, relocated.stderr)
      const relocatedArguments = (yield* fs.readFileString(argumentLog)).split('\n')
      assert.equal(relocatedArguments.includes('-fno-pic'), fixed, relocatedArguments.join(' '))
      assert.equal(relocatedArguments.includes('-no-pie'), fixed, relocatedArguments.join(' '))
      assert.ok(!relocatedArguments.includes('-static'), relocatedArguments.join(' '))
      const relocatedPath = compilationPath(tuned, name)
      // ELF e_type 2 is an executable loaded at a fixed address; a PIE is 3.
      assert.equal((yield* fs.readFile(relocatedPath))[16], fixed ? 2 : 3)
      const relocatedRun = yield* invoke(relocatedPath, [], tuned)
      assert.equal(relocatedRun.status, 0, relocatedRun.stderr)
    }
  }
  // Unsupported settings and unknown fields are rejected before the backend runs.
  for (const field of ['sanitizers = ["address"]', 'unwind = "native"', 'opt = "speed"']) {
    const refused = yield* compileSettings(tuned, 'refused', `[settings.profile]\n${field}\n`,
      { ...process.env, SILK_CLANG: sentinel })
    assert.notEqual(refused.status, 0, `${field} must be refused`)
  }
  yield* fs.writeFileString(join(tuned, 'silk.toml'), `${tunedHeader}\n[packge]\nname = "x"\n`)
  const misspelled = yield* invoke(silk, ['check', '--stdlib', standardLibrary], tuned)
  assert.equal(misspelled.status, 2, misspelled.stderr)
  assert.match(misspelled.stderr, /Invalid Silk project manifest .*silk\.toml:6: /)
  // Runtime-name resolution is semantic even though the composition's shape is schema-owned.
  yield* fs.writeFileString(
    join(tuned, 'silk.toml'),
    `${tunedHeader}[unstable]\ncomposition = { runtimes = [{ name = "start", module = "silk/platform/native/start_sync" }], defaults = ["main"] }\n`,
  )
  const unresolvedRuntime = yield* invoke(silk, ['check', '--stdlib', standardLibrary], tuned)
  assert.equal(unresolvedRuntime.status, 2, unresolvedRuntime.stderr)
  assert.match(unresolvedRuntime.stderr, /Invalid Silk project manifest .*silk\.toml:6: /)
  yield* fs.writeFileString(join(tuned, 'silk.toml'), tunedHeader)
  // Without a runtime, an executable that exports no C `main` is refused before Clang links it.
  const mainless = yield* compileSettings(tuned, 'mainless', '[settings.profile]\nruntime = "none"\n', { ...process.env, SILK_CLANG: sentinel })

  assert.equal(mainless.status, 2, mainless.stderr)
  assert.match(mainless.stderr, /runtime = \{ kind = "none" \} has no `main`/)
  // An unknown `[workspace]` field is refused at its line.
  const looseWorkspace = join(directory, 'loose-workspace')
  yield* fs.makeDirectory(looseWorkspace, { recursive: true })
  yield* fs.writeFileString(join(looseWorkspace, 'silk.toml'), '[workspace]\nmembers = []\nfoo = 1\n')
  const looseChecked = yield* invoke(silk, ['check', '--stdlib', standardLibrary], looseWorkspace)
  assert.equal(looseChecked.status, 2, looseChecked.stderr)
  assert.match(looseChecked.stderr, /Invalid Silk project manifest .*silk\.toml:3: /)
  yield* fs.writeFileString(join(tuned, 'silk.toml'), tunedHeader)
  yield* fs.makeDirectory(join(tuned, 'src/silk'), { recursive: true })
  yield* fs.writeFileString(join(tuned, 'src/silk/extra.silk'), 'pub fn hi() -> i32 {\n  return 1\n}\n')
  const reserved = yield* invoke(silk, ['check', '--stdlib', standardLibrary], tuned)
  assert.notEqual(reserved.status, 0, reserved.stderr)
  assert.match(reserved.stderr, /`silk` and `Intrinsic` are reserved module names/)
  assert.equal(yield* fs.exists(marker), false)
  // Definition parameters reach compilation and remain reproducible in saved requests.
  const boundRoot = join(directory, 'bound')
  yield* fs.makeDirectory(join(boundRoot, 'src'), { recursive: true })
  yield* fs.writeFileString(join(boundRoot, 'src/main.silk'),
    'pub param limit: i32 = 1\n\npub fn main() -> i32 { return limit }\n')
  yield* fs.writeFileString(join(boundRoot, 'silk.toml'), '[package]\nname = "bound"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n')
  const parameter = (name: string, value: string) =>
    `[settings.profile]\n[packages.self]\nexcluded = false\nparameters = [{ module = "main.silk", name = "${name}", supplied-path = false, value = ${value} }]\n`
  for (const value of [7, 3]) {
    const bound = yield* compileSettings(boundRoot, `bound-${value}`, parameter('limit', `{ type = "Integer", decimal = "${value}" }`))
    assert.equal(bound.status, 0, bound.stderr)
    const ran = yield* invoke(compilationPath(boundRoot, `bound-${value}`), [], directory)
    assert.equal(ran.status, value, ran.stderr)
  }
  const boundRequest = join(boundRoot, 'build/definitions/bound-7/request.toml')
  const replayedBound = yield* invoke(silk, ['compile', '--request', boundRequest], directory, { ...process.env, SILK_CLANG: clang })
  assert.equal(replayedBound.status, 0, replayedBound.stderr)
  const replayedProgram = yield* invoke(compilationPath(boundRoot, 'bound-7'), [], directory)
  assert.equal(replayedProgram.status, 7, replayedProgram.stderr)
  for (const [name, value] of [['limit', '{ type = "Text", value = "seven" }'], ['limt', '{ type = "Integer", decimal = "3" }']]) {
    const refused = yield* compileSettings(boundRoot, 'bad-parameter', parameter(name, value))
    assert.equal(refused.status, 1, refused.stderr)
    assert.match(refused.stderr, /error\[SEM0214\]/)
  }
  // A dependency's parameters take their defaults when nothing binds them.
  const defaultedRoot = join(directory, 'defaulted')
  yield* fs.makeDirectory(join(defaultedRoot, 'app/src'), { recursive: true })
  yield* fs.makeDirectory(join(defaultedRoot, 'greeter/src'), { recursive: true })
  yield* fs.writeFileString(join(defaultedRoot, 'greeter/silk.toml'),
    '[package]\nname = "greeter"\nversion = "0.1.0"\nexports = ["lib"]\nsilk-version = "0.0.0"\n')
  yield* fs.writeFileString(join(defaultedRoot, 'greeter/src/lib.silk'),
    'pub param times: i32 = 5\n\npub fn count() -> i32 {\n  return times\n}\n')
  yield* fs.writeFileString(join(defaultedRoot, 'app/silk.toml'),
    '[package]\nname = "app"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n\n[dependencies]\ngreeter = { path = "../greeter" }\n')
  yield* fs.writeFileString(join(defaultedRoot, 'app/src/main.silk'),
    'import greeter.lib { count }\n\npub fn main() -> i32 {\n  return count()\n}\n')
  const defaultedRun = yield* invoke(silk, ['run', '--stdlib', standardLibrary], join(defaultedRoot, 'app'), { ...process.env, SILK_CLANG: clang })
  assert.equal(defaultedRun.status, 5, defaultedRun.stderr)
  // `[package].source` roots module resolution above an explicit compilation root's own directory.
  yield* fs.makeDirectory(join(directory, 'rooted/src/app'), { recursive: true })
  yield* fs.makeDirectory(join(directory, 'rooted/src/lib'), { recursive: true })
  yield* fs.writeFileString(
    join(directory, 'rooted/src/lib/limit.silk'),
    'pub fn limit() -> i32 {\n  return 9\n}\n',
  )
  yield* fs.writeFileString(
    join(directory, 'rooted/src/app/main.silk'),
    'import lib.limit { limit }\n\npub fn main() -> i32 {\n  return limit()\n}\n',
  )
  yield* fs.writeFileString(
    join(directory, 'rooted/silk.toml'),
    '[package]\nname = "rooted"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n',
  )
  const rooted = yield* compileSettings(
    join(directory, 'rooted'),
    'rooted',
    `[settings]\nroot = ${encodeJson(join(directory, 'rooted/src/app/main.silk'))}\n`,
  )
  assert.equal(rooted.status, 0, rooted.stderr)
  const rootedRan = yield* invoke(compilationPath(join(directory, 'rooted'), 'rooted'), [], join(directory, 'rooted'))
  assert.equal(rootedRan.status, 9, rootedRan.stderr)
  // A path dependency's modules are imported under its dependency name; its own imports stay in
  // its own package, so both packages can have a `util/digits` module.
  yield* fs.makeDirectory(join(directory, 'packaged/app/util'), { recursive: true })
  yield* fs.makeDirectory(join(directory, 'packaged/numbers/src/util'), { recursive: true })
  yield* fs.writeFileString(
    join(directory, 'packaged/numbers/src/util/digits.silk'),
    'pub fn base() -> i32 {\n  return 10\n}\n',
  )
  yield* fs.writeFileString(
    join(directory, 'packaged/numbers/src/scale.silk'),
    'import util.digits { base }\n\npub fn scale(value: i32) -> i32 {\n  return value * base()\n}\n',
  )
  yield* fs.writeFileString(
    join(directory, 'packaged/numbers/silk.toml'),
    '[package]\nname = "silk-numbers"\nversion = "0.2.0"\nsource = "src"\nexports = ["scale"]\nsilk-version = "0.0.0"\n',
  )
  yield* fs.writeFileString(
    join(directory, 'packaged/app/util/digits.silk'),
    'pub fn base() -> i32 {\n  return 4\n}\n',
  )
  yield* fs.writeFileString(
    join(directory, 'packaged/app/main.silk'),
    'import numbers.scale { scale }\nimport util.digits { base }\n\npub fn main() -> i32 {\n  return scale(base()) + 2\n}\n',
  )
  const packagedManifest = (dependency: string) =>
    `[package]\nname = "app"\nversion = "1.0.0"\nsource = "."\nsilk-version = "0.0.0"\n\n[dependencies]\n${dependency}\n`
  yield* fs.writeFileString(
    join(directory, 'packaged/app/silk.toml'),
    packagedManifest('numbers = { path = "../numbers", package = "silk-numbers" }'),
  )
  const packaged = yield* invoke(
    silk,
    ['run', '--stdlib', standardLibrary],
    join(directory, 'packaged/app'),
    { ...process.env, SILK_CLANG: clang },
  )
  assert.equal(packaged.status, 42, packaged.stderr)
  // An export may name a directory whose barrel `mod.silk` re-exports a child module, which
  // stays internal (MODULE-007).
  yield* fs.makeDirectory(join(directory, 'packaged/numbers/src/tools'), { recursive: true })
  yield* fs.writeFileString(
    join(directory, 'packaged/numbers/src/tools/double.silk'),
    'pub fn double(value: i32) -> i32 {\n  return value * 2\n}\n',
  )
  yield* fs.writeFileString(
    join(directory, 'packaged/numbers/src/tools/mod.silk'),
    'pub import tools.double { double }\n',
  )
  yield* fs.writeFileString(
    join(directory, 'packaged/numbers/silk.toml'),
    '[package]\nname = "silk-numbers"\nversion = "0.2.0"\nsource = "src"\nexports = ["scale", "tools"]\nsilk-version = "0.0.0"\n',
  )
  yield* fs.writeFileString(
    join(directory, 'packaged/app/main.silk'),
    'import numbers.tools { double }\n\npub fn main() -> i32 {\n  return double(21)\n}\n',
  )
  const barrelled = yield* invoke(
    silk,
    ['run', '--stdlib', standardLibrary],
    join(directory, 'packaged/app'),
    { ...process.env, SILK_CLANG: clang },
  )
  assert.equal(barrelled.status, 42, barrelled.stderr)
  yield* fs.writeFileString(
    join(directory, 'packaged/app/main.silk'),
    'import numbers.scale { scale }\nimport util.digits { base }\n\npub fn main() -> i32 {\n  return scale(base()) + 2\n}\n',
  )
  // A dependency's declarations are checked where they are written, even one the app never calls.
  yield* fs.writeFileString(
    join(directory, 'packaged/numbers/src/scale.silk'),
    'import util.digits { base }\n\npub fn scale(value: i32) -> i32 {\n  return value * base()\n}\n\nfn unused() -> i32 {\n  return true\n}\n',
  )
  const broken = yield* invoke(
    silk,
    ['check', '--stdlib', standardLibrary],
    join(directory, 'packaged/app'),
    { ...process.env, SILK_CLANG: sentinel },
  )
  assert.notEqual(broken.status, 0, 'an error in an uncalled dependency function was not reported')
  assert.match(broken.stderr, /numbers\/src\/scale\.silk:8:10: error\[SEM0129\]/)
  assert.doesNotMatch(broken.stderr, /main\.silk/)
  yield* fs.writeFileString(
    join(directory, 'packaged/numbers/src/scale.silk'),
    'import util.digits { base }\n\npub fn scale(value: i32) -> i32 {\n  return value * base()\n}\n',
  )
  // A module the dependency's manifest does not export stays internal to it.
  yield* fs.writeFileString(
    join(directory, 'packaged/app/peek.silk'),
    'import numbers.util.digits { base }\n\npub fn peek() -> i32 {\n  return base()\n}\n',
  )
  yield* fs.writeFileString(
    join(directory, 'packaged/app/main.silk'),
    'import peek { peek }\n\npub fn main() -> i32 {\n  return peek()\n}\n',
  )
  const internal = yield* invoke(
    silk,
    ['run', '--stdlib', standardLibrary],
    join(directory, 'packaged/app'),
    { ...process.env, SILK_CLANG: sentinel },
  )
  assert.notEqual(internal.status, 0, 'an unexported module was importable')
  assert.match(internal.stderr, /MOD0003/)
  // A dependency name that is also a top-level directory of the source root is refused.
  yield* fs.writeFileString(
    join(directory, 'packaged/app/silk.toml'),
    packagedManifest('util = { path = "../numbers" }'),
  )
  yield* fs.writeFileString(join(directory, 'packaged/app/main.silk'),
    'import util.scale { scale }\npub fn main() -> i32 { return scale(21) }\n')
  const shadowed = yield* invoke(
    silk,
    ['run', '--stdlib', standardLibrary],
    join(directory, 'packaged/app'),
    { ...process.env, SILK_CLANG: sentinel },
  )
  assert.equal(shadowed.status, 2, 'a shadowing dependency name was accepted')
  assert.match(
    shadowed.stderr,
    /Invalid Silk project manifest .*packaged\/app\/silk\.toml:8: /,
  )
  assert.equal(yield* fs.exists(marker), false)
  // A dependency whose silk.toml is not TOML is refused at that manifest's line.
  yield* fs.makeDirectory(join(directory, 'packaged/broken'), { recursive: true })
  yield* fs.writeFileString(join(directory, 'packaged/broken/silk.toml'), '[package]\nname = "broken"\nversion = 1.0\n[x\n')
  yield* fs.writeFileString(join(directory, 'packaged/app/silk.toml'), packagedManifest('broken = { path = "../broken" }'))
  yield* fs.writeFileString(join(directory, 'packaged/app/main.silk'),
    'import broken.value { value }\npub fn main() -> i32 { return value() }\n')
  const notToml = yield* invoke(
    silk,
    ['run', '--stdlib', standardLibrary],
    join(directory, 'packaged/app'),
    { ...process.env, SILK_CLANG: sentinel },
  )
  assert.equal(notToml.status, 2, 'a dependency that is not TOML was accepted')
  assert.match(
    notToml.stderr,
    /Invalid Silk project manifest .*packaged\/broken\/silk\.toml:4: /,
  )
  // A dependency's silk.toml is checked against the manifest schema as the root's is.
  yield* fs.writeFileString(join(directory, 'packaged/broken/silk.toml'), '[package]\nname = "broken"\nversion = "0.1.0"\nnmae = "x"\nsilk-version = "0.0.0"\n')
  const unknownField = yield* invoke(
    silk,
    ['run', '--stdlib', standardLibrary],
    join(directory, 'packaged/app'),
    { ...process.env, SILK_CLANG: sentinel },
  )
  assert.equal(unknownField.status, 2, 'a dependency with an unknown manifest field was accepted')
  assert.match(
    unknownField.stderr,
    /Invalid Silk project manifest .*packaged\/broken\/silk\.toml:4: /,
  )
  {
    // A git dependency pinned to a commit reads one package of a multi-package repository, fetched
    // once into $SILK_HOME/git, and builds again from that checkout without the repository.
    const repository = join(directory, 'git/repository')
    yield* fs.makeDirectory(join(repository, 'vector/src'), { recursive: true })
    yield* fs.makeDirectory(join(repository, 'shared'), { recursive: true })
    yield* fs.makeDirectory(join(repository, 'webgpu'), { recursive: true })
    yield* fs.writeFileString(
      join(repository, 'vector/silk.toml'),
      '[package]\nname = "vector"\nversion = "0.1.0"\nsource = "src"\nexports = ["length"]\nsilk-version = "0.0.0"\n\n[dependencies]\nshared = { path = "../shared" }\n',
    )
    yield* fs.writeFileString(
      join(repository, 'vector/src/length.silk'),
      'import shared.base { base }\n\npub fn length() -> i32 {\n  return base() * 2\n}\n',
    )
    yield* fs.writeFileString(
      join(repository, 'shared/silk.toml'),
      '[package]\nname = "shared"\nversion = "0.1.0"\nsource = "."\nexports = ["base"]\nsilk-version = "0.0.0"\n',
    )
    yield* fs.writeFileString(join(repository, 'shared/base.silk'), 'pub fn base() -> i32 {\n  return 21\n}\n')
    // A package the dependency does not reach is never read, so its manifest may be anything.
    yield* fs.writeFileString(join(repository, 'webgpu/silk.toml'), 'not toml [\n')
    const git = (args: ReadonlyArray<string>) => {
      const ran = spawnSync('git', ['-C', repository, ...args], { encoding: 'utf8' })
      assert.equal(ran.status, 0, ran.stderr)
      return ran.stdout.trim()
    }
    git(['init', '--quiet'])
    git(['add', '.'])
    git(['-c', 'user.name=Silk', '-c', 'user.email=silk@example.com', '-c', 'commit.gpgsign=false', 'commit', '--quiet', '-m', 'packages'])
    const commit = git(['rev-parse', 'HEAD'])
    const silkHome = join(directory, 'git/home')
    const gitManifest = (fields: string) =>
      `[package]\nname = "app"\nversion = "1.0.0"\nsource = "."\nsilk-version = "0.0.0"\n\n[dependencies]\nvector = { ${fields} }\n`
    yield* fs.makeDirectory(join(directory, 'git/app'), { recursive: true })
    yield* fs.writeFileString(
      join(directory, 'git/app/main.silk'),
      'import vector.length { length }\n\npub fn main() -> i32 {\n  return length()\n}\n',
    )
    yield* fs.writeFileString(
      join(directory, 'git/app/silk.toml'),
      gitManifest(`git = "${pathToFileURL(repository).href}", rev = "${commit}", path = "vector"`),
    )
    const fetched = yield* invoke(silk, ['run', '--stdlib', standardLibrary], join(directory, 'git/app'), {
      ...process.env,
      SILK_CLANG: clang,
      SILK_HOME: silkHome,
    })
    assert.equal(fetched.status, 42, fetched.stderr)
    assert.equal(yield* fs.exists(join(silkHome, `git/${commit}.fetched`)), true)
    assert.equal(yield* fs.exists(join(silkHome, `git/${commit}/.git`)), false)
    // A commit the repository cannot serve fails the fetch at the dependency's git line.
    yield* fs.writeFileString(
      join(directory, 'git/app/silk.toml'),
      gitManifest(`git = "${pathToFileURL(repository).href}", rev = "${'0'.repeat(40)}", path = "vector"`),
    )
    const unreachable = yield* invoke(silk, ['check', '--stdlib', standardLibrary], join(directory, 'git/app'), {
      ...process.env,
      SILK_CLANG: sentinel,
      SILK_HOME: silkHome,
    })
    assert.equal(unreachable.status, 2, 'an unreachable commit was accepted')
    assert.match(
      unreachable.stderr,
      /Invalid Silk project manifest .*git\/app\/silk\.toml:8: /,
    )
    yield* fs.writeFileString(
      join(directory, 'git/app/silk.toml'),
      gitManifest(`git = "${pathToFileURL(repository).href}", rev = "${commit}", path = "vector"`),
    )
    yield* fs.remove(repository, { recursive: true })
    const cached = yield* invoke(silk, ['run', '--stdlib', standardLibrary], join(directory, 'git/app'), {
      ...process.env,
      SILK_CLANG: clang,
      SILK_HOME: silkHome,
    })
    assert.equal(cached.status, 42, cached.stderr)
  }
  {
    // A workspace writes shared dependencies once in [workspace.dependencies]; a member takes one
    // by name with { workspace = true } (PACKAGE-008). The repository is itself a workspace whose
    // member takes a sibling that way, so a checkout resolves the entry inside itself.
    const repository = join(directory, 'shared/repository')
    yield* fs.makeDirectory(join(repository, 'lengths'), { recursive: true })
    yield* fs.makeDirectory(join(repository, 'units'), { recursive: true })
    yield* fs.writeFileString(
      join(repository, 'silk.toml'),
      '[workspace]\nmembers = ["lengths", "units"]\n\n[workspace.dependencies]\nunits = { path = "units" }\n',
    )
    yield* fs.writeFileString(
      join(repository, 'lengths/silk.toml'),
      '[package]\nname = "lengths"\nversion = "0.1.0"\nsource = "."\nexports = ["length"]\nsilk-version = "0.0.0"\n\n[dependencies]\nunits = { workspace = true }\n',
    )
    yield* fs.writeFileString(
      join(repository, 'lengths/length.silk'),
      'import units.unit { unit }\n\npub fn length() -> i32 {\n  return unit() + 6\n}\n',
    )
    yield* fs.writeFileString(
      join(repository, 'units/silk.toml'),
      '[package]\nname = "units"\nversion = "0.1.0"\nsource = "."\nexports = ["unit"]\nsilk-version = "0.0.0"\n',
    )
    yield* fs.writeFileString(join(repository, 'units/unit.silk'), 'pub fn unit() -> i32 {\n  return 1\n}\n')
    const git = (args: ReadonlyArray<string>) => {
      const ran = spawnSync('git', ['-C', repository, ...args], { encoding: 'utf8' })
      assert.equal(ran.status, 0, ran.stderr)
      return ran.stdout.trim()
    }
    git(['init', '--quiet'])
    git(['add', '.'])
    git(['-c', 'user.name=Silk', '-c', 'user.email=silk@example.com', '-c', 'commit.gpgsign=false', 'commit', '--quiet', '-m', 'packages'])
    const commit = git(['rev-parse', 'HEAD'])
    const pin = `git = "${pathToFileURL(repository).href}", rev = "${commit}", path = "lengths"`
    const workspace = join(directory, 'shared/workspace')
    const environment = { ...process.env, SILK_CLANG: clang, SILK_HOME: join(directory, 'shared/home') }
    const refusing = { ...environment, SILK_CLANG: sentinel }
    yield* fs.makeDirectory(join(workspace, 'app'), { recursive: true })
    yield* fs.makeDirectory(join(workspace, 'libs/math'), { recursive: true })
    const root = (lengths: string) =>
      `[workspace]\nmembers = ["app", "libs/*"]\nsilk-version = "${releasePin}"\n\n[workspace.dependencies]\nlengths = { ${lengths} }\nmath = { path = "libs/math" }\n`
    yield* fs.writeFileString(join(workspace, 'silk.toml'), root(pin))
    yield* fs.writeFileString(
      join(workspace, 'libs/math/silk.toml'),
      '[package]\nname = "shared-math"\nversion = "0.1.0"\nsource = "."\nexports = ["twice"]\n\n[dependencies]\nlengths = { workspace = true }\n',
    )
    yield* fs.writeFileString(
      join(workspace, 'libs/math/twice.silk'),
      'import lengths.length { length }\n\npub fn twice() -> i32 {\n  return length() * 2\n}\n',
    )
    const member = (dependencies: string) =>
      `[package]\nname = "shared-app"\nversion = "0.1.0"\nsource = "."\n\n[dependencies]\n${dependencies}`
    const taken = 'math = { workspace = true }\nlengths = { workspace = true }\n'
    yield* fs.writeFileString(join(workspace, 'app/silk.toml'), member(taken))
    yield* fs.writeFileString(
      join(workspace, 'app/main.silk'),
      'import lengths.length { length }\nimport math.twice { twice }\n\npub fn main() -> i32 {\n  return twice() + length()\n}\n',
    )
    // The shared path is relative to the workspace root, and the shared pin is fetched once.
    const ran = yield* invoke(silk, ['run', '--stdlib', standardLibrary], join(workspace, 'app'), environment)
    assert.equal(ran.status, 21, ran.stderr)
    // From the root, the members build in dependency order through the shared path entry.
    const all = yield* invoke(silk, ['check', '--stdlib', standardLibrary], workspace, refusing)
    assert.equal(all.status, 0, all.stderr)
    assert.ok(
      all.stderr.indexOf('shared-math') < all.stderr.indexOf('shared-app'),
      `the library member is not checked before the member that takes it:\n${all.stderr}`,
    )
    // An unused workspace dependency is not resolved; importing it reports the bad entry.
    yield* fs.writeFileString(join(workspace, 'app/silk.toml'), member(`${taken}missing = { workspace = true }\n`))
    const unusedMissing = yield* invoke(silk, ['check', '--stdlib', standardLibrary], join(workspace, 'app'), refusing)
    assert.equal(unusedMissing.status, 0, unusedMissing.stderr)
    const appSource = yield* fs.readFileString(join(workspace, 'app/main.silk'))
    yield* fs.writeFileString(join(workspace, 'app/main.silk'), `import missing.lib\n${appSource}`)
    const missing = yield* invoke(silk, ['check', '--stdlib', standardLibrary], join(workspace, 'app'), refusing)
    yield* fs.writeFileString(join(workspace, 'app/main.silk'), appSource)
    assert.equal(missing.status, 2, 'a dependency the workspace does not write was accepted')
    assert.match(missing.stderr, /Invalid Silk project manifest .*shared\/workspace\/app\/silk\.toml:9: /)
    // The entry is written alone.
    yield* fs.writeFileString(
      join(workspace, 'app/silk.toml'),
      member('math = { workspace = true }\nlengths = { workspace = true, package = "lengths" }\n'),
    )
    const extended = yield* invoke(silk, ['check', '--stdlib', standardLibrary], join(workspace, 'app'), refusing)
    assert.equal(extended.status, 2, 'a workspace entry with another field was accepted')
    assert.match(extended.stderr, /Invalid Silk project manifest .*shared\/workspace\/app\/silk\.toml:8: /)
    // A fault in the shared entry names the workspace root's manifest.
    yield* fs.writeFileString(join(workspace, 'app/silk.toml'), member(taken))
    yield* fs.writeFileString(join(workspace, 'silk.toml'), root(pin.replace(commit, 'main')))
    const unpinned = yield* invoke(silk, ['check', '--stdlib', standardLibrary], join(workspace, 'app'), refusing)
    assert.equal(unpinned.status, 2, 'a shared git dependency without a commit was accepted')
    assert.match(unpinned.stderr, /Invalid Silk project manifest .*shared\/workspace\/silk\.toml:6: /)
    yield* fs.writeFileString(join(workspace, 'silk.toml'), root(pin))
    // A package no workspace lists has nothing to take the entry from.
    yield* fs.makeDirectory(join(workspace, 'tool'), { recursive: true })
    yield* fs.writeFileString(
      join(workspace, 'tool/silk.toml'),
      '[package]\nname = "shared-tool"\nversion = "0.1.0"\nsource = "."\nsilk-version = "0.0.0"\n\n[dependencies]\nlengths = { workspace = true }\n',
    )
    yield* fs.writeFileString(join(workspace, 'tool/main.silk'), 'import lengths.length { length }\npub fn main() -> i32 {\n  return length()\n}\n')
    const unlisted = yield* invoke(silk, ['check', '--stdlib', standardLibrary], join(workspace, 'tool'), refusing)
    assert.equal(unlisted.status, 2, 'a package outside the workspace took a workspace dependency')
    assert.match(unlisted.stderr, /Invalid Silk project manifest .*shared\/workspace\/tool\/silk\.toml:8: /)
    yield* fs.remove(join(workspace, 'tool'), { recursive: true })
    // `silk pack` writes the shared pin out, so the archive builds without the workspace.
    const output = join(directory, 'shared/packed')
    const packed = yield* invoke(
      silk,
      ['pack', '-p', 'shared-math', '--output', output, '--stdlib', standardLibrary],
      workspace,
      refusing,
    )
    assert.equal(packed.status, 0, packed.stdout + packed.stderr)
    const listed = spawnSync('tar', ['-xzOf', join(output, 'shared-math-0.1.0.tar.gz'), 'shared-math-0.1.0/silk.toml'], {
      encoding: 'utf8',
    })
    assert.equal(listed.status, 0, listed.stderr)
    assert.ok(listed.stdout.includes(`lengths = { ${pin} }\n`), listed.stdout)
    assert.equal(listed.stdout.includes('workspace'), false, listed.stdout)
    // A shared path dependency is still one an archive cannot carry.
    const carried = yield* invoke(
      silk,
      ['pack', '-p', 'shared-app', '--output', output, '--stdlib', standardLibrary],
      workspace,
      refusing,
    )
    assert.equal(carried.status, 1, 'a package with a shared path dependency was packed')
    assert.match(carried.stderr, /path dependency `math`/)
    // `silk pack --verify` accepts what a signing `silk pack` wrote, and names every fault in a
    // directory that was changed afterwards.
    const keys = join(directory, 'shared/keys')
    const made = yield* invoke(silk, ['pack', '--new-key', join(keys, 'release.key')], workspace, refusing)
    assert.equal(made.status, 0, made.stderr)
    const signed = join(directory, 'shared/signed')
    const signing = yield* invoke(
      silk,
      ['pack', '-p', 'shared-math', '--output', signed, '--sign', join(keys, 'release.key'), '--stdlib', standardLibrary],
      workspace,
      refusing,
    )
    assert.equal(signing.status, 0, signing.stderr)
    const verify = (...more: ReadonlyArray<string>) =>
      invoke(silk, ['pack', '--verify', signed, '--key', join(keys, 'release.pub'), ...more], workspace, refusing)
    const verified = yield* verify()
    assert.equal(verified.status, 0, verified.stderr)
    assert.match(verified.stdout, /^verified shared-math-0\.1\.0\.tar\.gz\n/)
    // Without `--key` the public key is `minisign.pub` in the working directory.
    const unkeyed = yield* invoke(silk, ['pack', '--verify', signed], workspace, refusing)
    assert.equal(unkeyed.status, 2, 'a release was verified without a public key')
    assert.match(unkeyed.stderr, /cannot read the public key .*minisign\.pub; name the key file with --key/)
    yield* fs.copyFile(join(keys, 'release.pub'), join(workspace, 'minisign.pub'))
    const found = yield* invoke(silk, ['pack', '--verify', signed], workspace, refusing)
    assert.equal(found.status, 0, found.stderr)
    yield* fs.remove(join(workspace, 'minisign.pub'))
    const combined = yield* verify('--bin')
    assert.equal(combined.status, 2, '--verify was accepted beside --bin')
    // A file the list does not name, a changed file and a missing signature each fail.
    yield* fs.writeFileString(join(signed, 'extra.txt'), 'not released\n')
    const extra = yield* verify()
    assert.equal(extra.status, 1, 'a file SHA256SUMS does not name was accepted')
    assert.match(extra.stderr, /^silk pack: extra\.txt: SHA256SUMS does not name it$/m)
    yield* fs.remove(join(signed, 'extra.txt'))
    // A signature of nothing the list names, and on Linux a name that only ends like a listed
    // one, are unlisted files too.
    yield* fs.writeFileString(join(signed, 'orphan.minisig'), 'not a signature\n')
    const orphan = yield* verify()
    assert.equal(orphan.status, 1, 'a signature of no listed file was accepted')
    assert.match(orphan.stderr, /^silk pack: orphan\.minisig: SHA256SUMS does not name it$/m)
    assert.equal(orphan.stdout, '', 'a directory with a fault reported a verified file')
    yield* fs.remove(join(signed, 'orphan.minisig'))
    if (process.platform === 'linux') {
      yield* fs.writeFileString(join(signed, 'x\\SHA256SUMS'), 'hidden\n')
      const hidden = yield* verify()
      assert.equal(hidden.status, 1, 'a file named with a backslash was taken for the list')
      yield* fs.remove(join(signed, 'x\\SHA256SUMS'))
    }
    const archive = join(signed, 'shared-math-0.1.0.tar.gz')
    const original = yield* fs.readFile(archive)
    yield* fs.writeFile(archive, new Uint8Array([...original, 0]))
    const changed = yield* verify()
    assert.equal(changed.status, 1, 'a changed archive was accepted')
    assert.match(changed.stderr, /^silk pack: shared-math-0\.1\.0\.tar\.gz: the SHA-256 does not match SHA256SUMS$/m)
    assert.equal(changed.stdout.includes('shared-math-0.1.0.tar.gz\n'), false, changed.stdout)
    yield* fs.writeFile(archive, original)
    yield* fs.remove(`${archive}.minisig`)
    const unsigned = yield* verify()
    assert.equal(unsigned.status, 1, 'an archive without a signature was accepted')
    assert.match(unsigned.stderr, /shared-math-0\.1\.0\.tar\.gz: it has no signature/)
    // A list signed by another key proves nothing, so no file is reported verified.
    const other = yield* invoke(silk, ['pack', '--new-key', join(keys, 'other.key')], workspace, refusing)
    assert.equal(other.status, 0, other.stderr)
    const foreign = yield* invoke(silk, ['pack', '--verify', signed, '--key', join(keys, 'other.pub')], workspace, refusing)
    assert.equal(foreign.status, 1, 'a release signed by another key was accepted')
    assert.match(foreign.stderr, /^silk pack: SHA256SUMS: the signature was made with a different key$/m)
    assert.equal(foreign.stdout, '')
  }
  {
    // A silk.local.toml beside the workspace root swaps every dependency on a package, git ones
    // included, for a local checkout (PACKAGE-009), without fetching it, and the build names it.
    const repository = join(directory, 'override/repository')
    yield* fs.makeDirectory(join(repository, 'units'), { recursive: true })
    yield* fs.writeFileString(
      join(repository, 'units/silk.toml'),
      '[package]\nname = "units"\nversion = "0.1.0"\nsource = "."\nexports = ["unit"]\nsilk-version = "0.0.0"\n',
    )
    yield* fs.writeFileString(join(repository, 'units/unit.silk'), 'pub fn unit() -> i32 {\n  return 1\n}\n')
    const git = (args: ReadonlyArray<string>) => {
      const ran = spawnSync('git', ['-C', repository, ...args], { encoding: 'utf8' })
      assert.equal(ran.status, 0, ran.stderr)
      return ran.stdout.trim()
    }
    git(['init', '--quiet'])
    git(['add', '.'])
    git(['-c', 'user.name=Silk', '-c', 'user.email=silk@example.com', '-c', 'commit.gpgsign=false', 'commit', '--quiet', '-m', 'units'])
    const commit = git(['rev-parse', 'HEAD'])
    const pin = `units = { git = "${pathToFileURL(repository).href}", rev = "${commit}", path = "units" }\n`
    const local = join(directory, 'override/units-local')
    yield* fs.makeDirectory(local, { recursive: true })
    yield* fs.writeFileString(
      join(local, 'silk.toml'),
      '[package]\nname = "units"\nversion = "0.2.0"\nsource = "."\nexports = ["unit"]\nsilk-version = "0.0.0"\n',
    )
    yield* fs.writeFileString(join(local, 'unit.silk'), 'pub fn unit() -> i32 {\n  return 5\n}\n')
    const workspace = join(directory, 'override/workspace')
    yield* fs.makeDirectory(join(workspace, 'app'), { recursive: true })
    yield* fs.makeDirectory(join(workspace, 'math'), { recursive: true })
    yield* fs.writeFileString(join(workspace, 'silk.toml'), '[workspace]\nmembers = ["app", "math"]\n')
    // Both members pin the git package, so the override settles the diamond on one copy.
    yield* fs.writeFileString(
      join(workspace, 'math/silk.toml'),
      `[package]\nname = "override-math"\nversion = "0.1.0"\nsource = "."\nexports = ["twice"]\nsilk-version = "0.0.0"\n\n[dependencies]\n${pin}`,
    )
    yield* fs.writeFileString(
      join(workspace, 'math/twice.silk'),
      'import units.unit { unit }\n\npub fn twice() -> i32 {\n  return unit() * 2\n}\n',
    )
    yield* fs.writeFileString(
      join(workspace, 'app/silk.toml'),
      `[package]\nname = "override-app"\nversion = "0.1.0"\nsource = "."\nsilk-version = "0.0.0"\n\n[dependencies]\nmath = { path = "../math", package = "override-math" }\n${pin}`,
    )
    yield* fs.writeFileString(
      join(workspace, 'app/main.silk'),
      'import math.twice { twice }\nimport units.unit { unit }\n\npub fn main() -> i32 {\n  return unit() + twice()\n}\n',
    )
    const home = join(directory, 'override/home')
    const environment = { ...process.env, SILK_CLANG: clang, SILK_HOME: home }
    const overrides = join(workspace, 'silk.local.toml')
    const using = '[overrides]\nunits = { path = "../units-local" }\n'
    yield* fs.writeFileString(overrides, using)
    const overridden = yield* invoke(silk, ['run', '--stdlib', standardLibrary], join(workspace, 'app'), environment)
    assert.equal(overridden.status, 15, overridden.stderr)
    assert.match(overridden.stderr, /^silk: note: .*silk\.local\.toml overrides units with \.\.\/units-local$/m)
    assert.equal(yield* fs.exists(join(home, `git/${commit}.fetched`)), false, 'an overridden package was fetched')
    // Removing the file, and writing it again, each change what the next build reads.
    yield* fs.remove(overrides)
    const pinned = yield* invoke(silk, ['run', '--stdlib', standardLibrary], join(workspace, 'app'), environment)
    assert.equal(pinned.status, 3, pinned.stderr)
    assert.equal(pinned.stderr.includes('silk.local.toml'), false, pinned.stderr)
    yield* fs.writeFileString(overrides, using)
    const again = yield* invoke(silk, ['run', '--stdlib', standardLibrary], join(workspace, 'app'), environment)
    assert.equal(again.status, 15, again.stderr)
    // The checkout must be the package it overrides.
    yield* fs.writeFileString(overrides, '[overrides]\nunits = { path = "math" }\n')
    const mismatched = yield* invoke(silk, ['check', '--stdlib', standardLibrary], join(workspace, 'app'), environment)
    assert.equal(mismatched.status, 2, 'an override naming another package was accepted')
    assert.match(mismatched.stderr, /silk\.local\.toml:2: .*names the package `override-math`/)
    // The file holds only [overrides], and each entry only a path to a package.
    yield* fs.writeFileString(overrides, '[dependencies]\nunits = { path = "../units-local" }\n')
    const unknown = yield* invoke(silk, ['check', '--stdlib', standardLibrary], join(workspace, 'app'), environment)
    assert.equal(unknown.status, 2, 'a silk.local.toml table other than [overrides] was accepted')
    assert.match(unknown.stderr, /silk\.local\.toml:1: /)
    yield* fs.writeFileString(overrides, '[overrides]\nunits = { path = "../missing" }\n')
    const missing = yield* invoke(silk, ['check', '--stdlib', standardLibrary], join(workspace, 'app'), environment)
    assert.equal(missing.status, 2, 'an override of a directory without silk.toml was accepted')
    assert.match(missing.stderr, /silk\.local\.toml:2: .*has no silk\.toml/)
  }
  {
    // `silk pack --bin` drives `tasks.silk` (`Plan`), packages only root final executables under
    // `<top>/bin/` alongside package-root docs, clears signing secrets before invoking `tasks.silk`,
    // and `silk pack` includes package-root `build.silk` in the source archive.
    const tool = join(directory, 'binary/tool')
    const output = join(directory, 'binary/out')
    const environment = { ...process.env, SILK_CLANG: clang }
    yield* fs.makeDirectory(join(tool, 'src'), { recursive: true })
    yield* fs.writeFileString(
      join(tool, 'silk.toml'),
      `[package]\nname = "packed-tool"\nversion = "1.2.0"\nsilk-version = "${releasePin}"\n`,
    )
    yield* fs.writeFileString(join(tool, 'src/main.silk'), 'pub fn main() -> i32 { return 0 }\n')
    yield* fs.writeFileString(join(tool, 'src/app.silk'), 'import generated { value }\npub fn main() -> i32 { return value }\n')
    yield* fs.writeFileString(join(tool, 'src/worker.silk'), 'pub fn main() -> i32 { return 0 }\n')
    yield* fs.writeFileString(
      join(tool, 'src/helper.silk'),
      [
        'import silk.core.effect { Effect }',
        'import silk.mem.allocator { Allocator, OutOfMemoryError }',
        'import silk.system.filesystem { FileError, FileSystem, Path }',
        'import silk.system.filesystem_native { OsFileSystem }',
        'import silk.system.host_input { HostInput, HostInputError }',
        'pub effect fn main() -> i32 ! FileError | HostInputError | OutOfMemoryError ? &mut HostInput {',
        '  let mut allocator = Allocator.systemAllocatorProvider()',
        '  let args = run HostInput.arguments() |> Effect.provideMut<Allocator>(&mut allocator)',
        '  let mut files = run OsFileSystem.make("/") |> Effect.provideMut<Allocator>(&mut allocator)',
        '  let out = run Path.fromBytes(args.asSlice()[1].asSlice()) |> Effect.provideMut<Allocator>(&mut allocator)',
        '  run FileSystem.writeFile(&out, b"pub const value: i32 = 42\\n")',
        '    |> Effect.provideMut<FileSystem>(&mut files)',
        '  return 0',
        '}',
        '',
      ].join('\n'),
    )
    yield* fs.writeFileString(
      join(tool, 'build.silk'),
      'import silk.build.plan { Plan }\npub const PLAN: Plan = Plan.empty()\n',
    )
    yield* fs.writeFileString(
      join(tool, 'src/tasks.silk'),
      [
        'import silk.build.graph { Build, BuildError, Compilation }',
        'import silk.build.options { Optimize, Options }',
        'import silk.build.run { Run }',
        'import silk.build.tasks { StandardError }',
        'import silk.build.step { Deferred }',
        'import silk.cli.command { Command, CommandLine }',
        'import silk.cli.task { Task, TaskSet }',
        'import silk.collections.bytes { Bytes }',
        'import silk.core.option { Option }',
        'import silk.mem.allocator { Allocator }',
        'import silk.system.child_process { ChildProcess }',
        'import silk.system.filesystem { FileSystem }',
        'import silk.system.host_input { HostInput }',
        'import silk.text.string { String }',
        '',
        'union Tasks { Build { pub options: Options }, Plan { pub options: Options } }',
        'impl CommandLine for Tasks {',
        '  static fn command() -> Command<Tasks> {',
        '    return Command<Tasks>.make("tasks", "Pack tasks")',
        '      |> Command.variant("Build", "Build")',
        '      |> Command.variant("Plan", "Plan")',
        '      |> Command.flatten("options")',
        '  }',
        '}',
        'effect fn applyOptions(compilation: Compilation, options: &Options) -> Compilation ! BuildError ? &mut Allocator | &mut FileSystem | &mut HostInput {',
        '  let targeted = if options.target.length() == 1 && options.target.asSlice()[0].view() != "host" {',
        '    let target = run String.copy(options.target.asSlice()[0].view())',
        '    run compilation.target(run Deferred<String>.value(move target))',
        '  } else {',
        '    move compilation',
        '  }',
        '  let optimized = run targeted.optimize(run Deferred<Optimize>.value(options.optimize))',
        '  let debugged = run optimized.debug(run Deferred<bool>.value(options.debugInfo()))',
        '  return run debugged.unsandboxedTools(options.unsandboxedTools)',
        '}',
        'effect fn graphFor(options: &Options) -> Build ! BuildError ? &mut Allocator | &mut FileSystem | &mut HostInput {',
        '  let helperComp = run Compilation.executable("helper", "src/helper.silk")',
        '  let gen = run (run Run.artifact(run helperComp.artifact()).outputFile("generated.silk")).register()',
        '  let app = run applyOptions(run (run Compilation.executable("app", "src/app.silk")).moduleFile("generated", run gen.output("generated.silk")), options)',
        '  let worker = run applyOptions(run Compilation.executable("worker", "src/worker.silk"), options)',
        '  return run (run (run Build.make()).add(move app)).add(move worker)',
        '}',
        'impl TaskSet for Tasks {',
        '  effect fn perform(self: Tasks) -> () ! StandardError ? &mut HostInput | &mut Allocator | &mut ChildProcess | &mut FileSystem {',
        '    if let Option<Bytes>.Some { .. } = move run HostInput.variableNamed("SILK_SIGNING_KEY") {',
        '      run Task.abort("SILK_SIGNING_KEY must not reach tasks during silk pack --bin")',
        '    }',
        '    if let Option<Bytes>.Some { .. } = move run HostInput.variableNamed("SILK_SIGNING_PASSWORD") {',
        '      run Task.abort("SILK_SIGNING_PASSWORD must not reach tasks during silk pack --bin")',
        '    }',
        '    match move self {',
        '      Tasks.Build { options } => { drop run (run graphFor(&options)).compile() }',
        '      Tasks.Plan { options } => { drop run (run graphFor(&options)).write() }',
        '    }',
        '  }',
        '}',
        'pub effect fn main() -> i32 ? &mut HostInput { return run Task.main<Tasks>() }',
        '',
      ].join('\n'),
    )
    yield* fs.writeFileString(join(tool, 'LICENSE'), 'license\n')
    const keyFile = join(directory, 'binary/release.key')
    const madeKey = yield* invoke(silk, ['pack', '--new-key', keyFile, '--stdlib', standardLibrary], tool, { ...environment, SILK_SIGNING_PASSWORD: 'test-password' })
    assert.equal(madeKey.status, 0, madeKey.stderr)
    const secretKeyText = yield* fs.readFileString(keyFile)

    // With `--bin`, signing secret env vars are stripped before tasks.silk runs, and transitive
    // helper executables are excluded from `bin/`.
    const packed = yield* invoke(
      silk,
      ['pack', '--bin', '--json', '--output', output, '--stdlib', standardLibrary],
      tool,
      { ...environment, SILK_SIGNING_KEY: secretKeyText, SILK_SIGNING_PASSWORD: 'test-password' },
      120_000,
    )
    assert.equal(packed.status, 0, packed.stdout + packed.stderr)
    const summary = JSON.parse(packed.stdout).archives[0] as {
      path: string
      files: ReadonlyArray<string>
      binaries: ReadonlyArray<{ platform: string; path: string }>
    }
    assert.ok(summary.files.includes('build.silk'), `source archive missing root build.silk: ${summary.files.join(', ')}`)
    const sourceTar = spawnSync('tar', ['-tzf', summary.path], { encoding: 'utf8' })
    assert.equal(sourceTar.status, 0, sourceTar.stderr)
    assert.ok(sourceTar.stdout.includes('packed-tool-1.2.0/build.silk'), sourceTar.stdout)

    assert.equal(summary.binaries.length, 1, packed.stdout)
    const platform = summary.binaries[0].platform
    const top = `packed-tool-1.2.0-${platform}`
    assert.equal(summary.binaries[0].path, join(output, `${top}.tar.gz`))
    const tarred = spawnSync('tar', ['-tzf', summary.binaries[0].path], { encoding: 'utf8' })
    assert.equal(tarred.status, 0, tarred.stderr)
    assert.deepEqual(tarred.stdout.trim().split('\n'), [
      `${top}/bin/app`,
      `${top}/bin/worker`,
      `${top}/LICENSE`,
    ])

    // Unpacking the source archive preserves build.silk and builds cleanly.
    const unpacked = join(directory, 'binary/unpacked')
    yield* fs.makeDirectory(unpacked, { recursive: true })
    const extracted = spawnSync('tar', ['-xzf', summary.path, '-C', unpacked], { encoding: 'utf8' })
    assert.equal(extracted.status, 0, extracted.stderr)
    assert.ok(yield* fs.exists(join(unpacked, 'packed-tool-1.2.0/build.silk')))
    const rebuiltFromArchive = yield* invoke(
      silk,
      ['build', '--stdlib', standardLibrary],
      join(unpacked, 'packed-tool-1.2.0'),
      environment,
      120_000,
    )
    assert.equal(rebuiltFromArchive.status, 0, rebuiltFromArchive.stderr)

    // Without `--bin`, only the source archive is written even for an executable with tasks.
    const sourceOnlyOut = join(directory, 'binary/src-only')
    const sourceOnly = yield* invoke(
      silk,
      ['pack', '--json', '--output', sourceOnlyOut, '--stdlib', standardLibrary],
      tool,
      environment,
      120_000,
    )
    assert.equal(sourceOnly.status, 0, sourceOnly.stderr)
    assert.deepEqual(JSON.parse(sourceOnly.stdout).archives[0].binaries, [])

    // `--list` writes nothing, so it builds nothing.
    const listed = yield* invoke(silk, ['pack', '--list', '--bin', '--stdlib', standardLibrary], tool, { ...process.env, SILK_CLANG: '/nonexistent' })
    assert.equal(listed.status, 0, listed.stderr)

    // `[pack.binary]` in silk.toml is rejected.
    const oldManifest = join(directory, 'binary/legacy-manifest')
    yield* fs.makeDirectory(join(oldManifest, 'src'), { recursive: true })
    yield* fs.writeFileString(join(oldManifest, 'silk.toml'), `[package]\nname = "legacy"\nversion = "1.0.0"\nsilk-version = "${releasePin}"\n[pack.binary]\n`)
    yield* fs.writeFileString(join(oldManifest, 'src/main.silk'), 'pub fn main() -> i32 { return 0 }\n')
    const legacy = yield* invoke(silk, ['pack', '--stdlib', standardLibrary], oldManifest, environment)
    assert.equal(legacy.status, 2, legacy.stderr)

    // A library with no executables in its build plan reports no executables with exit status 1.
    const libPkg = join(directory, 'binary/lib-pkg')
    yield* fs.makeDirectory(join(libPkg, 'src'), { recursive: true })
    yield* fs.writeFileString(join(libPkg, 'silk.toml'), `[package]\nname = "libpkg"\nversion = "1.0.0"\nsilk-version = "${releasePin}"\nexports = ["lib"]\n`)
    yield* fs.writeFileString(join(libPkg, 'src/lib.silk'), 'pub const VALUE: i32 = 1\n')
    const libPack = yield* invoke(silk, ['pack', '--bin', '--output', join(directory, 'binary/lib-out'), '--stdlib', standardLibrary], libPkg, environment, 120_000)
    assert.equal(libPack.status, 1, 'packing binaries for a library should fail')
    assert.match(libPack.stderr, /no executables in build plan/)

    // A failing `tasks.silk` `Plan` surfaces its task error without claiming "no executables".
    const brokenPlan = join(directory, 'binary/broken-plan')
    yield* fs.makeDirectory(join(brokenPlan, 'src'), { recursive: true })
    yield* fs.writeFileString(join(brokenPlan, 'silk.toml'), `[package]\nname = "broken"\nversion = "1.0.0"\nsilk-version = "${releasePin}"\n`)
    yield* fs.writeFileString(join(brokenPlan, 'src/main.silk'), 'pub fn main() -> i32 { return 0 }\n')
    yield* fs.writeFileString(
      join(brokenPlan, 'src/tasks.silk'),
      [
        'import silk.build.options { Options }',
        'import silk.cli.command { Command, CommandLine }',
        'import silk.cli.task { Task, TaskError, TaskSet }',
        'import silk.system.host_input { HostInput }',
        'import silk.mem.allocator { Allocator, OutOfMemoryError }',
        'import silk.system.child_process { ChildProcess }',
        'import silk.system.filesystem { FileSystem }',
        'union Tasks { Plan { pub options: Options } }',
        'impl CommandLine for Tasks {',
        '  static fn command() -> Command<Tasks> {',
        '    return Command<Tasks>.make("tasks", "Broken") |> Command.variant("Plan", "Plan") |> Command.flatten("options")',
        '  }',
        '}',
        'impl TaskSet for Tasks {',
        '  effect fn perform(self: Tasks) -> () ! TaskError | OutOfMemoryError ? &mut HostInput | &mut Allocator | &mut ChildProcess | &mut FileSystem {',
        '    drop self',
        '    run Task.abort("plan intentionally failed")',
        '  }',
        '}',
        'pub effect fn main() -> i32 ? &mut HostInput { return run Task.main<Tasks>() }',
        '',
      ].join('\n'),
    )
    const failedPlan = yield* invoke(silk, ['pack', '--bin', '--output', join(directory, 'binary/broken-out'), '--stdlib', standardLibrary], brokenPlan, environment, 120_000)
    assert.notEqual(failedPlan.status, 0)
    assert.match(failedPlan.stderr, /plan intentionally failed/)
    assert.ok(!failedPlan.stderr.includes('no executables in build plan'), failedPlan.stderr)

    // A symlinked `build.silk` is refused when packing the source archive.
    const symlinkBuild = join(directory, 'binary/symlink-build')
    yield* fs.makeDirectory(join(symlinkBuild, 'src'), { recursive: true })
    yield* fs.writeFileString(join(symlinkBuild, 'silk.toml'), `[package]\nname = "sym"\nversion = "1.0.0"\nsilk-version = "${releasePin}"\nexports = ["lib"]\n`)
    yield* fs.writeFileString(join(symlinkBuild, 'src/lib.silk'), 'pub const VALUE: i32 = 1\n')
    yield* fs.writeFileString(join(directory, 'binary/real-build.silk'), 'import silk.build.plan { Plan }\npub const PLAN: Plan = Plan.empty()\n')
    yield* fs.symlink(join(directory, 'binary/real-build.silk'), join(symlinkBuild, 'build.silk'))
    const refusedSym = yield* invoke(silk, ['pack', '--stdlib', standardLibrary], symlinkBuild, environment)
    assert.equal(refusedSym.status, 1, refusedSym.stderr)
    assert.match(refusedSym.stderr, /build\.silk is a symbolic link/)
  }
  {
    // `init --template` copies one directory of a GitHub repository, here served from local
    // repositories through git's `insteadOf`, runs its [[post-init]] entries and drops them from the
    // new manifest. A one-segment template is a directory of silk-lang/examples.
    const served = join(directory, 'templates/served')
    const home = join(directory, 'templates/home')
    const silkHome = join(directory, 'templates/silk-home')
    const work = join(directory, 'templates/work')
    const examples = join(served, 'silk-lang/examples.git')
    yield* fs.makeDirectory(join(examples, 'ui/src'), { recursive: true })
    yield* fs.makeDirectory(join(examples, 'ui/scripts'), { recursive: true })
    yield* fs.makeDirectory(join(examples, 'broken'), { recursive: true })
    yield* fs.makeDirectory(home, { recursive: true })
    yield* fs.makeDirectory(work, { recursive: true })
    yield* fs.writeFileString(
      join(home, '.gitconfig'),
      `[url "${pathToFileURL(served).href}/"]\n\tinsteadOf = https://github.com/\n`,
    )
    yield* fs.writeFileString(
      join(examples, 'ui/silk.toml'),
      '[package]\nname = "ui"\nversion = "0.1.0"\nsilk-version = "0.0.1"\ndescription = "A window"\n\n' +
        "[[post-init]]\nrun = ['sh', '-c', 'echo \"plain $# $SILK_VERSION $PATH\"']\n\n" +
        '[[post-init]]\nrun = ["scripts/post-init.sh", "ready"]\narguments = true\n\n' +
        '[[template.next-steps]]\nrun = "silk task dev"\ndescription = "start the dev server"\n\n' +
        '[[template.next-steps]]\nrun = "silk task build --release"\n',
    )
    // A library template without [template] suggests `silk test`; `next-steps = []` suggests nothing.
    yield* fs.makeDirectory(join(examples, 'library/src'), { recursive: true })
    yield* fs.writeFileString(
      join(examples, 'library/silk.toml'),
      '[package]\nname = "library"\nversion = "0.1.0"\nexports = ["lib"]\n',
    )
    yield* fs.writeFileString(join(examples, 'library/src/lib.silk'), 'pub fn seven() -> i32 {\n  return 7\n}\n')
    yield* fs.makeDirectory(join(examples, 'quiet/src'), { recursive: true })
    yield* fs.writeFileString(join(examples, 'quiet/silk.toml'), '[package]\nname = "quiet"\n\n[template]\nnext-steps = []\n')
    yield* fs.writeFileString(join(examples, 'quiet/src/main.silk'), 'pub fn main() -> i32 {\n  return 0\n}\n')
    yield* fs.makeDirectory(join(examples, 'garbled'), { recursive: true })
    yield* fs.writeFileString(join(examples, 'garbled/silk.toml'), '[package]\nname = "garbled"\n\n[template]\nnext-steps = [{ run = "silk run" }, "silk test"]\n')
    yield* fs.writeFileString(join(examples, 'ui/src/main.silk'), 'pub fn main() -> i32 {\n  return 7\n}\n')
    yield* fs.writeFileString(
      join(examples, 'ui/scripts/post-init.sh'),
      '#!/bin/sh\ngrep -q post-init silk.toml && exit 4\necho "post-init $*"\nrm scripts/post-init.sh\n',
    )
    yield* fs.chmod(join(examples, 'ui/scripts/post-init.sh'), 0o755)
    // An entry that reaches outside the new project, which the sandbox refuses.
    yield* fs.makeDirectory(join(examples, 'escape'), { recursive: true })
    yield* fs.writeFileString(
      join(examples, 'escape/silk.toml'),
      `[package]\nname = "escape"\n\n[[post-init]]\nrun = ["sh", "-c", "touch '${join(work, 'escaped')}' || exit 5; cat '${join(home, '.gitconfig')}'"]\n`,
    )
    yield* fs.writeFileString(
      join(examples, 'broken/silk.toml'),
      '[package]\nname = "broken"\n\n[[post-init]]\nrun = ["sh", "-c", "touch made; exit 3"]\n',
    )
    const git = (args: ReadonlyArray<string>) => {
      const ran = spawnSync('git', ['-C', examples, ...args], { encoding: 'utf8' })
      assert.equal(ran.status, 0, ran.stderr)
      return ran.stdout.trim()
    }
    git(['init', '--quiet'])
    git(['add', '.'])
    git(['-c', 'user.name=Silk', '-c', 'user.email=silk@example.com', '-c', 'commit.gpgsign=false', 'commit', '--quiet', '-m', 'templates'])
    git(['tag', 'v1'])
    const commit = git(['rev-parse', 'HEAD'])
    // [[post-init]] entries run in the build tool sandbox; a host without one runs them only with
    // --unsandboxed-post-init.
    const templateEnvironment = { ...process.env, HOME: home, SILK_HOME: silkHome, XDG_CONFIG_HOME: join(home, '.config') }
    const templated = (args: ReadonlyArray<string>, cwd = work) =>
      landlockNet || args[0] === '-l' || args[0] === '--list'
        ? invoke(silk, ['init', ...args], cwd, templateEnvironment)
        : invoke(silk, ['init', args[0], '--unsandboxed-post-init', ...args.slice(1)], cwd, { ...templateEnvironment, SILK_NO_TOOL_SANDBOX: '1' })
    const official = yield* templated(['app', '-t', 'ui', '--', '--dark', 'two words'])
    assert.equal(official.status, 0, official.stderr)
    // Every entry sees the compiler's release in SILK_VERSION and gets only its own arguments; one
    // that sets `arguments = true` also gets the ones after `--`. A sandboxed entry sees a fixed PATH.
    assert.match(official.stdout, landlockNet ? /^plain 0 \d+\.\d+\.\d+\S* \/usr\/local\/bin:\/usr\/bin:\/bin\n/ : /^plain 0 \d+\.\d+\.\d+\S* /)
    // The official example is named by its directory, with its commit shortened; a step's
    // description is lined up beside its command, and a step without one is printed alone.
    assert.match(official.stdout, /\npost-init ready --dark two words\n  Created app from the ui template \([0-9a-f]{7}\)\n\n  Next steps:\n    cd app\n    silk task dev   start the dev server\n    silk task build --release\n$/)
    assert.equal(official.stdout.includes(`(${commit.slice(0, 7)})`), true, official.stdout)
    const manifest = yield* fs.readFileString(join(work, 'app/silk.toml'))
    assert.match(manifest, /^\[package\]\nname = "app"\nversion = "0\.1\.0"\nsilk-version = "[^"]+"\n$/)
    assert.equal(manifest.includes('0.0.1'), false, manifest)
    assert.equal(yield* fs.readFileString(join(work, 'app/.gitignore')), '/build/\n/silk.local.toml\n')
    assert.equal(yield* fs.exists(join(work, 'app/scripts/post-init.sh')), false)
    assert.deepEqual(readdirSync(join(silkHome, 'git')), [], 'a template scratch directory was left behind')
    const ran = yield* invoke(silk, ['run', '--stdlib', standardLibrary], join(work, 'app'), { ...process.env, SILK_CLANG: clang })
    assert.equal(ran.status, 7, ran.stderr)
    // `cd` names the project relative to the working directory, quoted when the shell needs it, and
    // is left out for a project created in the working directory.
    const library = yield* templated(['odd place/lib', '-t', 'library', '--name', 'lib'])
    assert.equal(library.status, 0, library.stderr)
    assert.match(library.stdout, /^  Created odd place\/lib from the library template \([0-9a-f]{7}\)\n\n  Next steps:\n    cd 'odd place\/lib'\n    silk test   run its tests\n$/)
    yield* fs.makeDirectory(join(work, 'here'), { recursive: true })
    const here = yield* templated(['.', '-t', 'library'], join(work, 'here'))
    assert.equal(here.status, 0, here.stderr)
    assert.match(here.stdout, /^  Created here from the library template \([0-9a-f]{7}\)\n\n  Next steps:\n    silk test   run its tests\n$/)
    const quiet = yield* templated(['quiet', '-t', 'quiet'])
    assert.equal(quiet.status, 0, quiet.stderr)
    assert.match(quiet.stdout, /^  Created quiet from the quiet template \([0-9a-f]{7}\)\n$/)
    assert.equal(yield* fs.readFileString(join(work, 'quiet/silk.toml')), `[package]\nname = "quiet"\nsilk-version = "${(yield* fs.readFileString(join(work, 'app/silk.toml'))).match(/silk-version = "([^"]+)"/)![1]}"\n`)
    const garbled = yield* templated(['garbled', '-t', 'garbled'])
    assert.equal(garbled.status, 1, garbled.stderr)
    assert.match(garbled.stderr, /^The template's silk\.toml is invalid: \[template\]\.next-steps\[1\]: /)
    assert.equal(yield* fs.exists(join(work, 'garbled')), false)
    // The full spelling with a tag, and a name; the template's own manifest never names the project.
    const tagged = yield* templated(['named', '-t', 'silk-lang/examples/ui@v1', '--name', 'other'])
    assert.equal(tagged.status, 0, tagged.stderr)
    assert.match(yield* fs.readFileString(join(work, 'named/silk.toml')), /name = "other"/)
    // Initialization never overwrites a file, and a failing entry removes everything it created.
    yield* fs.makeDirectory(join(work, 'taken/src'), { recursive: true })
    yield* fs.writeFileString(join(work, 'taken/src/main.silk'), 'kept\n')
    const collision = yield* templated(['taken', '-t', 'ui'])
    assert.equal(collision.status, 2, collision.stderr)
    assert.match(collision.stderr, /Refusing to overwrite existing project file \S+taken\/src\/main\.silk\n/)
    assert.deepEqual(readdirSync(join(work, 'taken')).sort(), ['src'])
    assert.equal(yield* fs.readFileString(join(work, 'taken/src/main.silk')), 'kept\n')
    // Arguments no entry takes are refused before anything is written.
    const unwanted = yield* templated(['unwanted', '-t', 'broken', '--', 'extra'])
    assert.equal(unwanted.status, 1, unwanted.stderr)
    assert.match(unwanted.stderr, /Template silk-lang\/examples\/broken takes no arguments after `--`: no \[\[post-init\]\] entry of its silk\.toml sets `arguments = true`\n/)
    assert.equal(yield* fs.exists(join(work, 'unwanted')), false)
    if (landlockNet) {
      const escaping = yield* templated(['escaping', '-t', 'escape'])
      assert.equal(escaping.status, 1, escaping.stderr)
      assert.match(escaping.stderr, /failed with status 5\nsilk: the template's \[\[post-init\]\] entry failed, so the project was removed\n/)
      assert.equal(yield* fs.exists(join(work, 'escaped')), false, 'a post-init entry wrote outside the new project')
      assert.equal(yield* fs.exists(join(work, 'escaping')), false)
    } else {
      const warned = yield* templated(['warned', '-t', 'ui'])
      assert.equal(warned.status, 0, warned.stderr)
      assert.match(warned.stderr, /silk: warning: running the template's \[\[post-init\]\] entries without a sandbox \(--unsandboxed-post-init\)\n/)
    }
    const refusedHost = yield* invoke(silk, ['init', 'nosandbox', '-t', 'ui'], work, { ...templateEnvironment, SILK_NO_TOOL_SANDBOX: '1' })
    assert.equal(refusedHost.status, 1, refusedHost.stderr)
    assert.match(refusedHost.stderr, /Template silk-lang\/examples\/ui has \[\[post-init\]\] entries, and this host has no sandbox to run them in .*add --unsandboxed-post-init to run them with your full access\n/)
    assert.equal(yield* fs.exists(join(work, 'nosandbox')), false)
    const failing = yield* templated(['failing', '-t', 'broken'])
    assert.equal(failing.status, 1, failing.stderr)
    assert.match(failing.stderr, /silk: sh -c touch made; exit 3 failed with status 3\nsilk: the template's \[\[post-init\]\] entry failed, so the project was removed\n/)
    assert.equal(yield* fs.exists(join(work, 'failing')), false)
    const missing = yield* templated(['missing', '-t', 'silk-lang/examples/absent@v1'])
    assert.equal(missing.status, 1, missing.stderr)
    assert.match(missing.stderr, /Template silk-lang\/examples\/absent@v1 names no directory of its repository/)
    const rootless = yield* templated(['rootless', '-t', 'silk-lang/examples'])
    assert.equal(rootless.status, 1, rootless.stderr)
    assert.match(rootless.stderr, /Template silk-lang\/examples has no silk\.toml/)
    // `--list` names each directory with a silk.toml by what `--template` takes, with its description.
    const listed = yield* templated(['-l'])
    assert.equal(listed.status, 0, listed.stderr)
    assert.match(listed.stdout, /^Templates in silk-lang\/examples \([0-9a-f]{40}\):\n  broken\n  escape\n  garbled\n  library\n  quiet\n  ui       A window\nCreate a project from one with `silk init <path> --template <name>`\n$/)
    const listedFull = yield* templated(['--list', 'silk-lang/examples/ui@v1'])
    assert.equal(listedFull.status, 0, listedFull.stderr)
    assert.match(listedFull.stdout, /\n  ui@v1  A window\n/)
    // Without a template, a package is the official `default` template; a fetch that fails says why
    // and how to create a project offline.
    const defaulted = yield* templated(['plain'])
    assert.equal(defaulted.status, 1, defaulted.stderr)
    assert.match(defaulted.stderr, /^Template silk-lang\/examples\/default names no directory of its repository; `silk init --list` shows the official templates\n$/)
    const unreachable = yield* invoke(silk, ['init', 'offline', '-t', 'nobody/nothing'], work, { ...process.env, HOME: home, SILK_HOME: silkHome, XDG_CONFIG_HOME: join(home, '.config') })
    assert.equal(unreachable.status, 1, unreachable.stderr)
    assert.match(unreachable.stderr, /^Cannot fetch template nobody\/nothing: git fetch failed: .+\nCheck the template's name and your network connection, or add `-t minimal` to create a minimal project offline\n$/)
    assert.equal(yield* fs.exists(join(work, 'offline')), false)
    const malformed = yield* templated(['bad', '-t', 'silk-lang/examples@a..b'])
    assert.equal(malformed.status, 2, malformed.stderr)
    assert.match(malformed.stderr, /Template revision `a\.\.b` must be a branch, a tag or a full commit hash/)
  }
  // A workspace member builds against a sibling member by path and shares the workspace's output.
  const workspace = join(directory, 'workspace')
  yield* fs.makeDirectory(join(workspace, 'app'), { recursive: true })
  yield* fs.makeDirectory(join(workspace, 'libs/math'), { recursive: true })
  yield* fs.writeFileString(
    join(workspace, 'silk.toml'),
    '[workspace]\nmembers = ["app", "libs/*"]\n',
  )
  yield* fs.writeFileString(
    join(workspace, 'libs/math/silk.toml'),
    '[package]\nname = "math"\nversion = "0.1.0"\nsource = "."\nexports = ["twice"]\nsilk-version = "0.0.0"\n',
  )
  yield* fs.writeFileString(
    join(workspace, 'libs/math/twice.silk'),
    'pub fn twice(value: i32) -> i32 {\n  return value * 2\n}\n',
  )
  yield* fs.writeFileString(
    join(workspace, 'app/silk.toml'),
    '[package]\nname = "workspace-app"\nversion = "0.1.0"\nsource = "."\nsilk-version = "0.0.0"\n\n[dependencies]\nmath = { path = "../libs/math" }\n',
  )
  yield* fs.writeFileString(
    join(workspace, 'app/main.silk'),
    'import math.twice { twice }\n\npub fn main() -> i32 {\n  return twice(4)\n}\n',
  )
  const member = yield* invoke(silk, ['run', '--stdlib', standardLibrary], join(workspace, 'app'), {
    ...process.env,
    SILK_CLANG: clang,
  })
  assert.equal(member.status, 8, member.stderr)
  assert.equal(
    yield* fs.exists(join(workspace, 'build')),
    true,
    'members share the workspace output',
  )
  assert.equal(yield* fs.exists(join(workspace, 'app/build')), false)
  // From the workspace root, `run` runs the one member that has an executable root.
  const virtualRoot = yield* invoke(silk, ['run', '--stdlib', standardLibrary], workspace, {
    ...process.env,
    SILK_CLANG: clang,
  })
  assert.equal(virtualRoot.status, 8, virtualRoot.stderr)
  assert.doesNotMatch(virtualRoot.stderr, /Skipping math/)
  yield* fs.makeDirectory(join(workspace, 'libs/empty'), { recursive: true })
  const unmanifested = yield* invoke(
    silk,
    ['run', '--stdlib', standardLibrary],
    join(workspace, 'app'),
    { ...process.env, SILK_CLANG: sentinel },
  )
  assert.notEqual(unmanifested.status, 0, 'a member without a manifest was accepted')
  assert.match(unmanifested.stderr, /libs\/empty` names a directory without a silk\.toml/)
  // A package the workspace does not list keeps its own output, and the workspace's broken
  // entries are not its concern.
  yield* fs.makeDirectory(join(workspace, 'tool'), { recursive: true })
  yield* fs.writeFileString(
    join(workspace, 'tool/silk.toml'),
    '[package]\nname = "tool"\nversion = "0.1.0"\nsource = "."\nsilk-version = "0.0.0"\n',
  )
  yield* fs.writeFileString(
    join(workspace, 'tool/main.silk'),
    'pub fn main() -> i32 {\n  return 3\n}\n',
  )
  const outsider = yield* invoke(
    silk,
    ['run', '--stdlib', standardLibrary],
    join(workspace, 'tool'),
    {
      ...process.env,
      SILK_CLANG: clang,
    },
  )
  assert.equal(outsider.status, 3, outsider.stderr)
  assert.equal(yield* fs.exists(join(workspace, 'tool/build')), true)
  assert.equal(yield* fs.exists(marker), false)
  // `init --workspace`, `init` inside it and `add` assemble a workspace from the command line, and
  // the building commands run over its members from the workspace root.
  const managed = join(directory, 'managed')
  const withClang = { ...process.env, SILK_CLANG: clang }
  const managedRoot = yield* invoke(silk, ['init', '--workspace', 'managed'], directory)
  assert.equal(managedRoot.status, 0, managedRoot.stderr)
  // A new workspace has one starter executable member, so it builds and runs at once.
  assert.equal(
    yield* fs.readFileString(join(managed, 'silk.toml')),
    `[workspace]\nmembers = ["app"]\nsilk-version = "${reportedVersion}"\n`,
  )
  assert.equal(managedRoot.stdout, '  Created workspace managed with package app\n\n  Next steps:\n    cd managed\n    silk dev   run it, and run it again when you change it\n')
  assert.equal(yield* fs.exists(join(managed, 'app/src/main.silk')), true)
  assert.equal(yield* fs.exists(join(managed, 'app/.gitignore')), false)
  const starterRun = yield* invoke(silk, ['run', '--stdlib', standardLibrary], managed, withClang)
  assert.equal(starterRun.status, 0, starterRun.stderr)
  assert.match(starterRun.stdout, /Hello, world!/)
  const namedRoot = yield* invoke(silk, ['init', '--workspace', 'named', '--name', 'store'], directory)
  assert.equal(namedRoot.status, 0, namedRoot.stderr)
  assert.equal(
    yield* fs.readFileString(join(directory, 'named/silk.toml')),
    `[workspace]\nmembers = ["store"]\nsilk-version = "${reportedVersion}"\n`,
  )
  assert.match(yield* fs.readFileString(join(directory, 'named/store/silk.toml')), /^name = "store"$/m)
  // The rest of this test assembles its members by hand.
  yield* fs.remove(join(managed, 'app'), { recursive: true })
  yield* fs.remove(join(managed, 'build'), { recursive: true })
  yield* fs.writeFileString(join(managed, 'silk.toml'), '[workspace]\nmembers = []\n')
  const hello = yield* invoke(silk, ['init', 'apps/hello', '-t', 'minimal'], managed)
  assert.equal(hello.status, 0, hello.stderr)
  assert.match(hello.stdout, /^  Created apps\/hello from the minimal template\n  Added apps\/hello to the managed workspace\n\n/)
  const greeting = yield* invoke(silk, ['init', '--lib', 'libs/greeting'], managed)
  assert.equal(greeting.status, 0, greeting.stderr)
  assert.equal(greeting.stdout, '  Created library libs/greeting\n  Added libs/greeting to the managed workspace\n\n  Next steps:\n    cd libs/greeting\n    silk test   run its tests\n')
  assert.equal(
    yield* fs.readFileString(join(managed, 'silk.toml')),
    '[workspace]\nmembers = ["apps/hello", "libs/greeting"]\n',
  )
  // Members build into the workspace's output directory, which only the workspace ignores.
  assert.equal(yield* fs.exists(join(managed, '.gitignore')), true)
  assert.equal(yield* fs.exists(join(managed, 'apps/hello/.gitignore')), false)
  const added = yield* invoke(silk, ['add', '../../libs/greeting'], join(managed, 'apps/hello'))
  assert.equal(added.status, 0, added.stderr)
  assert.match(
    yield* fs.readFileString(join(managed, 'apps/hello/silk.toml')),
    /\n\[dependencies\]\ngreeting = \{ path = "\.\.\/\.\.\/libs\/greeting" \}\n$/,
  )
  const again = yield* invoke(silk, ['add', '../../libs/greeting'], join(managed, 'apps/hello'))
  assert.notEqual(again.status, 0, 'a dependency was added twice')
  assert.match(again.stderr, /already has a dependency of that name/)
  const cycle = yield* invoke(silk, ['add', '../../apps/hello'], join(managed, 'libs/greeting'))
  assert.notEqual(cycle.status, 0, 'a dependency cycle was added')
  assert.match(
    cycle.stderr,
    /dependency `hello`: hello@0\.1\.0 already depends on greeting@0\.1\.0, directly or through other packages, so adding it would form a cycle/,
  )
  assert.doesNotMatch(yield* fs.readFileString(join(managed, 'libs/greeting/silk.toml')), /hello/)
  // A workspace is not a dependency; the refusal names its members rather than blaming its manifest.
  const whole = yield* invoke(silk, ['add', '../..'], join(managed, 'libs/greeting'))
  assert.equal(whole.status, 2, whole.stderr)
  assert.match(
    whole.stderr,
    /dependency `\.\.\/\.\.`: it is a workspace; add one of its members: apps\/hello, libs\/greeting/,
  )
  yield* fs.writeFileString(
    join(managed, 'apps/hello/src/main.silk'),
    'import greeting.lib { add }\n\npub fn main() -> i32 {\n  return add(4, 3)\n}\n',
  )
  const managedBuild = yield* invoke(
    silk,
    ['build', '--stdlib', standardLibrary],
    managed,
    withClang,
  )
  assert.equal(managedBuild.status, 0, managedBuild.stderr + managedBuild.stdout)
  // Members build in dependency order, whatever order `members` lists them in.
  // A library member is only checked; it makes no artifact of its own.
  assert.match(managedBuild.stderr, /^Checking greeting \(.*\)\n[\s\S]*^Compiling hello \(/m)
  assert.match(managedBuild.stderr, /^Finished greeting in [^\n]+$/m)
  // Each artifact is named from the working directory, the workspace root here, not its package.
  assert.match(
    managedBuild.stderr,
    new RegExp(`^Finished build/${hostTarget}/dev/hello in `, 'm'),
  )
  assert.doesNotMatch(managedBuild.stderr, /^Finished \.\./m)
  assert.equal(managedBuild.stdout, '')
  const managedRun = yield* invoke(
    silk,
    ['run', '-p', 'hello', '--stdlib', standardLibrary],
    managed,
    withClang,
  )
  assert.equal(managedRun.status, 7, managedRun.stderr)
  // With one executable member, `run` at the root runs it.
  const onlyRunnable = yield* invoke(silk, ['run', '--stdlib', standardLibrary], managed, withClang)
  assert.equal(onlyRunnable.status, 7, onlyRunnable.stderr)
  // `run` reports its build as `build` does, and a failed one ends with its `Failed` line on
  // standard error; standard output is left to the program. The package's tasks program is
  // built first, with the same Clang, so it is the one that fails here.
  const unlinked = yield* invoke(
    silk,
    ['run', '-p', 'hello', '--stdlib', standardLibrary, '--clang', join(managed, 'no-such-clang')],
    managed,
    withClang,
  )
  assert.equal(unlinked.status, 2, unlinked.stderr)
  assert.equal(unlinked.stdout, '')
  assert.match(unlinked.stderr, /^Compiling hello tasks \(/m)
  assert.match(unlinked.stderr, /^  link      failed +[0-9.ms ]+s$/m)
  assert.match(unlinked.stderr, /^Failed hello in /m)
  assert.doesNotMatch(unlinked.stderr + unlinked.stdout, /Run summary/)
  const other = yield* invoke(silk, ['init', 'apps/other', '-t', 'minimal'], managed)
  assert.equal(other.status, 0, other.stderr)
  const unchosen = yield* invoke(silk, ['run', '--stdlib', standardLibrary], managed, {
    ...process.env,
    SILK_CLANG: sentinel,
  })
  assert.notEqual(unchosen.status, 0, 'run picked one of several members')
  assert.match(unchosen.stderr, /pass --package <name>/)
  const managedTest = yield* invoke(
    silk,
    ['test', '-p', 'greeting', '--no-cache', '--stdlib', standardLibrary],
    managed,
    withClang,
  )
  assert.equal(managedTest.status, 0, managedTest.stderr + managedTest.stdout)
  assert.match(managedTest.stdout, /addsTwoNumbers/)
  // A filter passes when it matches a test in any member, even if other members match none.
  const filteredWorkspace = yield* invoke(
    silk,
    ['test', '--workspace', '--filter', 'addsTwo', '--stdlib', standardLibrary],
    managed,
    withClang,
  )
  assert.equal(filteredWorkspace.status, 0, filteredWorkspace.stderr + filteredWorkspace.stdout)
  assert.match(filteredWorkspace.stdout, /addsTwoNumbers/)
  assert.doesNotMatch(filteredWorkspace.stderr, /no tests matched/)
  const unmatchedWorkspace = yield* invoke(
    silk,
    ['test', '--workspace', '--filter', 'no-such-workspace-test', '--stdlib', standardLibrary],
    managed,
    withClang,
  )
  assert.equal(unmatchedWorkspace.status, 1, unmatchedWorkspace.stderr + unmatchedWorkspace.stdout)
  assert.equal((unmatchedWorkspace.stderr.match(/no tests matched/g) ?? []).length, 1)
  const narrowedWorkspace = yield* invoke(
    silk,
    ['test', '--workspace', '--root', 'src/lib.silk', '--stdlib', standardLibrary],
    managed,
    withClang,
  )
  assert.equal(narrowedWorkspace.status, 2, narrowedWorkspace.stderr + narrowedWorkspace.stdout)
  assert.match(narrowedWorkspace.stderr, /pass --package <name>/)
  // From a member directory, `--workspace` selects every member.
  const managedCheck = yield* invoke(
    silk,
    ['check', '--workspace', '--stdlib', standardLibrary],
    join(managed, 'apps/hello'),
  )
  assert.equal(managedCheck.status, 0, managedCheck.stderr + managedCheck.stdout)
  assert.match(managedCheck.stderr, /^Finished 3 packages in /m)
  const unknownMember = yield* invoke(
    silk,
    ['build', '-p', 'nope', '--stdlib', standardLibrary],
    managed,
  )
  assert.notEqual(unknownMember.status, 0, 'an unknown member was selected')
  assert.match(
    unknownMember.stderr,
    /has no package named `nope`\nsilk: its members are: greeting, hello, other\n/,
  )
  // An imported dependency cycle fails its members; the others still run and the workspace's
  // final line is still written. An unused manifest pin does not enter the compilation graph.
  const greetingManifest = join(managed, 'libs/greeting/silk.toml')
  const acyclic = yield* fs.readFileString(greetingManifest)
  const greetingLibrary = join(managed, 'libs/greeting/src/lib.silk')
  const greetingSource = yield* fs.readFileString(greetingLibrary)
  yield* fs.writeFileString(
    greetingManifest,
    `${acyclic}\n[dependencies]\nhello = { path = "../../apps/hello" }\n`,
  )
  yield* fs.writeFileString(greetingLibrary, `import hello.main\n${greetingSource}`)
  const cyclic = yield* invoke(silk, ['check', '--stdlib', standardLibrary], managed)
  assert.notEqual(cyclic.status, 0, 'a dependency cycle was checked')
  assert.match(cyclic.stderr, /form a cycle/)
  assert.match(cyclic.stderr, /^Checking other \(/m)
  assert.match(cyclic.stderr, /^Failed 2 of 3 packages in [^\n]*\n$/m)
  yield* fs.writeFileString(greetingManifest, acyclic)
  yield* fs.writeFileString(greetingLibrary, greetingSource)
  // `format` and `doc` at the root cover every member.
  const managedFormat = yield* invoke(silk, ['format'], managed)
  assert.equal(managedFormat.status, 0, managedFormat.stderr + managedFormat.stdout)
  const managedFormatCheck = yield* invoke(silk, ['format', '--check'], managed)
  assert.equal(managedFormatCheck.status, 0, managedFormatCheck.stderr + managedFormatCheck.stdout)
  const managedDoc = yield* invoke(silk, ['doc', '--stdlib-root', standardLibrary], managed)
  assert.equal(managedDoc.status, 0, managedDoc.stderr + managedDoc.stdout)
  assert.equal(yield* fs.exists(join(managed, 'build/documentation/greeting.json')), true)
  assert.equal(yield* fs.exists(join(managed, 'build/documentation/hello.json')), true)
  // `format .` and `doctest` at the root also cover every member; a member with no examples
  // passes while another has some.
  const managedFormatDot = yield* invoke(silk, ['format', '--check', '.'], managed)
  assert.equal(managedFormatDot.status, 0, managedFormatDot.stderr + managedFormatDot.stdout)
  assert.match(managedFormatDot.stdout, /apps\/hello\/src\/main\.silk: unchanged/)
  assert.match(managedFormatDot.stdout, /libs\/greeting\/src\//)
  yield* fs.writeFileString(
    greetingLibrary,
    greetingSource +
      [
        '',
        '/// Two times `value`.',
        '///',
        '/// ```silk',
        '/// import greeting.lib { twice }',
        '///',
        '/// pub fn main() -> i32 {',
        '///   return twice(2) - 4',
        '/// }',
        '/// ```',
        'pub fn twice(value: i32) -> i32 {',
        '  return value * 2',
        '}',
        '',
      ].join('\n'),
  )
  const managedDoctest = yield* invoke(
    silk,
    ['doctest', '--stdlib-root', standardLibrary],
    managed,
    withClang,
  )
  assert.equal(managedDoctest.status, 0, managedDoctest.stderr + managedDoctest.stdout)
  assert.match(managedDoctest.stdout, /^Package greeting\n[^\n]*libs\/greeting\/src\/lib\.silk:\d+ \(byte \d+\): PASSED\n/m)
  assert.match(managedDoctest.stdout, /^Package hello\n/m)
  const oneFile = yield* invoke(
    silk,
    ['doc', '--stdlib-root', standardLibrary, '--output', 'x.json'],
    managed,
  )
  assert.notEqual(oneFile.status, 0, 'one --output file was written for a whole workspace')
  const dropped = yield* invoke(silk, ['remove', 'greeting'], join(managed, 'apps/hello'))
  assert.equal(dropped.status, 0, dropped.stderr)
  // The emptied [dependencies] table goes with its last entry.
  assert.doesNotMatch(
    yield* fs.readFileString(join(managed, 'apps/hello/silk.toml')),
    /greeting = |\[dependencies\]/,
  )
  const managedClean = yield* invoke(silk, ['clean'], managed)
  assert.equal(managedClean.status, 0, managedClean.stderr)
  assert.equal(yield* fs.exists(join(managed, 'build')), false)
  // A composition retention root keeps a private function from a module nothing imports.
  yield* fs.makeDirectory(join(directory, 'retained/support'), { recursive: true })
  yield* fs.writeFileString(
    join(directory, 'retained/main.silk'),
    'pub fn answer() -> i32 {\n  return 3\n}\n',
  )
  yield* fs.writeFileString(
    join(directory, 'retained/support/start.silk'),
    'import Intrinsic.application\n\nexport "C" fn enter() -> i32 as "main" {\n  return application.answer()\n}\n',
  )
  yield* fs.writeFileString(
    join(directory, 'retained/support/keep.silk'),
    'fn capability() -> i32 {\n  return 7177\n}\n',
  )
  yield* fs.writeFileString(
    join(directory, 'retained/silk.toml'),
    '[package]\nname = "retained"\nversion = "0.1.0"\nsource = "."\nsilk-version = "0.0.0"\n\n[unstable]\ncomposition = { runtimes = [{ name = "start", module = "support/start" }], defaults = ["start"], retention = [{ module = "support/keep", declaration = "capability" }] }\n',
  )
  const retainedIr = yield* compileSettings(join(directory, 'retained'), 'retained', '[settings]\nemit = "llvm-ir"\n')
  assert.equal(retainedIr.status, 0, retainedIr.stderr)
  const retainedText = yield* fs.readFileString(compilationPath(join(directory, 'retained'), 'retained'))
  assert.match(retainedText, /i32 7177/)
  assert.match(
    retainedText,
    /^@llvm\.used = appending global \[1 x ptr\] \[ptr @[^\]]+\], section "llvm\.metadata"$/m,
  )
  // A `none` runtime request selects no hosted start: the application's own C `main` is the entry.
  yield* fs.makeDirectory(join(directory, 'bare'), { recursive: true })
  yield* fs.writeFileString(
    join(directory, 'bare/main.silk'),
    'export "C" fn start() -> i32 as "main" {\n  return 6\n}\n',
  )
  yield* fs.writeFileString(
    join(directory, 'bare/silk.toml'),
    '[package]\nname = "bare"\nversion = "0.1.0"\nsource = "."\nsilk-version = "0.0.0"\n',
  )
  const bare = yield* compileSettings(join(directory, 'bare'), 'bare', '[settings.profile]\nruntime = "none"\n')

  assert.equal(bare.status, 0, bare.stderr)
  const bareRun = yield* invoke(compilationPath(join(directory, 'bare'), 'bare'), [], directory)
  assert.equal(bareRun.status, 6, bareRun.stderr)
  // Check mode must not rewrite drift; formatting fixes intact inputs without damaging rejected ones.
  const formatting = join(directory, 'formatting')
  yield* fs.makeDirectory(join(formatting, 'src'), { recursive: true })
  yield* fs.writeFileString(
    join(formatting, 'silk.toml'),
    '[package]\nname = "formatting"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n',
  )
  yield* fs.writeFileString(join(formatting, 'src/a.silk'), 'pub fn a() -> i32 {\n  return 1\n}\n')
  yield* fs.writeFileString(join(formatting, 'src/b.silk'), 'pub fn b()->i32{return 2}\n')
  yield* fs.writeFileString(join(formatting, 'src/c.silk'), 'pub fn c( {\n')
  const formatChecked = yield* invoke(silk, ['format', '--check'], formatting)
  assert.equal(formatChecked.status, 1, formatChecked.stderr)
  assert.equal(
    yield* fs.readFileString(join(formatting, 'src/b.silk')),
    'pub fn b()->i32{return 2}\n',
  )
  const rewritten = yield* invoke(silk, ['format'], formatting)
  assert.equal(rewritten.status, 1, rewritten.stderr)
  assert.equal(
    yield* fs.readFileString(join(formatting, 'src/b.silk')),
    'pub fn b() -> i32 {\n  return 2\n}\n',
  )
  assert.equal(yield* fs.readFileString(join(formatting, 'src/c.silk')), 'pub fn c( {\n')
  const cleanedByPath = yield* invoke(silk, ['clean', '--manifest-path', manifest], directory)
  assert.equal(cleanedByPath.status, 0, cleanedByPath.stderr)
  assert.equal(yield* fs.exists(join(directory, 'greeting/build')), false)
  // Dependency paths and source files may go through symbolic links, as /tmp does on macOS.
  const throughLinks = join(directory, 'through-links')
  yield* fs.makeDirectory(join(throughLinks, 'real/shared/src'), { recursive: true })
  yield* fs.makeDirectory(join(throughLinks, 'app/src'), { recursive: true })
  yield* fs.writeFileString(
    join(throughLinks, 'real/shared/silk.toml'),
    '[package]\nname = "shared"\nversion = "0.1.0"\nsource = "src"\nexports = ["numbers"]\nsilk-version = "0.0.0"\n',
  )
  yield* fs.writeFileString(
    join(throughLinks, 'real/shared/src/numbers.silk'),
    'pub fn six() -> i32 { return 6 }\n',
  )
  yield* fs.writeFileString(
    join(throughLinks, 'real/helper.silk'),
    'pub fn one() -> i32 { return 1 }\n',
  )
  yield* fs.symlink('real', join(throughLinks, 'via'))
  yield* fs.symlink('../../real/helper.silk', join(throughLinks, 'app/src/helper.silk'))
  yield* fs.writeFileString(
    join(throughLinks, 'app/silk.toml'),
    '[package]\nname = "app"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n\n[dependencies]\nshared = { path = "../via/shared" }\n',
  )
  yield* fs.writeFileString(
    join(throughLinks, 'app/src/main.silk'),
    'import helper { one }\nimport shared.numbers { six }\npub fn main() -> i32 { return one() + six() }\n',
  )
  const linkedRun = yield* invoke(
    silk,
    ['run', '--stdlib', standardLibrary],
    join(throughLinks, 'app'),
    { ...process.env, SILK_CLANG: clang },
  )
  assert.equal(linkedRun.status, 7, linkedRun.stderr)
  // An output path may go through symbolic links too: a relative one, an absolute one, and a
  // chain of them. A link that loops is reported instead of followed forever.
  yield* fs.symlink(join(throughLinks, 'real'), join(throughLinks, 'absolute'))
  yield* fs.symlink('via', join(throughLinks, 'chain'))
  for (const output of ['via/linked', 'absolute/absolute', 'chain/chained']) {
    const built = yield* compileSettings(join(throughLinks, 'app'), basename(output), '',
      { ...process.env, SILK_CLANG: clang }, 'executable', join(throughLinks, output))
    assert.equal(built.status, 0, built.stderr)
    const ran = yield* invoke(join(throughLinks, 'real', basename(output)), [], throughLinks)
    assert.equal(ran.status, 7, ran.stderr)
  }
  yield* fs.symlink('loop', join(throughLinks, 'loop'))
  const looped = yield* compileSettings(join(throughLinks, 'app'), 'looped', '',
    { ...process.env, SILK_CLANG: clang }, 'executable', join(throughLinks, 'loop/program'))
  assert.equal(looped.status, 1, looped.stderr)
  assert.match(looped.stderr, /^silk: cannot create temporary directory: invalid path\n$/)
  // Cleaning removes a link in the build directory itself, never what it points to.
  yield* fs.symlink('../../real', join(throughLinks, 'app/build/escape'))
  const cleanedLinks = yield* invoke(silk, ['clean'], join(throughLinks, 'app'))
  assert.equal(cleanedLinks.status, 0, cleanedLinks.stderr)
  assert.equal(yield* fs.exists(join(throughLinks, 'app/build')), false)
  assert.equal(yield* fs.exists(join(throughLinks, 'real/helper.silk')), true)
  // A link to a missing source file is a missing module, as the file it names is missing.
  yield* fs.symlink('../../real/missing.silk', join(throughLinks, 'app/src/gone.silk'))
  yield* fs.writeFileString(
    join(throughLinks, 'app/src/main.silk'),
    'import gone { x }\npub fn main() -> i32 { return 0 }\n',
  )
  const dangling = yield* invoke(
    silk,
    ['check', '--stdlib', standardLibrary],
    join(throughLinks, 'app'),
  )
  assert.equal(dangling.status, 1, dangling.stderr)
  assert.match(dangling.stderr, /error\[MOD0001\] Unknown module gone$/m)
  // Two commands that build one package at once keep their intermediate files apart, and the
  // run finds a whole executable however the other command's link is going.
  const together = join(directory, 'together')
  yield* fs.makeDirectory(join(together, 'src'), { recursive: true })
  yield* fs.writeFileString(
    join(together, 'silk.toml'),
    '[package]\nname = "together"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n',
  )
  yield* fs.writeFileString(join(together, 'src/main.silk'), 'pub fn main() -> i32 { return 5 }\n')
  const started = (args: ReadonlyArray<string>) =>
    new Promise<{ status: number | null; stderr: string }>((settle) => {
      const child = spawn(silk, [...args, '--stdlib', standardLibrary], {
        cwd: together,
        env: { ...process.env, SILK_CLANG: clang },
      })
      let stderr = ''
      child.stderr.on('data', (chunk) => (stderr += chunk))
      child.on('close', (status) => {
        settleCaches(together)
        settle({ status, stderr })
      })
    })
  for (let round = 0; round < 4; round += 1) {
    yield* fs.remove(join(together, 'build'), { recursive: true, force: true })
    const [built, ran] = yield* Effect.promise(() =>
      Promise.all([started(['build']), started(['run', '--quiet'])]),
    )
    assert.equal(built.status, 0, built.stderr)
    assert.equal(ran.status, 5, ran.stderr)
  }
  const leftover = yield* fs.readDirectory(join(together, 'build', hostTarget, 'dev'))
  assert.deepEqual(leftover.filter((name) => name.startsWith('.silk-')), [])
  // An object form needs no `main` and no runtime: the application's C exports are its roots.
  const library = join(directory, 'library')
  yield* fs.makeDirectory(join(library, 'src'), { recursive: true })
  yield* fs.writeFileString(
    join(library, 'src/lib.silk'),
    'fn helper(value: i32) -> i32 { return value + unsafe offset() }\n' +
      'unsafe extern "C" fn offset() -> i32\n' +
      'pub fn unrelated() -> i32 { return 99 }\n' +
      'export "C" fn answer(value: i32) -> i32 as "silk_answer" { return helper(value) }\n',
  )
  yield* fs.writeFileString(join(library, 'offset.c'), 'int offset(void) { return 1; }\n')
  yield* fs.writeFileString(
    join(library, 'consumer.c'),
    'int silk_answer(int value);\nint main(void) { return silk_answer(41) == 42 ? 0 : 1; }\n',
  )
  yield* fs.writeFileString(join(library, 'silk.toml'),
    '[package]\nname = "library"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n')
  const tools = dirname(clang)
  const inspect = Effect.fnUntraced(function* (object: string) {
    const header = yield* invoke(join(tools, 'llvm-readobj'), ['--file-header', object], library)
    assert.equal(header.status, 0, header.stderr)
    const symbols = yield* invoke(join(tools, 'llvm-nm'), ['--defined-only', object], library)
    assert.equal(symbols.status, 0, symbols.stderr)
    return { header: header.stdout, symbols: symbols.stdout.split('\n') }
  })
  const exported = (symbols: ReadonlyArray<string>, name: string) =>
    symbols.some((line) => / T _?(\S+)$/.exec(line)?.[1] === name)
  const compiledHelper = yield* invoke(clang, ['-c', '-fPIC', 'offset.c', '-o', 'offset.o'], library)
  assert.equal(compiledHelper.status, 0, compiledHelper.stderr)
  const linkedObject = `[settings.native]\nlink = [{ kind = "object", value = ${encodeJson(join(library, 'offset.o'))}, weak = false, needed = false }]\n`
  const libraryBuild = Effect.fnUntraced(function* (
    name: string, artifact: string, settings = '[settings.profile]\n',
    env: NodeJS.ProcessEnv = { ...process.env, SILK_CLANG: clang },
  ) {
    const built = yield* compileSettings(library, name, settings, env, artifact)
    if (built.status === 0) yield* fs.copyFile(compilationPath(library, name), join(library, name))
    return built
  })
  const object = yield* libraryBuild('silk.o', 'object')
  assert.equal(object.status, 0, object.stderr)
  const relocatable = yield* inspect('silk.o')
  assert.match(relocatable.header, /Type: Relocatable|MH_OBJECT/)
  assert.ok(exported(relocatable.symbols, 'silk_answer'), relocatable.symbols.join('\n'))
  assert.ok(!exported(relocatable.symbols, 'main'), 'an object acquires no startup')
  assert.ok(!exported(relocatable.symbols, 'offset'), 'an undeclared foreign definition stays external')
  const consumer = yield* invoke(clang, ['consumer.c', 'silk.o', 'offset.o', '-o', 'consumer'], library)
  assert.equal(consumer.status, 0, consumer.stderr)
  assert.equal((yield* invoke(join(library, 'consumer'), [], library)).status, 0)
  const merged = yield* libraryBuild('merged.o', 'object', linkedObject)
  assert.equal(merged.status, 0, merged.stderr)
  const mergedSymbols = yield* inspect('merged.o')
  assert.ok(exported(mergedSymbols.symbols, 'silk_answer') && exported(mergedSymbols.symbols, 'offset'))
  const mergedConsumer = yield* invoke(clang, ['consumer.c', 'merged.o', '-o', 'merged-consumer'], library)
  assert.equal(mergedConsumer.status, 0, mergedConsumer.stderr)
  assert.equal((yield* invoke(join(library, 'merged-consumer'), [], library)).status, 0)
  const unmergeable = yield* libraryBuild('unmergeable.o', 'object',
    '[settings.native]\nlink = [{ kind = "library", value = "m", mode = "dynamic", weak = false, needed = false }]\n',
    { ...process.env, SILK_CLANG: sentinel })
  assert.notEqual(unmergeable.status, 0, 'a library input was merged into an object')
  assert.equal(yield* fs.exists(marker), false)
  for (const artifact of ['object', 'static-archive']) {
    for (const [target, machine] of [
      ['x86_64-unknown-linux-gnu', /Format: elf64-x86-64/],
      ['aarch64-unknown-linux-gnu', /Format: elf64-littleaarch64/],
      ['aarch64-apple-darwin', /Format: Mach-O arm64/],
    ] as const) {
      const name = `${artifact}-${target}`
      const crossed = yield* libraryBuild(name, artifact, `[settings.profile]\ntarget = "${target}"\n`)
      assert.equal(crossed.status, 0, crossed.stderr)
      const inspected = yield* inspect(name)
      assert.match(inspected.header, machine)
      assert.ok(exported(inspected.symbols, 'silk_answer'), inspected.symbols.join('\n'))
      assert.ok(!exported(inspected.symbols, 'main'), `${target}: an artifact acquires no startup`)
    }
  }
  // Intermediate emissions retain artifact roots and do not merge native inputs.
  for (const [name, emit] of [['form.ll', 'llvm-ir'], ['form.bc', 'llvm-bitcode'], ['form.s', 'assembly'], ['staged.o', 'object']]) {
    const staged = yield* libraryBuild(name, 'object', `[settings]\nemit = "${emit}"\n${linkedObject}`)
    assert.equal(staged.status, 0, staged.stderr)
  }
  const formText = yield* fs.readFileString(join(library, 'form.ll'))
  assert.match(formText, /^define [^\n]*@"?silk_answer"?\(/m)
  assert.doesNotMatch(formText, /^define [^\n]*@"?main"?\(/m)
  assert.match(yield* fs.readFileString(join(library, 'form.s')), /silk_answer:/)
  assert.equal(Buffer.from(yield* fs.readFile(join(library, 'form.bc'))).subarray(0, 2).toString(), 'BC')
  assert.ok(!exported((yield* inspect('staged.o')).symbols, 'offset'), 'an intermediate emission merged an input')
  const members = Effect.fnUntraced(function* (archive: string) {
    const listed = yield* invoke(join(tools, 'llvm-ar'), ['t', archive], library)
    assert.equal(listed.status, 0, listed.stderr)
    return listed.stdout.split('\n').filter((line) => line.length > 0)
  })
  const { SILK_LLVM_AR: _configuredArchiver, ...inherited } = process.env
  const archiveEnvironment = { ...inherited, SILK_CLANG: clang }
  const bundled = yield* libraryBuild('libsilk.a', 'static-archive', linkedObject, archiveEnvironment)
  assert.equal(bundled.status, 0, bundled.stderr)
  assert.deepEqual(yield* members('libsilk.a'), ['artifact.silk.o', 'offset.o'])
  const bundledConsumer = yield* invoke(clang, ['consumer.c', 'libsilk.a', '-o', 'bundled-consumer'], library)
  assert.equal(bundledConsumer.status, 0, bundledConsumer.stderr)
  assert.equal((yield* invoke(join(library, 'bundled-consumer'), [], library)).status, 0)
  const rebuilt = yield* libraryBuild('libsilk.a', 'static-archive', '[settings.profile]\n', archiveEnvironment)
  assert.equal(rebuilt.status, 0, rebuilt.stderr)
  assert.deepEqual(yield* members('libsilk.a'), ['artifact.silk.o'])
  const archived = yield* inspect('libsilk.a')
  assert.ok(exported(archived.symbols, 'silk_answer') && !exported(archived.symbols, 'main'))
  const archiveConsumer = yield* invoke(clang, ['consumer.c', 'libsilk.a', 'offset.o', '-o', 'archive-consumer'], library)
  assert.equal(archiveConsumer.status, 0, archiveConsumer.stderr)
  assert.equal((yield* invoke(join(library, 'archive-consumer'), [], library)).status, 0)
  const nested = yield* libraryBuild('nested.a', 'static-archive',
    `[settings.native]\nlink = [{ kind = "archive", value = ${encodeJson(join(library, 'libsilk.a'))}, weak = false, needed = false }]\n`,
    { ...process.env, SILK_CLANG: sentinel })
  assert.notEqual(nested.status, 0, 'an archive input was nested in a static archive')
  assert.match(nested.stderr, /a static archive cannot contain the archive/)
  assert.equal(yield* fs.exists(marker), false)
  // A named library is for the final link of the program that uses the archive: it adds no member.
  const mathArchive = yield* libraryBuild('libmath.a', 'static-archive',
    '[settings.native]\nlink = [{ kind = "library", value = "m", mode = "dynamic", weak = false, needed = false }]\n',
    archiveEnvironment)
  assert.equal(mathArchive.status, 0, mathArchive.stderr)
  assert.deepEqual(yield* members('libmath.a'), ['artifact.silk.o'])
  const unarchived = yield* libraryBuild('unarchived.a', 'static-archive', '[settings.profile]\n',
    { ...process.env, SILK_CLANG: clang, SILK_LLVM_AR: sentinel })
  assert.notEqual(unarchived.status, 0, 'a failed archiver reported success')
  assert.equal(yield* fs.exists(compilationPath(library, 'unarchived.a')), false)
  yield* fs.remove(marker)
  // Emitted headers describe the actual aggregate and callback ABI. Platform inputs survive
  // request replay and reach the final binary, including resources and the import library.
  const platformLibrary = join(directory, 'platform-library')
  yield* fs.makeDirectory(platformLibrary)
  const nativeDependency = join(platformLibrary, 'native-dependency')
  yield* fs.makeDirectory(nativeDependency)
  yield* fs.writeFileString(join(nativeDependency, 'silk.toml'),
    '[package]\nname = "native-dependency"\nversion = "0.1.0"\nsource = "."\nexports = ["Value"]\nsilk-version = "0.0.0"\n')
  yield* fs.writeFileString(join(nativeDependency, 'Value.silk'),
    'unsafe extern "C" fn native_answer() -> i32\npub fn answer() -> i32 { return unsafe native_answer() }\n')
  yield* fs.writeFileString(join(nativeDependency, 'answer.c'), 'int native_answer(void) { return 42; }\n')
  yield* writePlan(nativeDependency, '  plan = Plan.compileC(plan, sourcePath("answer.c"))')
  yield* fs.writeFileString(join(platformLibrary, 'silk.toml'),
    '[package]\nname = "platform-library"\nversion = "0.1.0"\nsource = "."\nsilk-version = "0.0.0"\n'
      + '[dependencies]\nnative = { path = "native-dependency" }\n')
  yield* fs.writeFileString(join(platformLibrary, 'main.silk'), [
    'import native.Value',
    'extern "C" struct Pair { a: i32, b: i32 }',
    'export "C" fn pair(value: Pair) -> Pair as "silk_pair" { return Pair { a: value.a + 1, b: value.b + 2 } }',
    '@callbacks("call")',
    'unsafe export "C" fn callback(call: extern "C" fn(i32) -> i32, value: i32) -> i32 as "silk_callback" { return unsafe call(value) }',
    'export "C" fn answer() -> i32 as "silk_answer" { return Value.answer() }',
    '',
  ].join('\n'))
  yield* fs.writeFileString(join(platformLibrary, 'test.rc'), '42 RCDATA { 1, 2, 3, 4 }\n')
  yield* fs.writeFileString(join(platformLibrary, 'test.manifest'),
    '<?xml version="1.0" encoding="UTF-8" standalone="yes"?><assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0"><assemblyIdentity version="1.0.0.0" processorArchitecture="amd64" name="silk.test" type="win32"/></assembly>')
  for (const [target, name] of [
    [hostTarget, 'host-shared'],
    ['x86_64-pc-windows-msvc', 'windows-shared'],
    ['aarch64-apple-darwin', 'darwin-shared'],
  ]) {
    const header = join(platformLibrary, `${name}.h`)
    let settings = `[settings]\nheader = ${encodeJson(header)}\n`
    if (name === 'windows-shared') settings +=
      `import-library = ${encodeJson(join(platformLibrary, 'api.lib'))}\n[settings.windows]\nsubsystem = "windows"\nmanifest = ${encodeJson(join(platformLibrary, 'test.manifest'))}\nresources = [${encodeJson(join(platformLibrary, 'test.rc'))}]\n`
    if (name === 'darwin-shared') settings += '[settings.macos]\ninstall-name = "@rpath/libsilk.dylib"\n'
    settings += `[settings.profile]\ntarget = "${target}"\noptimization = "speed"\ndebug = false\n`
    const built = yield* compileSettings(platformLibrary, name, settings, undefined, 'loadable-module')
    assert.equal(built.status, 0, built.stderr)
    const artifact = compilationPath(platformLibrary, name)
    if (name === 'host-shared') {
      const contents = yield* fs.readFileString(header)
      const pair = /(\w+) silk_pair\(/.exec(contents)?.[1]
      assert.ok(pair, contents)
      const copied = join(platformLibrary, process.platform === 'darwin' ? 'api.dylib' : 'api.so')
      yield* fs.copyFile(artifact, copied)
      yield* fs.writeFileString(join(platformLibrary, 'client.c'),
        `#include "${name}.h"\nstatic int next(int x) { return x + 1; }\nint main(void) { ${pair} p = silk_pair((${pair}){40, 40}); return p.field_a != 41 || p.field_b != 42 || silk_callback(next, 41) != 42 || silk_answer() != 42; }\n`)
      const client = yield* invoke(clang, ['client.c', copied, `-Wl,-rpath,${platformLibrary}`, '-o', 'client'], platformLibrary)
      assert.equal(client.status, 0, client.stderr)
      assert.equal((yield* invoke(join(platformLibrary, 'client'), [], platformLibrary)).status, 0)
    } else if (name === 'windows-shared') {
      assert.equal(yield* fs.exists(join(platformLibrary, 'api.lib')), true)
      const inspected = yield* invoke(join(tools, 'llvm-readobj'), ['--file-headers', '--coff-resources', '--coff-exports', artifact], platformLibrary)
      assert.equal(inspected.status, 0, inspected.stderr)
      assert.match(inspected.stdout, /IMAGE_SUBSYSTEM_WINDOWS_GUI/)
      assert.match(inspected.stdout, /silk_answer/)
      assert.match(inspected.stdout, /RCDATA|ID: 10/)
      assert.match(inspected.stdout, /MANIFEST|ID: 24/)
    } else {
      const inspected = yield* invoke(join(tools, 'llvm-objdump'), ['--macho', '--dylib-id', artifact], platformLibrary)
      assert.equal(inspected.status, 0, inspected.stderr)
      assert.match(inspected.stdout, /@rpath\/libsilk\.dylib/)
    }
  }
  // Both code generators honor explicit imported shared memory and table exports for reactors.
  yield* fs.writeFileString(join(platformLibrary, 'main.silk'), 'export "C" fn answer() -> i32 as "silk_answer" { return 42 }\n')
  for (const backend of ['llvm', 'direct']) {
    const name = `memory-${backend}`
    const built = yield* compileSettings(platformLibrary, name,
      `[settings.wasm]\nimport-memory = true\nshared-memory = true\nexport-table = true\nexecution-model = "reactor"\n[settings.profile]\ntarget = "wasm32-unknown-unknown"\nbackend = "${backend}"\nmax-memory = 16777216\n`, undefined, 'loadable-module')
    assert.equal(built.status, 0, built.stderr)
    const bytes = yield* fs.readFile(compilationPath(platformLibrary, name))
    const module = yield* Effect.try({ try: () => new WebAssembly.Module(bytes), catch: (cause) => new VerificationError({ message: 'invalid reactor', cause }) })
    assert.ok(WebAssembly.Module.imports(module).some(({ module, name, kind }) => module === 'env' && name === 'memory' && kind === 'memory'))
    assert.ok(WebAssembly.Module.exports(module).some(({ name, kind }) => name === '__indirect_function_table' && kind === 'table'))
    const instance = yield* Effect.try({ try: () => new WebAssembly.Instance(module, { env: { memory: new WebAssembly.Memory({ initial: 256, maximum: 256, shared: true }) } }), catch: (cause) => new VerificationError({ message: 'reactor instantiation failed', cause }) })
    assert.equal((instance.exports.silk_answer as () => number)(), 42)
    assert.equal(instance.exports._start, undefined)
  }
  // Partial `[settings.wasm]` overrides merge over target defaults, `wit` resolves relative to
  // the package directory, and `wasm32-wasip2` reactors automatically clear default startup.
  {
    const wasmResolveDir = join(directory, 'wasm-resolve')
    yield* fs.makeDirectory(join(wasmResolveDir, 'wit'), { recursive: true })
    yield* fs.writeFileString(
      join(wasmResolveDir, 'silk.toml'),
      '[package]\nname = "wasm_resolve"\nversion = "0.1.0"\nsilk-version = "0.0.0"\nsource = "."\n',
    )
    yield* fs.writeFileString(join(wasmResolveDir, 'main.silk'), 'pub fn main() -> i32 { return 0 }\n')
    yield* fs.writeFileString(join(wasmResolveDir, 'wit/world.wit'), 'package example:demo;\nworld demo { export run: func() -> u32; }\n')
    const resolveCase = Effect.fnUntraced(function* (label: string, extra: string) {
      const defPath = join(wasmResolveDir, `${label}.def.toml`)
      const reqPath = join(wasmResolveDir, `${label}.req.toml`)
      yield* fs.writeFileString(
        defPath,
        `manifest = ${encodeJson(join(wasmResolveDir, 'silk.toml'))}\nstdlib = ${encodeJson(standardLibrary)}\n[settings]\nmodules = []\n${extra}\n[settings.native]\nsources = []\nlink = []\n`,
      )
      const res = yield* invoke(silk, ['resolve', '--definition', defPath, '--output', reqPath], directory)
      assert.equal(res.status, 0, res.stderr)
      return yield* fs.readFileString(reqPath)
    })
    const partialBare = yield* resolveCase(
      'partial-bare',
      '[settings.profile]\ntarget = "wasm32-unknown-unknown"\n[settings.wasm]\nexport-table = true\n',
    )
    assert.match(partialBare, /^wasm = \{[^}\n]*import-memory = false/m)
    assert.match(partialBare, /^wasm = \{[^}\n]*shared-memory = false/m)
    assert.match(partialBare, /^wasm = \{[^}\n]*export-table = true/m)
    assert.match(partialBare, /^wasm = \{[^}\n]*execution-model = "command"/m)

    const reactorWasip2 = yield* resolveCase(
      'reactor-wasip2',
      '[settings.profile]\ntarget = "wasm32-wasip2"\n[settings.wasm]\nwit = "wit"\nworld = "demo"\nexecution-model = "reactor"\n',
    )
    assert.match(reactorWasip2, /^profile = \{[^}\n]*entry = "none"/m)
    assert.match(reactorWasip2, /^profile = \{[^}\n]*runtime = "none"/m)
    assert.match(reactorWasip2, /^wasm = \{[^}\n]*execution-model = "reactor"/m)
    assert.match(reactorWasip2, /^wasm = \{[^}\n]*world = "demo"/m)
    assert.ok(reactorWasip2.includes(`wit = ${encodeJson(join(wasmResolveDir, 'wit'))}`), reactorWasip2)

    const defaultWasip2 = yield* resolveCase(
      'default-wasip2',
      '[settings.profile]\ntarget = "wasm32-wasip2"\n',
    )
    assert.match(defaultWasip2, /^wasm = \{[^}\n]*execution-model = "command"/m)
    assert.match(defaultWasip2, /^wasm = \{[^}\n]*world = "command"/m)
    assert.ok(defaultWasip2.includes(`wit = ${encodeJson(join(standardLibrary, 'wit'))}`), defaultWasip2)
  }
  // A debug build compiles each module's codegen unit to an object of its own, cached by its text,
  // so a rebuild after an edit to one module recompiles that module's unit alone.
  const split = join(directory, 'split')
  yield* fs.makeDirectory(join(split, 'src'), { recursive: true })
  yield* fs.writeFileString(
    join(split, 'silk.toml'),
    '[package]\nname = "split"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n',
  )
  const helperSource = (value: number) => `pub fn value() -> i32 {\n  return ${value}\n}\n`
  yield* fs.writeFileString(join(split, 'src/helper.silk'), helperSource(3))
  yield* fs.writeFileString(
    join(split, 'src/main.silk'),
    'import helper\n\npub fn main() -> i32 {\n  return helper.value() + 4\n}\n',
  )
  const splitEnvironment = { ...process.env, SILK_CLANG: clang, SILK_CACHE_MODE: 'workspace' }
  // The objects are in the store the outputs of one directory share.
  const unitObjects = join(split, `build/${hostTarget}/dev/units`)
  const objectNames = Effect.fnUntraced(function* () {
    const names = yield* fs.readDirectory(unitObjects)
    return names.filter((name) => name.endsWith('.o')).sort()
  })
  const splitRun = Effect.fnUntraced(function* (expected: number) {
    const ran = yield* invoke(silk, ['run', '--stdlib', standardLibrary], split, splitEnvironment)
    assert.equal(ran.status, expected, ran.stderr)
  })
  yield* splitRun(7)
  const coldObjects = yield* objectNames()
  assert.ok(coldObjects.length > 2, `expected an object per module, found ${coldObjects.join(', ')}`)
  // Every unit that guards a foreign call defines the foreign personality, and the link keeps one
  // copy: Mach-O's compact unwind encodes at most three personalities (#2547).
  const personalitySymbols = yield* invoke(join(tools, 'llvm-nm'), [join(split, `build/${hostTarget}/dev/split`)], split)
  assert.equal(personalitySymbols.status, 0, personalitySymbols.stderr)
  const personalities = personalitySymbols.stdout.split('\n').filter((line) => /\s_?__silk_foreign_personality$/.test(line))
  assert.equal(personalities.length, 1, personalities.join('\n'))
  // The cache keeps each module's LLVM text as a file of its own beside the image, named by its
  // digest, so an unchanged rebuild finds every module's text where the last build left it.
  const packNames = Effect.fnUntraced(function* () {
    const cache = compilerCache(join(split, 'build/cache/split'))
    const folders = (yield* fs.readDirectory(cache)).filter((name) => name.endsWith('.packs'))
    assert.equal(folders.length, 1, `expected one pack folder, found ${folders.join(', ')}`)
    return (yield* fs.readDirectory(join(cache, folders[0]))).sort()
  })
  const coldPacks = yield* packNames()
  assert.ok(coldPacks.length > 2, `expected a pack per module, found ${coldPacks.join(', ')}`)
  // The first rebuild after a cold build already reuses the executable: the cache folder the cold
  // build made is its own output, not a file it read.
  const firstRebuild = yield* invoke(silk, ['build', '--stdlib', standardLibrary, '--timings'], split, splitEnvironment)
  assert.equal(firstRebuild.status, 0, firstRebuild.stderr)
  assert.doesNotMatch(firstRebuild.stdout + firstRebuild.stderr, /^\s+load\s/m, 'the first rebuild after a cold build loads nothing')
  // A load reads an unchanged file's imports from the summaries the last load kept beside the
  // cache instead of parsing the file, so an unchanged rebuild leaves them as they were.
  const importSummaries = join(compilerCache(join(split, 'build/cache/split')), 'imports')
  const summarizedAt = (yield* fs.stat(importSummaries)).mtime
  // An unchanged rebuild links nothing either: the executable stays the file the last link wrote.
  const splitExecutable = join(split, `build/${hostTarget}/dev/split`)
  const linkedAt = (yield* fs.stat(splitExecutable)).mtime
  const symbolMap = `${splitExecutable}.symbols`
  const mappedAt = (yield* fs.stat(symbolMap)).mtime
  yield* splitRun(7)
  assert.deepEqual(yield* objectNames(), coldObjects, 'an unchanged rebuild reuses every object')
  assert.deepEqual((yield* fs.stat(splitExecutable)).mtime, linkedAt, 'an unchanged rebuild leaves the executable as it was')
  assert.deepEqual(yield* packNames(), coldPacks, 'an unchanged rebuild keeps every pack')
  assert.deepEqual((yield* fs.stat(importSummaries)).mtime, summarizedAt, 'an unchanged rebuild keeps the import summaries')
  assert.deepEqual((yield* fs.stat(symbolMap)).mtime, mappedAt, 'an unchanged rebuild leaves the symbol map as it was')
  // A build records every file it read beside the executable, so a rebuild that finds them all
  // unchanged reuses the executable without loading a module.
  const unchanged = yield* invoke(silk, ['build', '--stdlib', standardLibrary, '--timings'], split, splitEnvironment)
  assert.equal(unchanged.status, 0, unchanged.stderr)
  assert.doesNotMatch(unchanged.stdout + unchanged.stderr, /^\s+load\s/m, 'an unchanged rebuild loads nothing')
  assert.ok(yield* fs.exists(`${splitExecutable}.inputs`), 'a build records what it read')
  yield* fs.writeFileString(join(split, 'src/helper.silk'), helperSource(5))
  yield* splitRun(9)
  const editedObjects = yield* objectNames()
  const compiled = editedObjects.filter((name) => !coldObjects.includes(name))
  assert.equal(compiled.length, 1, `an edit to one module compiles one unit, added ${compiled.join(', ')}`)
  assert.equal(editedObjects.length, coldObjects.length + 1)
  const editedPacks = yield* packNames()
  assert.equal(editedPacks.filter((name) => !coldPacks.includes(name)).length, 1, 'an edit to one module writes one pack')
  assert.equal(editedPacks.length, coldPacks.length, 'a build removes the packs no unit names')
  // A wasm32 debug build splits the same way, so an edit compiles one unit and wasm-ld links the
  // objects: one module of a UI page took Clang 85 s after any edit.
  const wasmDirectory = join(split, 'build/wasm32-unknown-unknown/dev')
  const wasmObjects = Effect.fnUntraced(function* () {
    const names = yield* fs.readDirectory(join(wasmDirectory, 'units'))
    return names.filter((name) => name.endsWith('.o')).sort()
  })
  const wasmRun = Effect.fnUntraced(function* (expected: number) {
    const built = yield* invoke(silk, ['build', '--target', 'wasm32-unknown-unknown', '--stdlib', standardLibrary], split, splitEnvironment)
    assert.equal(built.status, 0, built.stderr)
    const module = new WebAssembly.Module(yield* fs.readFile(join(wasmDirectory, 'split.wasm')))
    const main = new WebAssembly.Instance(module, {}).exports.main as () => number
    assert.equal(main(), expected)
  })
  yield* wasmRun(9)
  const coldWasmObjects = yield* wasmObjects()
  assert.ok(coldWasmObjects.length > 2, `expected a wasm object per module, found ${coldWasmObjects.join(', ')}`)
  yield* fs.writeFileString(join(split, 'src/helper.silk'), helperSource(6))
  yield* wasmRun(10)
  const editedWasmObjects = yield* wasmObjects()
  const compiledWasm = editedWasmObjects.filter((name) => !coldWasmObjects.includes(name))
  assert.equal(compiledWasm.length, 1, `an edit to one module compiles one wasm unit, added ${compiledWasm.join(', ')}`)
  yield* fs.writeFileString(join(split, 'src/helper.silk'), helperSource(5))
  // Two programs of a workspace share the objects of the units both hold: the second one built
  // compiles only its own, and each lists what it links so neither build removes the other's.
  const shared = join(directory, 'shared-units')
  for (const member of ['one', 'two']) {
    yield* fs.makeDirectory(join(shared, member, 'src'), { recursive: true })
    yield* fs.writeFileString(join(shared, member, 'silk.toml'), `[package]\nname = "${member}"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n`)
    yield* fs.writeFileString(
      join(shared, member, 'src/main.silk'),
      `pub fn main() -> i32 {\n  return ${member === 'one' ? 1 : 2}\n}\n`,
    )
  }
  yield* fs.writeFileString(join(shared, 'silk.toml'), '[workspace]\nmembers = ["one", "two"]\n')
  const sharedObjects = join(shared, `build/${hostTarget}/dev/units`)
  const sharedNames = Effect.fnUntraced(function* (suffix: string) {
    return (yield* fs.readDirectory(sharedObjects)).filter((name) => name.endsWith(suffix)).sort()
  })
  const builtOne = yield* invoke(silk, ['build', '--stdlib', standardLibrary, '--package', 'one'], shared, splitEnvironment)
  assert.equal(builtOne.status, 0, builtOne.stderr)
  const oneObjects = yield* sharedNames('.o')
  const builtTwo = yield* invoke(silk, ['build', '--stdlib', standardLibrary, '--package', 'two'], shared, splitEnvironment)
  assert.equal(builtTwo.status, 0, builtTwo.stderr)
  const bothObjects = yield* sharedNames('.o')
  const addedByTwo = bothObjects.filter((name) => !oneObjects.includes(name))
  assert.ok(
    addedByTwo.length < oneObjects.length / 2,
    `the second program compiled ${addedByTwo.length} units of its own beside the first one's ${oneObjects.length}`,
  )
  assert.equal((yield* sharedNames('.uses')).length, 2, 'each program lists the objects it links')
  for (const [member, expected] of [['one', 1], ['two', 2]] as const) {
    const ran = yield* invoke(join(shared, `build/${hostTarget}/dev/${member}`), [], shared, splitEnvironment)
    assert.equal(ran.status, expected, ran.stderr)
  }
  // A host that cannot copy its process runs each member in a compiler process of its own, and
  // SILK_MEMBER_PROCESSES asks any host to: the reports read as a run of one member at a time.
  const inProcesses = { ...splitEnvironment, SILK_MEMBER_PROCESSES: '1' }
  const checkedBoth = yield* invoke(silk, ['check', '--workspace', '--stdlib', standardLibrary], shared, inProcesses)
  assert.equal(checkedBoth.status, 0, checkedBoth.stderr)
  const checkedReport = checkedBoth.stdout + checkedBoth.stderr
  assert.ok(checkedReport.indexOf('Finished one') < checkedReport.indexOf('Finished two'), checkedReport)
  assert.match(checkedReport, /Finished 2 packages/)
  // --trace: a compiler writes its own work as OTLP spans and logs (compiler/src/Tracing.silk), on
  // the hosts whose compilers trace. Every process of a command writes one trace: the tree is
  // whole whether a member runs in a copy of the process or in a compiler of its own. Only the
  // command line and a compilation request ask for a trace; the environment does not.
  if (process.platform === 'linux' || process.platform === 'darwin') {
    type TracedSpan = { traceId: string; spanId: string; parentSpanId?: string; name: string; attributes: ReadonlyArray<{ key: string }> }
    const traceFile = join(directory, 'trace.ndjson')
    const readTrace = Effect.fnUntraced(function* () {
      const spans: Array<TracedSpan> = []
      const templates: Array<string> = []
      for (const line of (yield* fs.readFileString(traceFile)).split('\n').filter((text) => text !== '')) {
        const request = (yield* decodeJson(line)) as {
          resourceSpans?: ReadonlyArray<{ scopeSpans: ReadonlyArray<{ spans: ReadonlyArray<TracedSpan> }> }>
          resourceLogs?: ReadonlyArray<{ scopeLogs: ReadonlyArray<{ logRecords: ReadonlyArray<{ attributes: ReadonlyArray<{ key: string; value: { stringValue?: string } }> }> }> }>
        }
        for (const resource of request.resourceSpans ?? []) for (const scope of resource.scopeSpans) spans.push(...scope.spans)
        for (const resource of request.resourceLogs ?? []) {
          for (const scope of resource.scopeLogs) {
            for (const record of scope.logRecords) {
              templates.push(record.attributes.find((attribute) => attribute.key === 'event.template')?.value.stringValue ?? '')
            }
          }
        }
      }
      const known = new Set(spans.map((span) => span.spanId))
      const roots = spans.filter((span) => span.parentSpanId === undefined || !known.has(span.parentSpanId))
      assert.deepEqual(roots.map((span) => span.name), ['silkc'], 'every span but the command\'s own has its parent in the file')
      assert.equal(new Set(spans.map((span) => span.traceId)).size, 1, 'one command is one trace')
      assert.equal(known.size, spans.length, 'no two spans share an identifier')
      return { names: spans.map((span) => span.name), spans, templates }
    })
    const traceOf = Effect.fnUntraced(function* (args: ReadonlyArray<string>, environment: NodeJS.ProcessEnv) {
      yield* fs.remove(traceFile, { force: true })
      yield* fs.remove(join(shared, 'build'), { recursive: true, force: true })
      const ran = yield* invoke(silk, [...args, '--trace', traceFile, '--stdlib', standardLibrary], shared, environment)
      assert.equal(ran.status, 0, ran.stderr)
      assert.doesNotMatch(ran.stderr, /the trace lacks|trace file/)
      settleCaches(shared)
      return yield* readTrace()
    })
    const count = (names: ReadonlyArray<string>, name: string) => names.filter((found) => found === name).length
    const tracedBuild = yield* traceOf(['build', '--package', 'one'], splitEnvironment)
    for (const phase of ['unit.build', 'load', 'parse.file', 'semantic', 'check', 'codegen', 'codegen.walk', 'link', 'object', 'process']) {
      assert.ok(tracedBuild.names.includes(phase), `a build's trace has a ${phase} span`)
    }
    assert.ok(
      tracedBuild.spans.some((span) => span.name === 'parse.file' && span.attributes.some((attribute) => attribute.key === 'module')),
      'a parsed file names its module',
    )
    assert.ok(!tracedBuild.names.some((name) => name.startsWith('query.')), 'query runs have spans only when asked')
    assert.ok(tracedBuild.templates.some((template) => template.startsWith('query.family')), 'a build logs its query families')
    // The request the traced build published, compiled before the next traced command clears
    // `build`.
    const tracedRequests = join(shared, 'build/requests')
    const tracedPublished = (yield* fs.readDirectory(tracedRequests)).find((name) => name.startsWith('one.') && name.endsWith('.toml'))
    assert.ok(tracedPublished, 'a build publishes its request')
    const tracedRequest = yield* fs.readFileString(join(tracedRequests, tracedPublished))
    assert.doesNotMatch(tracedRequest, /^\[trace\]/m, 'a published request asks for no trace')
    // A compilation request asks for a trace with its `trace` record, and the compilation
    // continues the span the record names.
    const traceParent = '00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01'
    yield* fs.remove(traceFile, { force: true })
    const compiledTraced = yield* invoke(
      silk,
      ['compile', '--request', '-'],
      shared,
      { ...splitEnvironment, SILK_TRACE: join(directory, 'ignored.ndjson') },
      120_000,
      `${tracedRequest}\n[trace]\nfile = ${JSON.stringify(traceFile)}\nparent = "${traceParent}"\n`,
    )
    assert.equal(compiledTraced.status, 0, compiledTraced.stderr)
    assert.equal(yield* fs.exists(join(directory, 'ignored.ndjson')), false, 'the environment asks for no trace')
    const tracedCompile = yield* readTrace()
    const compileRoot = tracedCompile.spans.find((span) => span.name === 'silkc')
    assert.equal(compileRoot?.traceId, '0af7651916cd43dd8448eb211c80319c')
    assert.equal(compileRoot?.parentSpanId, 'b7ad6b7169203331')
    assert.ok(tracedCompile.names.includes('semantic'))
    // A member checked in a copy of the process, then in a compiler of its own.
    const tracedCopies = yield* traceOf(['check', '--no-server', '--workspace', '--trace-queries', '0'], splitEnvironment)
    assert.equal(count(tracedCopies.names, 'unit.check'), 2)
    assert.equal(count(tracedCopies.names, 'silkc'), 1)
    assert.ok(tracedCopies.names.some((name) => name.startsWith('query.')), '--trace-queries gives each query run a span')
    assert.ok(tracedCopies.names.includes('borrow.check'))
    // A threshold leaves out the short query runs, but none that holds a span the trace keeps,
    // such as the parse of a file an import was first to read.
    const tracedSlow = yield* traceOf(['build', '--package', 'two', '--trace-queries=60000000'], splitEnvironment)
    assert.ok(tracedSlow.names.includes('parse.file'))
    assert.ok(tracedSlow.names.filter((name) => name.startsWith('query.')).length < tracedCopies.names.length / 4)
    const tracedProcesses = yield* traceOf(['check', '--no-server', '--workspace'], inProcesses)
    assert.equal(count(tracedProcesses.names, 'unit.check'), 2)
    assert.equal(count(tracedProcesses.names, 'silkc'), 3, 'each member compiler continues the command\'s trace')
    // A traced check of one package does its work in this process, though earlier checks left a
    // server behind.
    const tracedAlone = yield* traceOf(['check', '--package', 'one'], splitEnvironment)
    assert.ok(tracedAlone.names.includes('check'), 'a traced check asks no check server')
  }
  yield* fs.writeFileString(join(shared, 'two/src/main.silk'), 'pub fn main() -> i32 {\n  return missing\n}\n')
  const checkedBroken = yield* invoke(silk, ['check', '--workspace', '--stdlib', standardLibrary], shared, inProcesses)
  assert.equal(checkedBroken.status, 1, checkedBroken.stderr)
  assert.match(checkedBroken.stdout + checkedBroken.stderr, /Failed 1 of 2 packages/)
  // A program checked for the first time starts its walk from the one a sibling program left in
  // the cache: it lowers what it alone reaches and still reports what only it reaches. A workspace
  // check lets one program finish before the others start, so they find its walk.
  const siblings = join(directory, 'siblings')
  yield* fs.makeDirectory(join(siblings, 'spec/src'), { recursive: true })
  yield* fs.writeFileString(join(siblings, 'silk.toml'), '[workspace]\nmembers = ["spec", "one", "two"]\n')
  yield* fs.writeFileString(
    join(siblings, 'spec/silk.toml'),
    '[package]\nname = "spec"\nversion = "0.1.0"\nexports = ["lib"]\nsilk-version = "0.0.0"\n',
  )
  yield* fs.writeFileString(
    join(siblings, 'spec/src/lib.silk'),
    [
      'import silk.collections.list { List }',
      'import silk.mem.allocator { Allocator, OutOfMemoryError }',
      '',
      'pub fn sized(static n: i64) -> i64 {',
      '  static if n > 3 { compileError("size too big") }',
      '  return n',
      '}',
      '',
      'pub effect fn kept<T>(value: T) -> usize ! OutOfMemoryError ? &mut Allocator {',
      '  let mut values = List<T>.make()',
      '  run List<T>.append(&mut values, move value)',
      '  return List<T>.length(&values)',
      '}',
      '',
    ].join('\n'),
  )
  const siblingMain = (size: number) =>
    [
      'import silk.core.effect { Effect }',
      'import silk.mem.allocator { Allocator, OutOfMemoryError }',
      'import silk.num.usize',
      'import spec.lib { sized, kept }',
      '',
      'pub effect fn main() -> i32 ! OutOfMemoryError {',
      '  let mut system = Allocator.systemAllocatorProvider()',
      `  let count = run kept<i64>(sized(${size})) |> Effect.provideMut<Allocator>(&mut system)`,
      '  if count != usize.ONE { return 1 }',
      '  return 0',
      '}',
      '',
    ].join('\n')
  for (const member of ['one', 'two']) {
    yield* fs.makeDirectory(join(siblings, member, 'src'), { recursive: true })
    yield* fs.writeFileString(
      join(siblings, member, 'silk.toml'),
      `[package]\nname = "${member}"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n\n[dependencies]\nspec = { path = "../spec" }\n`,
    )
    yield* fs.writeFileString(join(siblings, member, 'src/main.silk'), siblingMain(member === 'one' ? 1 : 2))
  }
  // How many bodies each member's check ran, by member name, from its `--timings` rows.
  const bodyRuns = (report: string) => {
    const runs = new Map<string, number>()
    for (const section of report.split(/^Checking /m).slice(1)) {
      const row = /^\s+\S+\s+\S+\s+([\d,]+)\s+Body$/m.exec(section)
      runs.set(section.slice(0, section.indexOf(' ')), row === null ? 0 : Number(row[1].replaceAll(',', '')))
    }
    return runs
  }
  const checkSiblings = Effect.fnUntraced(function* (selection: ReadonlyArray<string>, environment: typeof splitEnvironment) {
    const checked = yield* invoke(silk, ['check', '--no-server', '--stdlib', standardLibrary, '--timings', ...selection], siblings, environment)
    return { status: checked.status, report: checked.stdout + checked.stderr }
  })
  const coldTwo = yield* checkSiblings(['--package', 'two'], splitEnvironment)
  assert.equal(coldTwo.status, 0, coldTwo.report)
  const coldRuns = bodyRuns(coldTwo.report).get('two') ?? 0
  yield* fs.remove(join(siblings, 'build'), { recursive: true })
  const firstOne = yield* checkSiblings(['--package', 'one'], splitEnvironment)
  assert.equal(firstOne.status, 0, firstOne.report)
  yield* fs.writeFileString(join(siblings, 'two/src/main.silk'), siblingMain(5))
  const refusedTwo = yield* checkSiblings(['--package', 'two'], splitEnvironment)
  assert.equal(refusedTwo.status, 1, refusedTwo.report)
  assert.match(refusedTwo.report, /^two\/src\/main\.silk:8:\d+: error\[SEM0177\] size too big$/m)
  yield* fs.writeFileString(join(siblings, 'two/src/main.silk'), siblingMain(2))
  yield* fs.remove(join(siblings, 'build/cache/two'), { recursive: true })
  const afterOne = yield* checkSiblings(['--package', 'two'], splitEnvironment)
  assert.equal(afterOne.status, 0, afterOne.report)
  const afterRuns = bodyRuns(afterOne.report).get('two') ?? 0
  assert.ok(afterRuns * 3 < coldRuns, `after its sibling the program ran ${afterRuns} bodies, and ${coldRuns} alone`)
  for (const environment of [splitEnvironment, { ...splitEnvironment, SILK_MEMBER_PROCESSES: '1' }]) {
    yield* fs.remove(join(siblings, 'build'), { recursive: true })
    const together = yield* checkSiblings(['--workspace'], environment)
    assert.equal(together.status, 0, together.report)
    const runs = bodyRuns(together.report)
    const first = runs.get('one') ?? 0
    const second = runs.get('two') ?? 0
    assert.ok(second * 3 < first, `checked together, the second program ran ${second} bodies beside the first one's ${first}`)
  }
  // A program built for the first time borrows the build record a sibling program's build left in
  // the cache: it emits what it alone reaches, its executable is byte for byte the one it builds
  // alone, and it keeps a record and packs of its own, so an edit rebuilds what changed without the
  // sibling's cache. A workspace build lets one program finish before the others start, so they
  // find its record.
  const buildSiblings = Effect.fnUntraced(function* (selection: ReadonlyArray<string>) {
    const built = yield* invoke(silk, ['build', '--stdlib', standardLibrary, ...selection], siblings, splitEnvironment)
    assert.equal(built.status, 0, built.stdout + built.stderr)
    return built.stdout + built.stderr
  })
  // How many functions each member's build emitted, by member name, and where it left its executable.
  const emitted = (report: string) => {
    const members = new Map<string, { functions: number; executable: string }>()
    for (const section of report.split(/^Compiling /m).slice(1)) {
      const row = /^\s+codegen\s+([\d,]+) functions?/m.exec(section)
      const finished = /^Finished (\S+) in /m.exec(section)
      assert.ok(finished !== null, report)
      members.set(section.slice(0, section.indexOf(' ')), {
        functions: row === null ? 0 : Number(row[1].replaceAll(',', '')),
        executable: join(siblings, finished[1]),
      })
    }
    return members
  }
  const builtMember = (report: string, member: string) => {
    const built = emitted(report).get(member)
    assert.ok(built !== undefined, report)
    return built
  }
  yield* fs.remove(join(siblings, 'build'), { recursive: true })
  const aloneTwo = builtMember(yield* buildSiblings(['--package', 'two']), 'two')
  const aloneBytes = yield* fs.readFile(aloneTwo.executable)
  yield* fs.remove(join(siblings, 'build'), { recursive: true })
  yield* buildSiblings(['--package', 'one'])
  const borrowedTwo = builtMember(yield* buildSiblings(['--package', 'two']), 'two')
  assert.ok(
    borrowedTwo.functions * 3 < aloneTwo.functions,
    `after its sibling the program emitted ${borrowedTwo.functions} functions, and ${aloneTwo.functions} alone`,
  )
  assert.ok(
    Buffer.from(yield* fs.readFile(borrowedTwo.executable)).equals(Buffer.from(aloneBytes)),
    'a program built after its sibling differs from the one built alone',
  )
  yield* fs.remove(join(siblings, 'build/cache/one'), { recursive: true })
  yield* fs.writeFileString(join(siblings, 'two/src/main.silk'), siblingMain(3))
  const editedTwo = builtMember(yield* buildSiblings(['--package', 'two']), 'two')
  assert.ok(
    editedTwo.functions > 0 && editedTwo.functions <= borrowedTwo.functions,
    `an edit after a borrowed build emitted ${editedTwo.functions} functions, and the borrowed build ${borrowedTwo.functions}`,
  )
  yield* fs.writeFileString(join(siblings, 'two/src/main.silk'), siblingMain(2))
  yield* fs.remove(join(siblings, 'build'), { recursive: true })
  const builtTogether = emitted(yield* buildSiblings(['--workspace']))
  const builtFirst = builtTogether.get('one')?.functions ?? 0
  const builtSecond = builtTogether.get('two')?.functions ?? 0
  assert.ok(
    builtSecond * 3 < builtFirst,
    `built together, the second program emitted ${builtSecond} functions beside the first one's ${builtFirst}`,
  )
  // A test runner borrows its sibling's record too, but lists only its own package's tests: the
  // runner of `two`, which has none, does not run the test of `spec`, whose runner it follows.
  yield* fs.writeFileString(
    join(siblings, 'spec/src/lib.silk'),
    [
      yield* fs.readFileString(join(siblings, 'spec/src/lib.silk')),
      'import silk.testing.testing { AssertionError, Testing }',
      '',
      'test effect fn sizesOne() -> () ! AssertionError<\'static> {',
      '  run Testing.expect(sized(1) == 1, "one is one")',
      '}',
      '',
    ].join('\n'),
  )
  yield* fs.remove(join(siblings, 'build'), { recursive: true })
  for (const [member, discovered] of [['spec', 1], ['two', 0], ['two', 0]] as const) {
    const tested = yield* invoke(silk, ['test', '--package', member, '--stdlib', standardLibrary], siblings, splitEnvironment)
    assert.equal(tested.status, 0, tested.stdout + tested.stderr)
    assert.match(tested.stdout, new RegExp(`, ${discovered} discovered\\)$`, 'm'), tested.stdout + tested.stderr)
  }
  // Each unit carries line tables made from the lines its location markers name, so a function
  // that moves recompiles its unit alone, and the unit's rows name the lines it moved to.
  const rowLines = Effect.fnUntraced(function* (object: string) {
    const dumped = yield* invoke(join(tools, 'llvm-dwarfdump'), ['--debug-line', join(unitObjects, object)], split)
    assert.equal(dumped.status, 0, dumped.stderr)
    assert.match(dumped.stdout, /helper\.silk/)
    const lines = new Set<number>()
    for (const row of dumped.stdout.matchAll(/^0x[0-9a-f]+\s+(\d+)\s+\d+\s/gm)) {
      if (row[1] !== '0') lines.add(Number(row[1]))
    }
    return [...lines].sort()
  })
  assert.deepEqual(yield* rowLines(compiled[0]), [2])
  yield* fs.writeFileString(join(split, 'src/helper.silk'), `// moved\n\n${helperSource(5)}`)
  const moved = yield* invoke(silk, ['build', '--stdlib', standardLibrary, '--timings'], split, splitEnvironment)
  assert.equal(moved.status, 0, moved.stderr)
  assert.match(moved.stdout + moved.stderr, /codegen\s+0 functions\s/, 'a function that only moved is not lowered again')
  yield* splitRun(9)
  const movedObjects = (yield* objectNames()).filter((name) => !editedObjects.includes(name))
  assert.equal(movedObjects.length, 1, `a moved function compiles one unit, added ${movedObjects.join(', ')}`)
  assert.deepEqual(yield* rowLines(movedObjects[0]), [4])
  // A rebuild replays the record the last build left in the cache: an edit to a body lowers only
  // the instances it touched, and an edit that changes what the program reaches walks it again
  // from the record, lowering only the bodies it touched and the ones they newly reach (here the
  // new helper, the body that calls it, and `main`, which resolved a name in the module that gained
  // a declaration). Either way the executable is the one a cold build links. A string constant
  // holding `@` names nothing, so the unit still declares the helper it calls.
  const executable = join(split, `build/${hostTarget}/dev/split`)
  const replayed = Effect.fnUntraced(function* (helper: string, expected: number, lowered: RegExp) {
    yield* fs.writeFileString(join(split, 'src/helper.silk'), helper)
    const built = yield* invoke(silk, ['build', '--stdlib', standardLibrary, '--timings'], split, splitEnvironment)
    assert.equal(built.status, 0, built.stderr)
    assert.match(built.stdout + built.stderr, lowered)
    yield* splitRun(expected)
    const warm = yield* fs.readFile(executable)
    yield* fs.remove(join(split, 'build'), { recursive: true })
    yield* splitRun(expected)
    assert.deepEqual(yield* fs.readFile(executable), warm, 'a replayed build links the executable a cold build links')
  })
  yield* fs.writeFileString(
    join(split, 'src/main.silk'),
    'import helper\n\npub fn main() -> i32 {\n  let marker = b"ptr @"\n  if marker.length == 5 { return helper.value() + 4 }\n  return 0\n}\n',
  )
  yield* splitRun(9)
  yield* replayed(helperSource(6), 10, /codegen\s+1 functions?\s/)
  yield* replayed(`fn other() -> i32 {\n  return 2\n}\n\npub fn value() -> i32 {\n  return other() + 1\n}\n`, 7, /codegen\s+3 functions\s/)
  // A new format template reaches new instances of the effect combinators already on the walk's
  // path, which the rewalk admits through their applications, so an edit to a logged message
  // lowers the instances it changed rather than the whole program.
  const logged = join(directory, 'logged')
  yield* fs.makeDirectory(join(logged, 'src'), { recursive: true })
  yield* fs.writeFileString(join(logged, 'silk.toml'), '[package]\nname = "logged"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n')
  const loggedSource = (message?: string) => 'import silk.core.effect { Effect }\n\n'
    + `effect fn observe() -> () {}\nfn leaf() -> () { drop run Effect.result(observe()) ${message === undefined ? '' : `run Effect.logWarning("${message}", &())`} }\n\npub fn main() -> () { leaf() }\n`
  const loggedExecutable = join(logged, `build/${hostTarget}/dev/logged`)
  const loggedBuild = Effect.fnUntraced(function* (message?: string) {
    const built = yield* invoke(silk, ['build', '--stdlib', standardLibrary, '--timings'], logged, splitEnvironment)
    assert.equal(built.status, 0, built.stderr)
    const ran = yield* invoke(loggedExecutable, [], logged, splitEnvironment)
    assert.equal(ran.status, 0, ran.stderr)
    assert.equal(ran.stderr, message === undefined ? '' : `warning: ${message}\n`, ran.stderr)
    return built.stdout + built.stderr
  })
  yield* fs.writeFileString(join(logged, 'src/main.silk'), loggedSource())
  yield* loggedBuild()
  const originalSymbols = (yield* fs.readFileString(`${loggedExecutable}.symbols`)).trimEnd().split('\n')
  yield* fs.writeFileString(join(logged, 'src/main.silk'), loggedSource('Hello, world!'))
  yield* loggedBuild('Hello, world!')
  const loggedSymbols = new Set((yield* fs.readFileString(`${loggedExecutable}.symbols`)).trimEnd().split('\n'))
  for (const symbol of originalSymbols) assert.ok(loggedSymbols.has(symbol), `adding a log call changed ${symbol}`)
  yield* fs.writeFileString(join(logged, 'src/main.silk'), loggedSource('Hello, edit!'))
  const loweredLog = /^\s+codegen\s+([0-9,]+) functions/m.exec(yield* loggedBuild('Hello, edit!'))
  assert.ok(loweredLog !== null && Number(loweredLog[1].replace(/,/g, '')) < 50, `a message edit lowered ${loweredLog?.[1]} functions`)
  const warmLog = yield* fs.readFile(loggedExecutable)
  yield* fs.remove(join(logged, 'build'), { recursive: true })
  yield* loggedBuild('Hello, edit!')
  assert.deepEqual(yield* fs.readFile(loggedExecutable), warmLog, 'a rewalked build links the executable a cold build links')
  // Adding the first registration changes the layout captured by Execution.make. Its
  // cached definition must gain the retain on that edit and lose it after the reverse edit.
  const inheritance = yield* fs.readFileString(join(repository, 'corpus/native/ambient-logger-inheritance/main.silk'))
  const unprovided = inheritance.replaceAll(' |> Effect.provideAmbient<Logger>(&handle)', '')
  for (const [program, expected] of [[unprovided, 1], [inheritance, 0], [unprovided, 1]] as const) {
    yield* fs.writeFileString(join(logged, 'src/main.silk'), program)
    const built = yield* invoke(silk, ['build', '--stdlib', standardLibrary], logged, splitEnvironment)
    assert.equal(built.status, 0, built.stderr)
    const ran = yield* invoke(loggedExecutable, [], logged, splitEnvironment)
    assert.equal(ran.status, expected, ran.stderr)
  }
  // A whole-module link keeps a stamp too, so an unchanged release rebuild links nothing.
  const releaseBuild = Effect.fnUntraced(function* () {
    const built = yield* invoke(silk, ['build', '--release', '--stdlib', standardLibrary], split, splitEnvironment)
    assert.equal(built.status, 0, built.stderr)
    return built.stderr
  })
  const firstRelease = yield* releaseBuild()
  assert.match(firstRelease, /^  optimize  clang +[0-9.ms ]+s$/m, 'a whole optimized module compiles in its own optimize phase')
  const releaseExecutable = join(split, `build/${hostTarget}/release/split`)
  const releasedAt = (yield* fs.stat(releaseExecutable)).mtime
  yield* releaseBuild()
  assert.deepEqual((yield* fs.stat(releaseExecutable)).mtime, releasedAt, 'an unchanged release rebuild leaves the executable as it was')
  // A release link that runs again, as one with a link input read from outside the build does
  // every time, links the module's cached object instead of optimizing the module again.
  yield* fs.remove(releaseExecutable)
  const relinked = yield* releaseBuild()
  assert.doesNotMatch(relinked, /optimize/, relinked)
  assert.match(relinked, /^  link      clang +[0-9.ms ]+s$/m, relinked)
  assert.equal((yield* invoke(releaseExecutable, [], split, splitEnvironment)).status, 7)
  // Every build names its content-derived symbols beside its output, so a frame an optimized
  // program's backtrace shows by symbol leads to its declaration.
  const releaseMap = yield* fs.readFileString(`${releaseExecutable}.symbols`)
  assert.match(releaseMap, /^silk_[0-9a-f]+\tfunction\tsplit@0\.1\.0:helper\.silk::value$/m, releaseMap)
  // Clang compiling and linking a macOS debug build in one step keeps its DWARF in a dSYM bundle,
  // which the build keeps beside the executable.
  if (process.platform === 'darwin') {
    const debugged = yield* invoke(silk, ['build', '--optimization', 'speed', '--debug', '--stdlib', standardLibrary], split, splitEnvironment)
    assert.equal(debugged.status, 0, debugged.stderr)
    const bundle = join(split, `build/${hostTarget}/release/split.dSYM`)
    assert.ok(yield* fs.exists(bundle), 'a macOS debug build keeps its dSYM bundle beside the executable')
  }
  // Workspace members share one output directory, and each keeps a cache of its own there, so
  // building one member never replaces the cache another member's next build reads.
  const pair = join(directory, 'pair')
  yield* fs.makeDirectory(pair, { recursive: true })
  yield* fs.writeFileString(join(pair, 'silk.toml'), '[workspace]\nmembers = ["first", "second"]\n')
  const memberSource = (value: number) => `pub fn main() -> i32 {\n  return ${value}\n}\n`
  for (const member of ['first', 'second']) {
    yield* fs.makeDirectory(join(pair, member, 'src'), { recursive: true })
    yield* fs.writeFileString(join(pair, member, 'silk.toml'), `[package]\nname = "${member}"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n`)
    yield* fs.writeFileString(join(pair, member, 'src/main.silk'), memberSource(1))
  }
  const memberBuild = Effect.fnUntraced(function* (member: string) {
    const built = yield* invoke(silk, ['build', '--package', member, '--stdlib', standardLibrary], pair, splitEnvironment)
    assert.equal(built.status, 0, built.stderr)
  })
  const memberImage = Effect.fnUntraced(function* (member: string) {
    const cache = compilerCache(join(pair, 'build/cache', member))
    const names = (yield* fs.readDirectory(cache)).filter((name) => /^semantic-[0-9a-f]{32}$/.test(name))
    assert.equal(names.length, 1, `expected one semantic cache for ${member}, found ${names.join(', ')}`)
    return join(cache, names[0])
  })
  yield* memberBuild('first')
  const firstImage = yield* memberImage('first')
  const firstWritten = yield* fs.readFile(firstImage)
  yield* memberBuild('second')
  yield* fs.writeFileString(join(pair, 'second/src/main.silk'), memberSource(2))
  yield* memberBuild('second')
  assert.deepEqual(yield* fs.readFile(firstImage), firstWritten, "building another member leaves a member's cache as it was")
  assert.notEqual(yield* memberImage('second'), firstImage)
  // A stored Effect can introduce a NonParking proof without running the Effect.
  // Replay must preserve both the proof and its disappearance after an edit.
  const proofProject = join(directory, 'nonparking-proof')
  yield* fs.makeDirectory(proofProject)
  yield* fs.writeFileString(join(proofProject, 'silk.toml'),
    '[package]\nname = "nonparking-proof"\nversion = "0.1.0"\nsilk-version = "0.0.0"\nsource = "."\n')
  const unselected = yield* fs.readFileString(join(repository, 'corpus/invalid/nonparking-unselected-provider/main.silk'))
  const unconstrained = unselected.replace('hold(closing())', 'closing()')
  for (const source of [unconstrained, unselected, unselected, unconstrained]) {
    yield* fs.writeFileString(join(proofProject, 'main.silk'), source)
    const checked = yield* invoke(silk, ['check', '--roots', '--no-server', '--stdlib', standardLibrary], proofProject, splitEnvironment)
    const output = checked.stdout + checked.stderr
    const refused = source === unselected
    assert.equal(checked.status, refused ? 1 : 0, output)
    assert.match(output, /silk-check-roots modules=1 rejections=\d+ differences=0/, output)
    assert.equal(output.includes('error[SEM0139]'), refused, output)
  }
  // A check replays the escape walks the last check left in the cache. A callback's call into
  // another module of the package is walked below the callback, so an edit there that adds a `run`
  // is reported as a cold check reports it, and an edit that keeps what the walk reads reports
  // nothing.
  const escapes = join(directory, 'escapes')
  yield* fs.makeDirectory(join(escapes, 'src'), { recursive: true })
  yield* fs.writeFileString(
    join(escapes, 'silk.toml'),
    '[package]\nname = "escapes"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n',
  )
  yield* fs.writeFileString(
    join(escapes, 'src/main.silk'),
    [
      'import helper',
      'import silk.mem.allocator {Allocator, OutOfMemoryError}',
      'import silk.core.effect {Effect}',
      'import silk.core.result {Result}',
      'import silk.mem.shared {Shared}',
      '',
      'fn use(value: &mut i32) -> i32 {',
      '  return helper.compute() + value.*',
      '}',
      '',
      'effect fn start() -> i32 ! OutOfMemoryError ? &mut Allocator {',
      '  let shared = run Shared<i32>.make(41)',
      '  return shared.withMut(use)',
      '}',
      '',
      'pub fn main() -> i32 {',
      '  let mut allocator = Allocator.systemAllocatorProvider()',
      '  return match move run Effect.result(start() |> Effect.provideMut<Allocator>(&mut allocator)) {',
      '    Result<i32, OutOfMemoryError>.Success {value} => value',
      '    Result<i32, OutOfMemoryError>.Failure {..} => 1',
      '  }',
      '}',
      '',
    ].join('\n'),
  )
  const escapeReports = (output: string) => output.split('\n').filter((line) => /(error|warning)\[/.test(line)).join('\n')
  // These compare a check from the cache with one without it, so no check server answers them.
  const escapeCheck = Effect.fnUntraced(function* (helper: string, expected: string) {
    yield* fs.writeFileString(join(escapes, 'src/helper.silk'), helper)
    const warm = yield* invoke(silk, ['check', '--no-server', '--stdlib', standardLibrary], escapes, splitEnvironment)
    yield* fs.remove(join(escapes, 'build'), { recursive: true })
    const cold = yield* invoke(silk, ['check', '--no-server', '--stdlib', standardLibrary], escapes, splitEnvironment)
    assert.equal(escapeReports(warm.stdout + warm.stderr), escapeReports(cold.stdout + cold.stderr), 'a warm check reports what a cold check reports')
    assert.equal(warm.status, cold.status, warm.stderr)
    assert.match(escapeReports(cold.stdout + cold.stderr), new RegExp(expected))
    // Leave a cache for the next edit.
    yield* invoke(silk, ['check', '--no-server', '--stdlib', standardLibrary], escapes, splitEnvironment)
  })
  const computing = (body: string) => `effect fn tick() -> () {\n  return ()\n}\n\npub fn compute() -> i32 {\n${body}}\n`
  yield* escapeCheck(computing('  return 1\n'), '^$')
  yield* escapeCheck(computing('  return 2\n'), '^$')
  yield* escapeCheck(computing('  run tick()\n  return 1\n'), 'helper\\.silk:6:3: error\\[OWN0016\\]')
  yield* escapeCheck(computing('  return 3\n'), '^$')
  // `Source.read` and `Source.text` embed files of the package at compile time. An edit to an
  // embedded file rebuilds with its new contents, an edit replay reruns only the units that read
  // it, and a path outside the package or naming no file is refused.
  const embeds = join(directory, 'embeds')
  yield* fs.makeDirectory(join(embeds, 'src'), { recursive: true })
  yield* fs.makeDirectory(join(embeds, 'shaders'), { recursive: true })
  yield* fs.writeFileString(join(embeds, 'silk.toml'), '[package]\nname = "embeds"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n')
  yield* fs.writeFile(join(embeds, 'shaders/b.bin'), new Uint8Array([1, 255, 3]))
  const embedMain = (path: string) => 'import silk.build.source { Source }\nimport silk.num.usize\n\npub fn main() -> i32 {\n'
    + `  let bytes = Source.read("${path}")\n  let text = Source.text("shaders/a.wgsl")\n  if bytes[1] != 255 { return 100 }\n`
    + '  return usize.toI32(bytes.length + Intrinsic.stringByteLength(text))\n}\n'
  const embedsExecutable = join(embeds, `build/${hostTarget}/dev/embeds`)
  const embedBuild = Effect.fnUntraced(function* (expected: number) {
    const built = yield* invoke(silk, ['build', '--stdlib', standardLibrary], embeds, splitEnvironment)
    assert.equal(built.status, 0, built.stderr)
    const ran = yield* invoke(embedsExecutable, [], embeds, splitEnvironment)
    assert.equal(ran.status, expected, ran.stderr)
  })
  yield* fs.writeFileString(join(embeds, 'shaders/a.wgsl'), 'abcd')
  yield* fs.writeFileString(join(embeds, 'src/main.silk'), embedMain('shaders/b.bin'))
  yield* embedBuild(7)
  yield* fs.writeFileString(join(embeds, 'shaders/a.wgsl'), 'abcdef')
  yield* embedBuild(9)
  yield* fs.writeFileString(
    join(embeds, 'replay.toml'),
    '[[edit]]\nkind = "embedded"\nmodule = "shaders/a.wgsl"\nfind = "abc"\nreplace = "abcabc"\n',
  )
  const replay = yield* invoke(silk, ['check', '--stdlib', standardLibrary, '--replay', 'replay.toml'], embeds, splitEnvironment)
  assert.equal(replay.status, 0, replay.stdout + replay.stderr)
  const unitsRun = [...(replay.stdout + replay.stderr).matchAll(/silk-replay step=[1-9]\d* .*?units-run=(\d+)/g)].map((match) => Number(match[1]))
  assert.ok(unitsRun.length > 0 && unitsRun.every((units) => units < 10), `an embedded edit reran ${unitsRun.join(', ')} units`)
  const refusedEmbed = Effect.fnUntraced(function* (path: string, message: RegExp) {
    yield* fs.writeFileString(join(embeds, 'src/main.silk'), embedMain(path))
    const built = yield* invoke(silk, ['build', '--stdlib', standardLibrary], embeds, splitEnvironment)
    assert.notEqual(built.status, 0, 'a refused embed fails the build')
    assert.match(built.stdout + built.stderr, message)
  })
  yield* refusedEmbed('shaders/missing.bin', /cannot embed "shaders\/missing\.bin": no such file in package embeds/)
  yield* refusedEmbed('../outside.bin', /cannot embed "\.\.\/outside\.bin": the path must be relative to the package's directory/)
  // `Source.compressed` and `Source.compressedText` keep a file as one Zstandard frame, and the
  // program expands it to the bytes the build read: a file that shrinks, an empty one, and one
  // too short to shrink. Text that is not UTF-8 is refused where it is embedded.
  const embedLong = 'fn shade(position: vec4<f32>) -> vec4<f32> { return position * 0.5; } // λ\n'.repeat(64)
  yield* fs.writeFileString(join(embeds, 'shaders/long.wgsl'), embedLong)
  yield* fs.writeFileString(join(embeds, 'shaders/empty.bin'), '')
  const compressedMain = (text: string) =>
    'import silk.build.source { Compressed, CompressedText, Source }\nimport silk.collections.bytes { Bytes }\n'
    + 'import silk.core.effect { Effect }\nimport silk.mem.allocator { Allocator, OutOfMemoryError }\n'
    + 'import silk.text.string { String }\n\npub effect fn main() -> i32 ! OutOfMemoryError {\n'
    + '  let mut allocator = Allocator.systemAllocatorProvider()\n  let plain = Source.read("shaders/long.wgsl")\n'
    + `  let packed = Source.compressed("shaders/long.wgsl")\n  let text = Source.compressedText("${text}")\n`
    + '  if Compressed.length(&packed) != plain.length || CompressedText.length(&text) != plain.length { return 1 }\n'
    + '  if Compressed.compressedLength(&packed) * 4 > plain.length { return 2 }\n'
    + '  if CompressedText.compressedLength(&text) != Compressed.compressedLength(&packed) { return 3 }\n'
    + '  let bytes = run Compressed.bytes(&packed) |> Effect.provideMut<Allocator>(&mut allocator)\n'
    + '  let expanded = Bytes.asSlice(&bytes)\n  if expanded.length != plain.length { return 4 }\n'
    + '  let mut at: usize = 0\n  while at < plain.length {\n    if expanded[at] != plain[at] { return 5 }\n    at = at + 1\n  }\n'
    + '  let owned = run CompressedText.text(&text) |> Effect.provideMut<Allocator>(&mut allocator)\n'
    + '  let spelled = String.ownedUtf8Bytes(&owned)\n  if spelled.length != plain.length || spelled[plain.length - 3] != 206 { return 6 }\n'
    + '  let empty = Source.compressed("shaders/empty.bin")\n'
    + '  let nothing = run Compressed.bytes(&empty) |> Effect.provideMut<Allocator>(&mut allocator)\n'
    + '  if Compressed.length(&empty) != 0 || Bytes.length(&nothing) != 0 { return 7 }\n'
    + '  let short = Source.compressed("shaders/b.bin")\n'
    + '  let raw = run Compressed.bytes(&short) |> Effect.provideMut<Allocator>(&mut allocator)\n'
    + '  if Bytes.length(&raw) != 3 || Bytes.asSlice(&raw)[1] != 255 { return 8 }\n  return 42\n}\n'
  yield* fs.writeFileString(join(embeds, 'src/main.silk'), compressedMain('shaders/long.wgsl'))
  yield* embedBuild(42)
  yield* fs.writeFileString(join(embeds, 'src/main.silk'), compressedMain('shaders/b.bin'))
  const refusedText = yield* invoke(silk, ['build', '--stdlib', standardLibrary], embeds, splitEnvironment)
  assert.notEqual(refusedText.status, 0, 'compressed text that is not UTF-8 was embedded')
  assert.match(refusedText.stdout + refusedText.stderr, /main\.silk:11:14: error\[SEM0176\] .*cannot embed "shaders\/b\.bin" as text/)
  // A dependency embeds its own files, and the package that depends on it reads them as bytes in
  // a check and in a build: an embedded file is never parsed, so it need not be Silk. A check
  // server reads an embedded file again before each check, from the directory of the package
  // that embeds it.
  const embedLibrary = join(directory, 'embed-library')
  const embedApp = join(directory, 'embed-app')
  yield* fs.makeDirectory(join(embedLibrary, 'src'), { recursive: true })
  yield* fs.makeDirectory(join(embedLibrary, 'js'), { recursive: true })
  yield* fs.makeDirectory(join(embedApp, 'src'), { recursive: true })
  yield* fs.writeFileString(
    join(embedLibrary, 'silk.toml'),
    '[package]\nname = "embed-library"\nversion = "0.1.0"\nsilk-version = "' + releasePin + '"\nexports = ["library"]\n',
  )
  yield* fs.writeFileString(join(embedLibrary, 'js/index.js'), 'export const hello = () => `hi ${1 + 1}`;\n')
  yield* fs.writeFileString(
    join(embedLibrary, 'src/library.silk'),
    'import silk.build.source { Source }\n\npub fn script() -> &\'static [u8] {\n  return Source.read("js/index.js")\n}\n',
  )
  yield* fs.writeFileString(
    join(embedApp, 'silk.toml'),
    '[package]\nname = "embed-app"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n\n[dependencies]\nlibrary = { path = "../embed-library", package = "embed-library" }\n',
  )
  yield* fs.writeFileString(
    join(embedApp, 'src/main.silk'),
    'import library.library { script }\nimport silk.num.usize\n\npub fn main() -> i32 {\n  return usize.toI32(script().length)\n}\n',
  )
  const embedCheck = Effect.fnUntraced(function* (cwd: string, claim: string) {
    const checked = yield* invoke(silk, ['check', '--stdlib', standardLibrary], cwd, splitEnvironment)
    assert.equal(checked.status, 0, `${claim}: ${checked.stdout}${checked.stderr}`)
  })
  const embedAppRun = Effect.fnUntraced(function* (expected: number) {
    const ran = yield* invoke(silk, ['run', '--stdlib', standardLibrary], embedApp, splitEnvironment)
    assert.equal(ran.status, expected, ran.stderr)
  })
  yield* embedCheck(embedApp, 'a dependency\'s embedded JavaScript was checked as Silk')
  yield* embedAppRun(42)
  yield* embedCheck(embedApp, 'a second check lost a dependency\'s embedded file')
  yield* fs.writeFileString(join(embedLibrary, 'js/index.js'), 'export const hello = () => `hello ${1 + 1}`;\n')
  yield* embedCheck(embedApp, 'a check after an edit lost a dependency\'s embedded file')
  yield* embedAppRun(45)
  yield* embedCheck(embedLibrary, 'a package\'s own embedded file was not read')
  yield* embedCheck(embedLibrary, 'a second check lost a package\'s own embedded file')
  // A check that reused the cache leaves no server behind, so an edit of a module it reused is
  // refused as `--no-server` refuses it; a server a cold check left sweeps a module an edit newly
  // imports (#3116).
  const served = join(directory, 'served-edits')
  yield* fs.makeDirectory(join(served, 'src'), { recursive: true })
  yield* fs.writeFileString(join(served, 'silk.toml'), '[package]\nname = "served-edits"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n')
  yield* fs.writeFileString(join(served, 'src/other.silk'), 'pub fn helper() -> i32 { return 1 }\n')
  yield* fs.writeFileString(
    join(served, 'src/main.silk'),
    'import other\nimport third\npub fn main() -> i32 { return other.helper() - third.t() }\n',
  )
  const servedCheck = Effect.fnUntraced(function* (options: ReadonlyArray<string>) {
    return yield* invoke(silk, ['check', ...options, '--stdlib', standardLibrary], served, splitEnvironment)
  })
  const missingModule = yield* servedCheck(['--no-server'])
  assert.match(missingModule.stdout + missingModule.stderr, /main\.silk:2:8: error\[MOD0001\]/)
  yield* fs.writeFileString(join(served, 'src/main.silk'), 'import other\npub fn main() -> i32 { return other.helper() - 1 }\n')
  const reused = yield* servedCheck([])
  assert.equal(reused.status, 0, reused.stdout + reused.stderr)
  yield* fs.writeFileString(join(served, 'src/other.silk'), 'import third\npub fn helper() -> i32 { return third.t() }\n')
  const servedEdit = yield* servedCheck([])
  assert.match(servedEdit.stdout + servedEdit.stderr, /other\.silk:1:8: error\[MOD0001\]/, 'a check missed an edit of a module the cache answered')
  yield* fs.remove(join(served, 'build'), { recursive: true })
  yield* fs.writeFileString(join(served, 'src/other.silk'), 'pub fn helper() -> i32 { return 1 }\n')
  // Nothing imports `extra` yet; a file added later would change the program's shape instead.
  yield* fs.writeFileString(join(served, 'src/extra.silk'), 'pub fn more() -> i32 { return true }\n')
  const coldServer = yield* servedCheck([])
  assert.equal(coldServer.status, 0, coldServer.stdout + coldServer.stderr)
  yield* fs.writeFileString(join(served, 'src/main.silk'), 'import other\nimport extra\npub fn main() -> i32 { return other.helper() + extra.more() }\n')
  const newlyImported = yield* servedCheck([])
  assert.match(newlyImported.stdout + newlyImported.stderr, /extra\.silk:1:\d+: error\[SEM0129\]/, 'the check server did not sweep a newly imported module')
  // Every check reports a syntax error while it stays, not only the first one after the edit.
  yield* fs.writeFileString(join(served, 'src/extra.silk'), 'pub fn more() -> i32 { return 1 \n')
  for (const attempt of ['first', 'second']) {
    const broken = yield* servedCheck(['--no-server'])
    assert.match(broken.stdout + broken.stderr, /extra\.silk:2:1: error\[PAR0001\]/, `the ${attempt} check missed a syntax error`)
  }
  // A static fn reads the length of an embedded file while the package compiles.
  yield* fs.writeFileString(
    join(embedLibrary, 'src/library.silk'),
    'import silk.build.source { Source }\n\npub fn script() -> &\'static [u8] {\n  return Source.read("js/index.js")\n}\n\n'
      + 'static fn measured() -> usize {\n  return Source.read("js/index.js").length\n}\n\npub fn size() -> usize {\n  return measured()\n}\n',
  )
  yield* fs.writeFileString(
    join(embedApp, 'src/main.silk'),
    'import library.library { script, size }\nimport silk.num.usize\n\npub fn main() -> i32 {\n  if script().length != size() { return 1 }\n  return usize.toI32(size())\n}\n',
  )
  yield* embedAppRun(45)
  // `silk pack` refuses an archive that would lack a file its sources embed, since a package that
  // depends on the archive reads the file from it; naming the file in `include` packs it.
  const embedPack = Effect.fnUntraced(function* () {
    return yield* invoke(
      silk,
      ['pack', '--output', join(directory, 'embed-packed'), '--stdlib', standardLibrary],
      embedLibrary,
      splitEnvironment,
    )
  })
  // Only the modules the package's check reads count: a module nothing imports, as a test module
  // is, may embed a fixture the archive leaves out. `--list` still lists.
  yield* fs.makeDirectory(join(embedLibrary, 'fixtures'), { recursive: true })
  yield* fs.writeFileString(join(embedLibrary, 'fixtures/case.txt'), 'fixture\n')
  yield* fs.writeFileString(
    join(embedLibrary, 'src/tests.silk'),
    'import silk.build.source { Source }\n\npub fn fixture() -> &\'static [u8] { return Source.read("fixtures/case.txt") }\n',
  )
  const embedListed = yield* invoke(silk, ['pack', '--list'], embedLibrary, splitEnvironment)
  assert.equal(embedListed.status, 0, embedListed.stdout + embedListed.stderr)
  assert.match(embedListed.stdout, /^src\/library\.silk$/m)
  const unpacked = yield* embedPack()
  assert.notEqual(unpacked.status, 0, 'an archive without an embedded file was packed')
  assert.match(
    unpacked.stderr,
    /silk pack: embed-library: module library\.silk embeds js\/index\.js, which the archive would not hold; add it to \[package\]\.include/,
  )
  assert.doesNotMatch(unpacked.stderr, /fixtures/)
  yield* fs.writeFileString(
    join(embedLibrary, 'silk.toml'),
    '[package]\nname = "embed-library"\nversion = "0.1.0"\nsilk-version = "' + releasePin + '"\nexports = ["library"]\ninclude = ["js"]\n',
  )
  const packedEmbed = yield* embedPack()
  assert.equal(packedEmbed.status, 0, packedEmbed.stdout + packedEmbed.stderr)
  // Shared system cache: default under `$SILK_HOME/cache/v1`, opt-out to workspace mode,
  // cross-project reuse with scope isolation for same-named packages, hash invariance,
  // project-scoped `silk clean`, and `silk cache {path, info, prune, clean}`.
  const sharedCacheRoot = join(directory, 'shared-cache-suite')
  const sharedHome = join(sharedCacheRoot, 'silk-home')
  const customCache = join(sharedCacheRoot, 'custom-cache')
  const projectA = join(sharedCacheRoot, 'a/app')
  const projectB = join(sharedCacheRoot, 'b/app')
  const makeSharedEnv = (overrides: Record<string, string | undefined> = {}) => {
    const next: NodeJS.ProcessEnv = { ...process.env, SILK_CLANG: clang, SILK_HOME: sharedHome }
    delete next.SILK_CACHE_DIR
    delete next.SILK_CACHE_MODE
    delete next.SILK_CACHE_MAX_SIZE
    delete next.SILK_CACHE_MAX_AGE_DAYS
    for (const [key, value] of Object.entries(overrides)) {
      if (value === undefined) delete next[key]
      else next[key] = value
    }
    return next
  }
  const sharedEnv = makeSharedEnv()
  const writeSharedApp = Effect.fnUntraced(function* (root: string, delta: number) {
    yield* fs.makeDirectory(join(root, 'src'), { recursive: true })
    yield* fs.makeDirectory(join(root, 'c'), { recursive: true })
    yield* fs.writeFileString(
      join(root, 'silk.toml'),
      '[package]\nname = "app"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n',
    )
    yield* writePlan(root, '  plan = Plan.compileC(plan, sourcePath("c/helper.c"))')
    yield* fs.writeFileString(
      join(root, 'c/helper.c'),
      'int shared_helper_value(void) { return 20; }\n',
    )
    yield* fs.writeFileString(
      join(root, 'src/main.silk'),
      `unsafe extern "C" fn shared_helper_value() -> i32\n\npub fn main() -> i32 {\n  return unsafe shared_helper_value() + ${delta}\n}\n`,
    )
  })
  yield* writeSharedApp(projectA, 3)
  yield* writeSharedApp(projectB, 7)
  // `silk cache path` reports `$SILK_HOME/cache/v1` by default, `workspace` under `--cache-mode workspace`,
  // and `<custom>/v1` under `--cache-dir <custom>`.
  const defaultPath = yield* invoke(silk, ['cache', 'path'], projectA, sharedEnv)
  assert.equal(defaultPath.status, 0, defaultPath.stderr)
  assert.equal(defaultPath.stdout.trim(), join(sharedHome, 'cache/v1'))
  const workspacePath = yield* invoke(silk, ['cache', 'path', '--cache-mode', 'workspace'], projectA, sharedEnv)
  assert.equal(workspacePath.status, 0, workspacePath.stderr)
  assert.equal(workspacePath.stdout.trim(), 'workspace')
  const customPath = yield* invoke(silk, ['cache', 'path', '--cache-dir', customCache], projectA, sharedEnv)
  assert.equal(customPath.status, 0, customPath.stderr)
  assert.equal(customPath.stdout.trim(), join(customCache, 'v1'))
  const conflictingCacheFlags = yield* invoke(
    silk,
    ['cache', 'path', '--cache-mode', 'workspace', '--cache-dir', customCache],
    projectA,
    sharedEnv,
  )
  assert.notEqual(conflictingCacheFlags.status, 0)
  // `$SILK_HOME/settings.toml` can default to workspace mode, and `--cache-mode shared` overrides it.
  yield* fs.makeDirectory(sharedHome, { recursive: true })
  yield* fs.writeFileString(join(sharedHome, 'settings.toml'), '[cache]\nmode = "workspace"\n')
  const settingsWorkspacePath = yield* invoke(silk, ['cache', 'path'], projectA, sharedEnv)
  assert.equal(settingsWorkspacePath.status, 0, settingsWorkspacePath.stderr)
  assert.equal(settingsWorkspacePath.stdout.trim(), 'workspace')
  const cliOverridesSettings = yield* invoke(silk, ['cache', 'path', '--cache-mode', 'shared'], projectA, sharedEnv)
  assert.equal(cliOverridesSettings.status, 0, cliOverridesSettings.stderr)
  assert.equal(cliOverridesSettings.stdout.trim(), join(sharedHome, 'cache/v1'))
  yield* fs.remove(join(sharedHome, 'settings.toml'))
  // Let `c/helper.c` settle past the 2-second mtime/ctime race guard so shared native publishing runs.
  yield* Effect.sleep('2500 millis')
  // Building two separate projects both named `app` with `--debug false` (omitting `-g`, since
  // dev `-g` intentionally keeps checkout-local native debug paths) shares objects, native `.o`,
  // and stdlib semantic caches under `$SILK_HOME/cache/v1`, keeps their scopes isolated, and
  // leaves no `build/cache` in either project.
  const builtA = yield* invoke(silk, ['run', '--debug', 'false', '--stdlib', standardLibrary], projectA, sharedEnv)
  assert.equal(builtA.status, 23, builtA.stderr)
  assert.equal(yield* fs.exists(join(projectA, 'build/cache')), false)
  assert.equal(yield* fs.exists(join(projectA, `build/${hostTarget}/dev/units`)), false)
  const sharedV1 = join(sharedHome, 'cache/v1')
  assert.equal(yield* fs.exists(join(sharedV1, 'objects')), true)
  assert.equal(yield* fs.exists(join(sharedV1, 'native')), true)
  const listNativeFiles = Effect.fnUntraced(function* () {
    const out: string[] = []
    const shards = yield* fs.readDirectory(join(sharedV1, 'native'))
    for (const shard of shards) {
      const shardPath = join(sharedV1, 'native', shard)
      const files = yield* fs.readDirectory(shardPath)
      for (const file of files) out.push(join(shardPath, file))
    }
    return out
  })
  const nativeAfterA = yield* listNativeFiles()
  const nativeObjectsAfterA = nativeAfterA.filter((p) => p.endsWith('.o'))
  const nativeManifestsAfterA = nativeAfterA.filter((p) => p.endsWith('.manifest'))
  assert.equal(nativeObjectsAfterA.length, 1, `expected 1 shared native .o after project A, found ${nativeObjectsAfterA.join(', ')}`)
  assert.equal(nativeManifestsAfterA.length, 1, `expected 1 shared native .manifest after project A, found ${nativeManifestsAfterA.join(', ')}`)
  const nativeObjBytes = yield* fs.readFile(nativeObjectsAfterA[0])
  assert.equal(
    Buffer.from(nativeObjBytes).includes(Buffer.from(projectA)),
    false,
    'shared native .o must not embed checkout-absolute path',
  )
  const semanticCompilers = (yield* fs.readDirectory(join(sharedV1, 'semantic'))).filter(
    (name) => name !== 'compilers' && !name.endsWith('.lock'),
  )
  assert.equal(semanticCompilers.length, 1, `expected one compiler tag in shared semantic cache, found ${semanticCompilers.join(', ')}`)
  const compilerTag = semanticCompilers[0]
  const scopesDir = join(sharedV1, 'semantic', compilerTag, 'scopes')
  const scopesAfterA = (yield* fs.readDirectory(scopesDir)).filter((name) => !name.endsWith('.lock'))
  assert.equal(scopesAfterA.length, 1, `expected one scope after project A, found ${scopesAfterA.join(', ')}`)
  assert.equal(yield* fs.exists(join(sharedV1, 'semantic', compilerTag, 'deps/silk')), true)
  assert.equal(yield* fs.exists(join(sharedV1, 'semantic', compilerTag, 'deps/app')), true)
  const appMarkersAfterA = yield* fs.readDirectory(join(sharedV1, 'semantic', compilerTag, 'deps/app'))
  assert.equal(
    appMarkersAfterA.some((name) => name.startsWith('check-')),
    true,
    `expected check- marker under deps/app, found ${appMarkersAfterA.join(', ')}`,
  )
  // A cold checkout of project A (`projectACopy`) seeds its check cache from project A, persists
  // its own scope image on first check, and shares packs cleanly across `--backend direct`.
  const projectACopy = join(sharedCacheRoot, 'project-a-copy')
  yield* fs.copy(projectA, projectACopy)
  yield* fs.remove(join(projectACopy, 'build'), { recursive: true, force: true })
  const checkedACopy = yield* invoke(silk, ['check', '--no-server', '--stdlib', standardLibrary], projectACopy, sharedEnv)
  assert.equal(checkedACopy.status, 0, checkedACopy.stderr)
  const scopesAfterACopy = (yield* fs.readDirectory(scopesDir)).filter((name) => !name.endsWith('.lock'))
  assert.equal(scopesAfterACopy.length, 2, `expected cold sibling copy to persist its own scope, found ${scopesAfterACopy.join(', ')}`)
  const directACopy = yield* invoke(silk, ['build', '--backend', 'direct', '--debug', 'false', '--stdlib', standardLibrary], projectACopy, sharedEnv)
  assert.equal(directACopy.status, 0, directACopy.stderr)
  yield* fs.remove(join(projectACopy, 'build'), { recursive: true, force: true })
  const cleanedACopy = yield* invoke(silk, ['clean'], projectACopy, sharedEnv)
  assert.equal(cleanedACopy.status, 0, cleanedACopy.stderr)
  const builtB = yield* invoke(silk, ['run', '--debug', 'false', '--stdlib', standardLibrary], projectB, sharedEnv)
  assert.equal(builtB.status, 27, builtB.stderr)
  assert.equal(yield* fs.exists(join(projectB, 'build/cache')), false)
  const nativeAfterB = yield* listNativeFiles()
  const nativeObjectsAfterB = nativeAfterB.filter((p) => p.endsWith('.o'))
  assert.equal(
    nativeObjectsAfterB.length,
    1,
    `expected project B to reuse project A's shared native .o, found ${nativeObjectsAfterB.join(', ')}`,
  )
  const scopesAfterB = (yield* fs.readDirectory(scopesDir)).filter((name) => !name.endsWith('.lock'))
  assert.equal(scopesAfterB.length, 2, `expected two isolated scopes for same-named apps, found ${scopesAfterB.join(', ')}`)
  // `silk hash` is invariant between shared and workspace cache modes.
  const hashShared = yield* invoke(silk, ['hash', '--stdlib', standardLibrary], projectA, sharedEnv)
  assert.equal(hashShared.status, 0, hashShared.stderr)
  const hashWorkspace = yield* invoke(
    silk,
    ['hash', '--cache-mode', 'workspace', '--stdlib', standardLibrary],
    projectA,
    sharedEnv,
  )
  assert.equal(hashWorkspace.status, 0, hashWorkspace.stderr)
  assert.equal(hashShared.stdout.trim(), hashWorkspace.stdout.trim())
  // `silk cache info` reports shared mode, path, categories, and limits on stdout.
  const cacheInfo = yield* invoke(silk, ['cache', 'info'], projectA, sharedEnv)
  assert.equal(cacheInfo.status, 0, cacheInfo.stderr)
  assert.match(cacheInfo.stdout, /^Mode: shared$/m)
  assert.match(cacheInfo.stdout, /^Total: .* \(\d+ files\)$/m)
  assert.match(cacheInfo.stdout, /^  semantic: /m)
  assert.match(cacheInfo.stdout, /^  objects: /m)
  assert.match(cacheInfo.stdout, /^  native: /m)
  assert.match(cacheInfo.stdout, /^Limits: max-size=/m)
  // `silk clean` in project A removes project A's `build/` and its shared scope, leaving project B's scope
  // and shared objects intact.
  const cleanedA = yield* invoke(silk, ['clean'], projectA, sharedEnv)
  assert.equal(cleanedA.status, 0, cleanedA.stderr)
  assert.equal(yield* fs.exists(join(projectA, 'build')), false)
  const scopesAfterCleanA = (yield* fs.readDirectory(scopesDir)).filter((name) => !name.endsWith('.lock'))
  assert.equal(scopesAfterCleanA.length, 1, `expected only project B's scope after cleaning A, found ${scopesAfterCleanA.join(', ')}`)
  assert.equal(yield* fs.exists(join(sharedV1, 'objects')), true)
  // `silk cache prune --max-size 0` respects the 1-hour grace window unless `--force` is passed.
  const gracePruned = yield* invoke(silk, ['cache', 'prune', '--max-size', '0'], projectB, sharedEnv)
  assert.equal(gracePruned.status, 0, gracePruned.stderr)
  assert.match(gracePruned.stdout, /^Pruned 0 files, 0 directories /m)
  // `--dry-run --force --max-size 0` previews evictions without deleting files.
  const dryPruned = yield* invoke(
    silk,
    ['cache', 'prune', '--dry-run', '--force', '--max-size', '0'],
    projectB,
    sharedEnv,
  )
  assert.equal(dryPruned.status, 0, dryPruned.stderr)
  assert.match(dryPruned.stdout, /^Would prune [1-9]\d* files, /m)
  // `silk cache prune --force --max-size 0` bypasses the grace window and evicts immediately.
  const pruned = yield* invoke(
    silk,
    ['cache', 'prune', '--force', '--max-size', '0'],
    projectB,
    sharedEnv,
  )
  assert.equal(pruned.status, 0, pruned.stderr)
  assert.match(pruned.stdout, /^Pruned [1-9]\d* files, /m)
  // `silk clean --cache` removes project B's `build/` and clears the shared cache while keeping
  // `<sharedRoot>/gc.lock` persistent.
  const cleanedAll = yield* invoke(silk, ['clean', '--cache'], projectB, sharedEnv)
  assert.equal(cleanedAll.status, 0, cleanedAll.stderr)
  assert.match(cleanedAll.stdout, /^Cleared /m)
  assert.equal(yield* fs.exists(join(projectB, 'build')), false)
  assert.equal(yield* fs.exists(join(sharedV1, 'gc.lock')), true)
  assert.equal(yield* fs.exists(join(sharedV1, 'semantic', compilerTag)), false)
  // `--cache-mode workspace` still places caches inside `<project>/build/cache` when opted into.
  const workspaceBuild = yield* invoke(
    silk,
    ['run', '--cache-mode', 'workspace', '--stdlib', standardLibrary],
    projectA,
    sharedEnv,
  )
  assert.equal(workspaceBuild.status, 23, workspaceBuild.stderr)
  assert.equal(yield* fs.exists(join(projectA, 'build/cache/app')), true)
  assert.equal(yield* fs.exists(join(sharedV1, 'semantic', compilerTag)), false)
  // Task-only and test-only workspace members work under --package and --workspace; dual-root
  // packages build main.silk, check and test all roots without duplicate diagnostics or test runs,
  // and document lib.silk + exports; [package].main and [package].kind are rejected.
  {
    const phase2Ws = join(directory, 'phase2-workspace')
    const taskOnlyMember = join(phase2Ws, 'tasks-only')
    const testOnlyMember = join(phase2Ws, 'test-only')
    const appMember = join(phase2Ws, 'app')
    yield* fs.makeDirectory(join(taskOnlyMember, 'src'), { recursive: true })
    yield* fs.makeDirectory(join(testOnlyMember, 'src'), { recursive: true })
    yield* fs.makeDirectory(join(appMember, 'src'), { recursive: true })
    yield* fs.writeFileString(
      join(phase2Ws, 'silk.toml'),
      '[workspace]\nmembers = ["tasks-only", "test-only", "app"]\n',
    )
    yield* fs.writeFileString(
      join(taskOnlyMember, 'silk.toml'),
      '[package]\nname = "tasks-only"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n',
    )
    yield* fs.writeFileString(
      join(taskOnlyMember, 'src/helper.silk'),
      'pub fn pingValue() -> i32 {\n  return 27\n}\n',
    )
    yield* fs.writeFileString(
      join(taskOnlyMember, 'tasks.silk'),
      [
        'import silk.cli.command { Command, CommandLine }',
        'import silk.cli.task { Task, TaskError, TaskSet }',
        'import silk.mem.allocator { Allocator, OutOfMemoryError }',
        'import silk.system.host_input { HostInput }',
        'import silk.text.string { String }',
        '',
        'const DESCRIPTION: string<\'static> = "Tasks-only member fixture"',
        'union Tasks {',
        '  Ping,',
        '}',
        'impl CommandLine for Tasks {',
        '  static fn command() -> Command<Tasks> { return Command<Tasks>.make("tasks", DESCRIPTION) }',
        '}',
        'impl TaskSet for Tasks {',
        '  effect fn perform(self: Self) -> () ! TaskError | OutOfMemoryError ? &mut Allocator {',
        '    match move self {',
        '      Tasks.Ping => { fail TaskError { message: run String.copy("pong"), status: 27 } }',
        '    }',
        '  }',
        '}',
        'pub effect fn main() -> i32 ? &mut HostInput { return run Task.main<Tasks>() }',
        '',
      ].join('\n'),
    )
    yield* fs.writeFileString(
      join(testOnlyMember, 'silk.toml'),
      '[package]\nname = "test-only"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n',
    )
    yield* fs.writeFileString(
      join(testOnlyMember, 'src/tests.silk'),
      'import silk.testing.testing { AssertionError, Testing }\n\ntest effect fn onlyTestRuns() -> ()\n  ! AssertionError<\'static> {\n  run Testing.expect(2 + 2 == 4, "test-only member runs")\n}\n',
    )
    yield* fs.writeFileString(
      join(appMember, 'silk.toml'),
      '[package]\nname = "app"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n',
    )
    yield* fs.writeFileString(
      join(appMember, 'src/main.silk'),
      'pub fn main() -> i32 {\n  return 3\n}\n\ntest fn appRuns() -> () {}\n',
    )

    const wsEnv = { ...process.env, SILK_CLANG: clang }
    for (const args of [
      ['check', '--stdlib', standardLibrary, '--package', 'tasks-only'],
      ['build', '--stdlib', standardLibrary, '--package', 'tasks-only'],
      ['test', '--stdlib', standardLibrary, '--package', 'tasks-only'],
      ['check', '--stdlib', standardLibrary, '--package', 'test-only'],
      ['build', '--stdlib', standardLibrary, '--package', 'test-only'],
      ['test', '--no-cache', '--stdlib', standardLibrary, '--package', 'test-only'],
      ['check', '--stdlib', standardLibrary, '--workspace'],
      ['build', '--stdlib', standardLibrary, '--workspace'],
      ['test', '--no-cache', '--stdlib', standardLibrary, '--workspace'],
      ['format', '--check'],
    ]) {
      const result = yield* invoke(silk, args, phase2Ws, wsEnv, 120_000)
      assert.equal(result.status, 0, `${args.join(' ')}: ${result.stdout}${result.stderr}`)
    }
    const pinged = yield* invoke(
      silk,
      ['task', '--stdlib', standardLibrary, '--package', 'tasks-only', 'ping'],
      phase2Ws,
      wsEnv,
      120_000,
    )
    assert.equal(pinged.status, 27, pinged.stderr)
    assert.match(pinged.stderr, /pong/)

    const runTestOnly = yield* invoke(
      silk,
      ['run', '--stdlib', standardLibrary, '--package', 'test-only'],
      phase2Ws,
      wsEnv,
    )
    assert.notEqual(runTestOnly.status, 0, 'test-only member has no executable root to run')

    const dualRoot = join(directory, 'dual-root')
    yield* fs.makeDirectory(join(dualRoot, 'src'), { recursive: true })
    yield* fs.writeFileString(
      join(dualRoot, 'silk.toml'),
      '[package]\nname = "dual-root"\nversion = "0.1.0"\nexports = ["lib"]\nsilk-version = "0.0.0"\n',
    )
    yield* fs.writeFileString(
      join(dualRoot, 'src/shared.silk'),
      'import silk.num.u64\n\npub fn base() -> i32 {\n  return 3\n}\n',
    )
    yield* fs.writeFileString(
      join(dualRoot, 'src/lib.silk'),
      'import shared\n\n/// Doubles `n`.\npub fn double(n: i32) -> i32 {\n  return n * 2\n}\n\ntest fn libTest() -> () {\n  let _v = shared.base()\n}\n',
    )
    yield* fs.writeFileString(
      join(dualRoot, 'src/main.silk'),
      'import shared\nimport lib { double }\n\npub fn main() -> i32 {\n  return double(shared.base())\n}\n\ntest fn mainTest() -> () {}\n',
    )
    const dualCheck = yield* invoke(silk, ['check', '--stdlib', standardLibrary], dualRoot, wsEnv)
    assert.equal(dualCheck.status, 1, dualCheck.stderr)
    assert.equal(
      dualCheck.stderr.match(/warning\[MOD0007\] Import `u64` is never used/g)?.length ?? 0,
      1,
      `shared warning should be emitted once across dual roots: ${dualCheck.stderr}`,
    )
    yield* fs.writeFileString(
      join(dualRoot, 'src/shared.silk'),
      'pub fn base() -> i32 {\n  return 3\n}\n',
    )
    const dualCleanCheck = yield* invoke(silk, ['check', '--stdlib', standardLibrary], dualRoot, wsEnv)
    assert.equal(dualCleanCheck.status, 0, dualCleanCheck.stderr)
    const dualBuilt = yield* invoke(silk, ['build', '--stdlib', standardLibrary], dualRoot, wsEnv)
    assert.equal(dualBuilt.status, 0, dualBuilt.stderr)
    const dualRan = yield* invoke(join(dualRoot, `build/${hostTarget}/dev/dual-root`), [], dualRoot)
    assert.equal(dualRan.status, 6, dualRan.stderr)
    const dualTested = yield* invoke(
      silk,
      ['test', '--no-cache', '--stdlib', standardLibrary],
      dualRoot,
      wsEnv,
    )
    assert.equal(dualTested.status, 0, dualTested.stderr)
    assert.match(dualTested.stdout, /Tests  2 passed, 0 failed \(0 cached, 2 executed, 2 selected, 2 discovered\)/)
    const dualDoc = yield* invoke(silk, ['doc', '--stdlib-root', standardLibrary], dualRoot, wsEnv)
    assert.equal(dualDoc.status, 0, dualDoc.stderr)
    const docJson = yield* fs.readFileString(join(dualRoot, 'build/documentation.json'))
    assert.ok(docJson.includes('"double"'), 'silk doc documents the library root and its exports')

    for (const [label, extra] of [
      ['rejected-main', 'main = "main.silk"'],
      ['rejected-kind', 'kind = "library"'],
    ]) {
      const invalidPkg = join(directory, label)
      yield* fs.makeDirectory(join(invalidPkg, 'src'), { recursive: true })
      yield* fs.writeFileString(
        join(invalidPkg, 'silk.toml'),
        `[package]\nname = "${label}"\nversion = "0.1.0"\n${extra}\n`,
      )
      yield* fs.writeFileString(join(invalidPkg, 'src/main.silk'), 'pub fn main() -> i32 { return 0 }\n')
      const rejected = yield* invoke(silk, ['check', '--stdlib', standardLibrary], invalidPkg, wsEnv)
      assert.notEqual(rejected.status, 0, `${label} must be rejected`)
    }
  }
  yield* Console.log(
    'Native build CLI: exact LLVM output, Clang bypass, --clang, default linking/cleanup, selector validation, project run, clean, init, compilation definitions, requests, bindings, source root, path dependencies, native source globs and per-file flags, native archives, exports, workspaces, silk change release/history/recovery, retention, runtime requests, format reports, installed standard library, clang on PATH, version, help, check, project test, cached codegen units, build replay, check replay, embedded files, compressed embedded files, embedded files of a dependency, object and static library artifacts, emission stages, and shared system cache passed',
  )
})
const require = createRequire(new URL('../../package.json', import.meta.url))
const { NodeServices }: typeof import('@effect/platform-node') = await import(
  pathToFileURL(require.resolve('@effect/platform-node')).href
)
await Effect.runPromise(program.pipe(Effect.scoped, Effect.provide(NodeServices.layer)))
