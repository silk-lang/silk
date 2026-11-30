// One prebuilt native compiler exercises its private request/build routes together.
import { strict as assert } from 'node:assert'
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

import { isVersion } from './SemVer.mjs'
// The ambient search path; tests prepend their own tools to it.
const ambientPath = Config.String('PATH').pipe(Config.withDefault(''), Effect.orDie)
const encodeJson = Schema.encodeSync(Schema.fromJsonString(Schema.Unknown))
const decodeJson = Schema.decodeUnknownEffect(Schema.fromJsonString(Schema.Unknown))
const decodeRelease = Schema.decodeUnknownEffect(
  Schema.fromJsonString(
    Schema.Struct({
      package: Schema.String,
      version: Schema.String,
      tag: Schema.String,
      prerelease: Schema.Boolean,
      notes: Schema.String,
    }),
  ),
)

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
  // An unused erased contract can trigger discovery, but cannot change an ordinary union's
  // object. Supplying the pre-feature compiler also checks the same source against main.
  const ordinaryUnion = join(directory, 'ordinary-union')
  yield* fs.makeDirectory(ordinaryUnion)
  const unionSource = yield* fs.readFileString(join(repository, 'corpus/native/union-interface-dispatch/main.silk'))
  yield* fs.writeFileString(join(ordinaryUnion, 'main.silk'), unionSource)
  const unionObject = Effect.fnUntraced(function* (producer: string, output: string) {
    const built = yield* invoke(producer, ['build', 'main.silk', '--stdlib', standardLibrary, '--clang', clang,
      '--emit', 'object', '--debug', 'false', '-o', output], ordinaryUnion, process.env, 120_000)
    assert.equal(built.status, 0, built.stderr)
    return yield* fs.readFile(join(ordinaryUnion, output))
  })
  const ordinaryBytes = yield* unionObject(silk, 'ordinary.o')
  if (process.env.SILK_TEST_BASELINE) {
    assert.deepEqual(ordinaryBytes, yield* unionObject(resolve(process.env.SILK_TEST_BASELINE), 'baseline.o'))
  }
  yield* fs.writeFileString(join(ordinaryUnion, 'main.silk'), unionSource +
    '\ninterface Unused { fn read(self: &Self) -> i32 }\nfn unused(p: &any Unused) -> i32 { return p.read() }\n')
  assert.deepEqual(yield* unionObject(silk, 'unused.o'), ordinaryBytes)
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
  // Explicit requests must ignore even malformed manifests and build scripts, while resolving
  // package aliases, supplied parameters, generated modules, and native translation units.
  const requestRoot = join(directory, 'request-fixture')
  yield* fs.makeDirectory(requestRoot, { recursive: true })
  yield* fs.copy(join(repository, 'compiler/fixtures/compilation-request'), requestRoot, { overwrite: true })
  yield* fs.rename(join(requestRoot, 'silk.toml.invalid'), join(requestRoot, 'silk.toml'))
  yield* fs.rename(join(requestRoot, 'build.silk.invalid'), join(requestRoot, 'build.silk'))
  const requestText = (yield* fs.readFileString(join(requestRoot, 'request.toml')))
    .replaceAll('/REQUEST_ROOT', requestRoot).replaceAll('/STDLIB_ROOT', standardLibrary)
  const requestFile = join(requestRoot, 'request.toml')
  yield* fs.writeFileString(requestFile, requestText)
  const requestEnv = { ...process.env, SILK_CLANG: clang }
  const requested = yield* invoke(silk, ['compile', '--request', requestFile], requestRoot, requestEnv, 120_000)
  assert.equal(requested.status, 0, requested.stderr)
  const requestOutput = join(requestRoot, 'program')
  const requestBytes = yield* fs.readFile(requestOutput)
  const requestRan = yield* invoke(requestOutput, [], requestRoot)
  assert.equal(requestRan.status, 0, requestRan.stderr)
  const pipedRequest = yield* invoke(silk, ['compile', '--request', '-'], requestRoot, requestEnv, 120_000, requestText)
  assert.equal(pipedRequest.status, 0, pipedRequest.stderr)
  assert.deepEqual(yield* fs.readFile(requestOutput), requestBytes, 'request file and stdin must emit identical artifacts')
  const wrongVersion = yield* invoke(silk, ['compile', '--request', '-'], requestRoot, requestEnv, 30_000, requestText.replace('version = 1', 'version = 2'))
  assert.equal(wrongVersion.status, 2, wrongVersion.stderr)
  // A generic instantiated by the root belongs to its defining package's backend unit.
  const mixedLog = join(directory, 'mixed-clang.jsonl')
  const mixedClang = join(directory, 'mixed-clang')
  yield* fs.writeFileString(mixedClang, `#!/usr/bin/env python3
import json, os, sys
with open(${encodeJson(mixedLog)}, 'a') as log:
    log.write(json.dumps(sys.argv[1:]) + '\\n')
os.execv(${encodeJson(clang)}, [${encodeJson(clang)}] + sys.argv[1:])
`)
  yield* fs.chmod(mixedClang, 0o755)
  const mixedText = requestText.replace('name = "request-dependency"', 'optimization = "speed"\ndebug = true\nname = "request-dependency"')
  const mixed = yield* invoke(silk, ['compile', '--request', '-'], requestRoot,
    { ...requestEnv, SILK_CLANG: mixedClang }, 120_000, mixedText)
  assert.equal(mixed.status, 0, mixed.stderr)
  assert.equal((yield* invoke(requestOutput, [], requestRoot)).status, 0)
  const generic = (yield* fs.readFileString(`${requestOutput}.symbols`)).split('\n')
    .find((line) => line.endsWith('request-dependency@0.1.0:value.silk::identity'))?.split('\t')[0]
  assert.ok(generic, 'the root must instantiate the dependency generic')
  const calls = yield* Schema.decodeUnknownEffect(Schema.Array(Schema.Array(Schema.String)))(
    yield* decodeJson(`[${(yield* fs.readFileString(mixedLog)).trim().split('\n').join(',')}]`))
  let genericUnits = 0
  for (const call of calls) {
    if (!call.includes('-c') || !call.includes('ir')) continue
    const partial = call[call.indexOf('-o') + 1]
    const object = partial.slice(0, partial.indexOf('.o.') + 2)
    const symbols = yield* invoke(join(dirname(clang), 'llvm-nm'), ['--defined-only', object], requestRoot)
    assert.equal(symbols.status, 0, symbols.stderr)
    if (!symbols.stdout.split('\n').some((line) => line.endsWith(` ${generic}`))) continue
    genericUnits++
    assert.ok(call.includes('-O2') && call.includes('-g'), 'dependency generics use the defining package optimization and debug settings')
    assert.ok(!call.includes('-O0'), 'program defaults must not override package flags')
    // A `speed` unit compiles for ThinLTO, so the link inlines across the package's units.
    assert.ok(call.includes('-flto=thin'), 'a speed package compiles for ThinLTO')
    const listing = yield* invoke(join(dirname(clang), 'llvm-dis'), [object, '-o', '-'], requestRoot)
    assert.equal(listing.status, 0, listing.stderr)
    assert.match(listing.stdout, /!DICompileUnit\(/, 'the dependency object must contain usable debug information')
  }
  assert.equal(genericUnits, 1)
  // Units the program's own `none` settings compile stay native objects outside ThinLTO.
  assert.ok(calls.some((call) => call.includes('-c') && call.includes('ir') && call.includes('-O0') && !call.includes('-flto=thin')),
    'program units keep their own settings')
  // A `speed` package without debug settings of its own takes the standard library functions it
  // reaches into its ThinLTO units, so its calls to them inline.
  yield* fs.writeFileString(mixedLog, '')
  const flowText = requestText.replace('name = "request-dependency"', 'optimization = "speed"\nname = "request-dependency"')
  const flow = yield* invoke(silk, ['compile', '--request', '-'], requestRoot, { ...requestEnv, SILK_CLANG: mixedClang }, 120_000, flowText)
  assert.equal(flow.status, 0, flow.stderr)
  assert.equal((yield* invoke(requestOutput, [], requestRoot)).status, 0)
  const negate = (yield* fs.readFileString(`${requestOutput}.symbols`)).split('\n')
    .find((line) => line.endsWith('silk:silk/num/i32.silk::wrappingNegate'))?.split('\t')[0]
  assert.ok(negate, 'the dependency calls the standard library')
  const flowCalls = yield* Schema.decodeUnknownEffect(Schema.Array(Schema.Array(Schema.String)))(
    yield* decodeJson(`[${(yield* fs.readFileString(mixedLog)).trim().split('\n').join(',')}]`))
  let negateThin = 0
  for (const call of flowCalls) {
    if (!call.includes('-c') || !call.includes('ir')) continue
    const partial = call[call.indexOf('-o') + 1]
    const object = partial.slice(0, partial.indexOf('.o.') + 2)
    const symbols = yield* invoke(join(dirname(clang), 'llvm-nm'), ['--defined-only', object], requestRoot)
    assert.equal(symbols.status, 0, symbols.stderr)
    if (symbols.stdout.split('\n').some((line) => line.endsWith(` ${negate}`))) {
      assert.ok(call.includes('-flto=thin') && call.includes('-O2'), 'a function only the speed package reaches compiles with it')
      negateThin++
    }
  }
  assert.equal(negateThin, 1)
  // A package setting that repeats the program's own changes nothing: a `speed` program with a
  // `speed` dependency stays one module, where calls inline across every module.
  yield* fs.writeFileString(mixedLog, '')
  const sameText = mixedText.replace('optimization = "none"', 'optimization = "speed"').replace('debug = true\n', 'debug = false\n')
  const same = yield* invoke(silk, ['compile', '--request', '-'], requestRoot, { ...requestEnv, SILK_CLANG: mixedClang }, 120_000, sameText)
  assert.equal(same.status, 0, same.stderr)
  assert.equal((yield* invoke(requestOutput, [], requestRoot)).status, 0)
  const sameCalls = (yield* fs.readFileString(mixedLog)).trim().split('\n')
    .filter((line) => line.includes('"-c"') && line.includes('"ir"'))
  assert.equal(sameCalls.length, 1, "a setting equal to the program's compiles the program as one module")
  // Intermediate artifacts retain defining-package settings too. Validate the emitted IR,
  // then feed the other formats back through LLVM to verify they remain consumable.
  for (const [emit, suffix] of [['llvm-ir', 'll'], ['llvm-bitcode', 'bc'], ['assembly', 's'], ['object', 'o']]) {
    const output = join(requestRoot, `mixed.${suffix}`)
    const intermediateText = mixedText.replace('emit = "final"', `emit = "${emit}"`)
      .replace(`output = ${encodeJson(requestOutput)}`, `output = ${encodeJson(output)}`)
    const intermediate = yield* invoke(silk, ['compile', '--request', '-'], requestRoot, requestEnv, 120_000, intermediateText)
    assert.equal(intermediate.status, 0, intermediate.stderr)
    if (emit === 'llvm-ir') {
      const ir = yield* fs.readFileString(output)
      const definition = ir.split('\n').find((line) => line.startsWith('define ') && line.includes(`@${generic}(`))
      assert.ok(definition?.includes('!dbg'), 'the dependency generic keeps its package debug information in merged IR')
    }
    const object = emit === 'object' ? output : join(requestRoot, `mixed-${suffix}.o`)
    if (emit !== 'object') {
      const converted = yield* invoke(clang, ['-c', output, '-o', object], requestRoot)
      assert.equal(converted.status, 0, converted.stderr)
    }
    const symbols = yield* invoke(join(dirname(clang), 'llvm-nm'), ['--defined-only', object], requestRoot)
    assert.equal(symbols.status, 0, symbols.stderr)
    assert.ok(symbols.stdout.split('\n').some((line) => line.endsWith(` ${generic}`)), 'the defining-package unit survives intermediate emission')
  }
  const graphRoot = join(directory, 'graph-fixture')
  yield* fs.makeDirectory(graphRoot, { recursive: true })
  const graphSources = join(directory, 'graph-sources')
  yield* fs.copy(join(repository, 'compiler/fixtures/build-graph'), graphSources)
  const graphProgram = join(directory, 'graph-test')
  const graphBuilt = yield* invoke(silk, ['build', join(graphSources, 'main.silk'),
    '-o', graphProgram, '--stdlib', standardLibrary, '--clang', clang], directory, process.env, 120_000)
  assert.equal(graphBuilt.status, 0, graphBuilt.stderr)
  // The runner hands its standard steps to the compiler, as a task program's does.
  const graphRan = yield* invoke(graphProgram, [], graphRoot, { ...process.env, SILK_COMPILER: silk })
  assert.equal(graphRan.status, 0, graphRan.stderr)
  const staticGraphProgram = join(directory, 'static-graph-test')
  const staticGraphBuilt = yield* invoke(silk, ['build', join(repository, 'compiler/fixtures/build-graph/static.silk'),
    '-o', staticGraphProgram, '--stdlib', standardLibrary, '--clang', clang], directory, process.env, 120_000)
  assert.equal(staticGraphBuilt.status, 0, staticGraphBuilt.stderr)
  const staticGraphRan = yield* invoke(staticGraphProgram, [], graphRoot)
  assert.equal(staticGraphRan.status, 0, staticGraphRan.stderr)
  const optionsProgram = join(directory, 'build-options-test')
  const optionsBuilt = yield* invoke(silk, ['build', join(repository, 'compiler/fixtures/build-graph/options.silk'),
    '-o', optionsProgram, '--stdlib', standardLibrary, '--clang', clang], directory, process.env, 120_000)
  assert.equal(optionsBuilt.status, 0, optionsBuilt.stderr)
  const optionsRan = yield* invoke(optionsProgram, [], graphRoot)
  assert.equal(optionsRan.status, 0, optionsRan.stderr)
  const graphTask = join(directory, 'graph-task-test')
  const graphTaskBuilt = yield* invoke(silk, ['build', join(graphSources, 'task.silk'),
    '-o', graphTask, '--stdlib', standardLibrary, '--clang', clang], directory, process.env, 120_000)
  assert.equal(graphTaskBuilt.status, 0, graphTaskBuilt.stderr)
  const graphTaskRan = yield* invoke(graphTask, ['fail'], graphRoot)
  assert.equal(graphTaskRan.status, 1, graphTaskRan.stderr)
  assert.equal(graphTaskRan.stderr, 'error: declared build input is missing\n')
  // Resolution reads the package definition; only compile --request bypasses manifests and plans.
  yield* fs.remove(join(requestRoot, 'build.silk'))
  yield* fs.writeFileString(join(requestRoot, 'silk.toml'),
    '[package]\nname = "request-fixture"\nversion = "0.1.0"\nsource = "."\nsilk-version = "0.0.0"\n[dependencies]\ndep = { path = "dependency" }\n')
  yield* fs.writeFileString(join(requestRoot, 'dependency/silk.toml'),
    '[package]\nname = "request-dependency"\nversion = "0.1.0"\nsource = "."\nexports = ["value"]\ninclude = ["asset.bin"]\nsilk-version = "0.0.0"\n')
  const definitionText = (yield* fs.readFileString(join(requestRoot, 'definition.toml')))
    .replaceAll('/REQUEST_ROOT', requestRoot).replaceAll('/STDLIB_ROOT', standardLibrary)
  yield* fs.writeFileString(join(requestRoot, 'definition.toml'), definitionText)
  const generatedRoot = join(directory, 'generated-entry.silk')
  yield* fs.copyFile(join(requestRoot, 'main.silk'), generatedRoot)
  const definitionFile = join(requestRoot, 'definition.toml')
  const resolvedFile = join(requestRoot, 'resolved.toml')
  const manifestBeforeExclusion = yield* fs.readFileString(join(requestRoot, 'silk.toml'))
  yield* fs.writeFileString(join(requestRoot, 'silk.toml'),
    manifestBeforeExclusion + 'unused = { path = "missing-dependency" }\n')
  const excludedDefinition = definitionText.replace('[settings]\n', `[settings]\nroot = ${JSON.stringify(generatedRoot)}\n`)
    + '\n[packages.unused]\nexcluded = true\nparameters = []\n'
  yield* fs.writeFileString(definitionFile, excludedDefinition)
  const resolved = yield* invoke(silk, ['resolve', '--definition', definitionFile, '--output', resolvedFile], requestRoot, requestEnv, 120_000)
  assert.equal(resolved.status, 0, resolved.stderr)
  const resolvedText = yield* fs.readFileString(resolvedFile)
  assert.ok(resolvedText.includes(generatedRoot), 'the request must retain the physical generated root')
  assert.match(resolvedText, /^root-module = "main\.silk"$/m)
  assert.ok(!resolvedText.includes('missing-dependency'), 'excluded packages must not enter the request')
  const generatedCompiled = yield* invoke(silk, ['compile', '--request', resolvedFile], requestRoot, requestEnv, 120_000)
  assert.equal(generatedCompiled.status, 0, generatedCompiled.stderr)
  const generatedRan = yield* invoke(join(requestRoot, 'artifact'), [], requestRoot)
  assert.equal(generatedRan.status, 0, generatedRan.stderr)
  yield* fs.writeFileString(definitionFile, definitionText)
  yield* fs.writeFileString(join(requestRoot, 'silk.toml'), manifestBeforeExclusion)
  // A package override names a package of the graph by its package name, not only by an alias.
  yield* fs.writeFileString(definitionFile,
    definitionText + '\n[packages.request-dependency]\noptimization = "speed"\nexcluded = false\nparameters = []\n')
  const namedResolved = yield* invoke(silk, ['resolve', '--definition', definitionFile, '--output', resolvedFile], requestRoot, requestEnv, 120_000)
  assert.equal(namedResolved.status, 0, namedResolved.stderr)
  assert.match(yield* fs.readFileString(resolvedFile), /\{name = "request-dependency", [^\n]*optimization = "speed"/)
  yield* fs.writeFileString(definitionFile,
    definitionText + '\n[packages.no-such-package]\noptimization = "speed"\nexcluded = false\nparameters = []\n')
  const unknownResolved = yield* invoke(silk, ['resolve', '--definition', definitionFile, '--output', resolvedFile], requestRoot, requestEnv, 120_000)
  assert.notEqual(unknownResolved.status, 0)
  assert.match(unknownResolved.stderr, /no package in this compilation is named or aliased no-such-package/)
  yield* fs.writeFileString(definitionFile, definitionText)
  const graphCompiler = join(directory, 'graph-compilation-test')
  const graphCompilerBuilt = yield* invoke(silk, ['build', join(graphSources, 'compile.silk'),
    '-o', graphCompiler, '--stdlib', standardLibrary, '--clang', clang], directory, process.env, 300_000)
  assert.equal(graphCompilerBuilt.status, 0, graphCompilerBuilt.stderr || String(graphCompilerBuilt.error))
  yield* fs.writeFileString(join(directory, 'silk.toml'),
    '[package]\nname = "native-build"\nversion = "0.1.0"\nsource = "."\nsilk-version = "0.0.0"\n[workspace]\nmembers = ["request-fixture"]\n')
  yield* fs.writeFile(join(requestRoot, 'dependency/asset.bin'), new Uint8Array([5, 0, 255, 34, 10]))
  const packagePath = (dependency: string, path: string) => invoke(silk,
    ['package-path', '--manifest', join(requestRoot, 'silk.toml'), '--dependency', dependency, '--path', path], requestRoot, requestEnv)
  const includedAsset = yield* packagePath('dep', 'asset.bin')
  assert.equal(includedAsset.status, 0, includedAsset.stderr)
  assert.equal(includedAsset.stdout.trim(), JSON.stringify(join(requestRoot, 'dependency/asset.bin')))
  for (const [dependency, path] of [['dep', 'value.silk'], ['dep', '../main.silk'], ['missing', 'asset.bin']]) {
    const refused = yield* packagePath(dependency, path)
    assert.notEqual(refused.status, 0, `${dependency}/${path} must not expose an undeclared path`)
  }
  yield* fs.remove(join(requestRoot, 'dependency/asset.bin'))
  yield* fs.symlink(join(requestRoot, 'main.silk'), join(requestRoot, 'dependency/asset.bin'))
  const escapedAsset = yield* packagePath('dep', 'asset.bin')
  assert.notEqual(escapedAsset.status, 0, 'an included symbolic link cannot leave its dependency')
  yield* fs.remove(join(requestRoot, 'dependency/asset.bin'))
  yield* fs.writeFile(join(requestRoot, 'dependency/asset.bin'), new Uint8Array([5, 0, 255, 34, 10]))
  const beforeEmbedding = yield* fs.readFileString(join(requestRoot, 'main.silk'))
  yield* fs.writeFileString(join(requestRoot, 'main.silk'), 'import payload { data }\n' + beforeEmbedding.replace(
    'pub fn main() -> i32 {', 'pub fn main() -> i32 {\n  if data.length != 5 || data[0] != 5 || data[1] != 0 || data[2] != 255 || data[3] != 34 || data[4] != 10 { return 8 }'))
  const graphEnv = { ...requestEnv, SILK_CACHE_MODE: 'workspace', SILK_TEST_COMPILER: silk, SILK_COMPILER: silk }
  const graphCompiled = yield* invoke(graphCompiler, [], requestRoot, graphEnv, 120_000)
  assert.equal(graphCompiled.status, 0, graphCompiled.stderr)
  assert.ok(yield* fs.exists(join(directory, 'build/x86_64-unknown-linux-gnu/dev/request-fixture')))
  // The compilation builds outside its step with the package cache, so the next one after an edit
  // reuses the checks of what it did not change.
  assert.ok(yield* fs.exists(join(directory, 'build/steps/compilations/x86_64-unknown-linux-gnu/dev/request-fixture')))
  const graphCache = compilerCache(join(directory, 'build/cache/request-fixture'))
  assert.ok((yield* fs.readDirectory(graphCache)).some((name) => name.startsWith('semantic-')), 'the graph compilation keeps a semantic cache')
  const embedded = yield* fs.readFileString(join(requestRoot, 'main.silk'))
  yield* fs.writeFileString(join(requestRoot, 'main.silk'), embedded.replace('{ return 8 }', '{ return 9 }'))
  // The fixture checks that planning leaves no published program, so the first one goes first.
  yield* fs.remove(join(directory, 'build/x86_64-unknown-linux-gnu/dev/request-fixture'))
  const graphRecompiled = yield* invoke(graphCompiler, [], requestRoot, graphEnv, 120_000)
  assert.equal(graphRecompiled.status, 0, graphRecompiled.stderr)
  assert.match(graphRecompiled.stderr, /checks? reused/, 'an edited graph compilation reuses its cache')
  yield* fs.writeFileString(join(requestRoot, 'main.silk'), embedded)
  yield* fs.writeFileString(join(directory, 'silk.toml'),
    '[package]\nname = "native-build"\nversion = "0.1.0"\nsource = "."\nsilk-version = "0.0.0"\n')
  yield* fs.remove(join(directory, 'build'), { recursive: true })
  const runnerDirectory = join(directory, 'artifact-runners')
  yield* fs.makeDirectory(runnerDirectory)
  const explicitRunner = join(runnerDirectory, 'explicit')
  const wasiRunner = join(runnerDirectory, 'wasmtime')
  const launchArguments = `test "$2" = ${quote(requestOutput)} && test "$3" = 'argument with spaces' && test "$#" = 3`
  yield* fs.writeFileString(explicitRunner, `#!/bin/sh\ntest "$1" = 'runner option' && ${launchArguments}\n`)
  yield* fs.writeFileString(wasiRunner, `#!/bin/sh\ntest "$1" = run && ${launchArguments}\n`)
  yield* fs.chmod(explicitRunner, 0o755)
  yield* fs.chmod(wasiRunner, 0o755)
  const launchRequest = join(requestRoot, 'launch.toml')
  yield* fs.writeFileString(launchRequest, `${requestText}\n[runner]\nprogram = ${JSON.stringify(explicitRunner)}\narguments = ["runner option"]\n`)
  const explicitLaunch = yield* invoke(graphCompiler, [], requestRoot,
    { ...requestEnv, SILK_TEST_LAUNCH_REQUEST: launchRequest }, 30_000)
  assert.equal(explicitLaunch.status, 0, explicitLaunch.stderr)
  yield* fs.writeFileString(launchRequest, requestText.replace('target = "x86_64-unknown-linux-gnu"', 'target = "wasm32-wasip1"'))
  const wasiLaunch = yield* invoke(graphCompiler, [], requestRoot,
    { ...requestEnv, SILK_TEST_LAUNCH_REQUEST: launchRequest, PATH: `${runnerDirectory}:${process.env.PATH}` }, 30_000)
  assert.equal(wasiLaunch.status, 0, wasiLaunch.stderr)
  // Reserved command aliases dispatch to the typed task without interpreting its arguments.
  const aliased = join(directory, 'aliased')
  yield* fs.makeDirectory(join(aliased, 'src'), { recursive: true })
  yield* fs.writeFileString(join(aliased, 'silk.toml'), '[package]\nname="aliased"\nsilk-version = "0.0.0"\n[dependencies]\ncatalog = {path="catalog"}\n')
  yield* fs.makeDirectory(join(aliased, 'catalog'), { recursive: true })
  yield* fs.writeFileString(join(aliased, 'catalog/silk.toml'), '[package]\nname="task-catalog"\nsource="."\nexports=["description"]\nsilk-version = "0.0.0"\n')
  yield* fs.writeFileString(join(aliased, 'catalog/description.silk'), 'pub const DESCRIPTION: string = "Alias fixture"\n')
  yield* fs.writeFileString(join(aliased, 'src/main.silk'), 'pub fn main() -> i32 { return 42 }\ntest fn smoke() -> () {}\n')
  const aliasSource = (names: ReadonlyArray<string>) => [
    'import catalog.description { DESCRIPTION }',
    'import silk.cli.command { Command, CommandLine, Opt }',
    'import silk.cli.task { Task, TaskSet, TaskError }',
    'import silk.mem.allocator { Allocator, OutOfMemoryError }',
    'import silk.text.string { String }',
    'import silk.system.host_input { HostInput }',
    `union Tasks { ${names.map((name) => `${name} { pub code: i32 }`).join(', ')} }`,
    'impl CommandLine for Tasks {',
    '  static fn command() -> Command<Tasks> {',
    '    return Command<Tasks>.make("tasks", DESCRIPTION) |> Command.option("code", Opt.about("Exit code") |> Opt.required())',
    '  }',
    '}',
    'impl TaskSet for Tasks {',
    '  effect fn perform(self: Self) -> () ! TaskError | OutOfMemoryError ? &mut Allocator {',
    '    match move self {',
    ...names.map((name) => `      Tasks.${name} {code} => { fail TaskError {message: run String.copy("task selected"), status: code} }`),
    '    }',
    '  }',
    '}',
    'pub effect fn main() -> i32 ? &mut HostInput { return run Task.main<Tasks>() }',
    '',
  ].join('\n')
  const reservedCommands = ['Build', 'Run', 'Test', 'Plan']
  yield* fs.writeFileString(join(aliased, 'src/tasks.silk'), aliasSource(reservedCommands))
  for (const command of reservedCommands.map((name) => name.toLowerCase())) {
    const dispatched = yield* invoke(silk, [command, '--stdlib', standardLibrary, '--code', '17'], aliased, requestEnv, 120_000)
    assert.equal(dispatched.status, 17, dispatched.stderr)
    assert.equal(dispatched.stderr.split('task selected').length - 1, 1, 'a reserved command performs its task once')
  }
  const explicitTask = yield* invoke(silk, ['task', '--stdlib', standardLibrary, 'build', '--code', '23'], aliased, requestEnv, 120_000)
  assert.equal(explicitTask.status, 23, explicitTask.stderr)
  // A task's unknown option is followed by that task's usage and options.
  const unknownTaskOption = yield* invoke(silk, ['task', '--stdlib', standardLibrary, 'build', '--release'], aliased, requestEnv, 120_000)
  assert.equal(unknownTaskOption.status, 2, unknownTaskOption.stderr)
  assert.match(unknownTaskOption.stderr, /^error: unknown option --release\n\nUsage: silk task build \[options\]\n/m)
  assert.match(unknownTaskOption.stderr, /^ +--code <value> +Exit code/m)
  // The compiler's own options stay with the compiler; the task sees only its own.
  const compilerOptions = ['-q', '--timings', '--ignore-warnings', '--progress', 'plain', '--backend', 'llvm']
  const compilerOptioned = yield* invoke(silk, ['build', ...compilerOptions, '--stdlib', standardLibrary, '--code', '19'], aliased, requestEnv, 120_000)
  assert.equal(compilerOptioned.status, 19, compilerOptioned.stderr)
  yield* fs.writeFileString(join(aliased, 'src/tasks.silk'), aliasSource(['Build']))
  const builtinRun = yield* invoke(silk, ['run', '--stdlib', standardLibrary], aliased, requestEnv, 120_000)
  assert.equal(builtinRun.status, 42, builtinRun.stderr)
  // A tasks-only package has no conventional root modules: tasks it defines answer `build`/`run`
  // directly, while omitted ones fall back to the built-in (`run` refuses the missing `main.silk`
  // and `build` has nothing to build).
  const tasksOnly = join(directory, 'tasks-only')
  yield* fs.makeDirectory(join(tasksOnly, 'src'), { recursive: true })
  yield* fs.writeFileString(join(tasksOnly, 'silk.toml'), '[package]\nname="tasks-only"\nsilk-version = "0.0.0"\n[dependencies]\ncatalog = {path="../aliased/catalog"}\n')
  yield* fs.writeFileString(join(tasksOnly, 'src/tasks.silk'), aliasSource(['Build']))
  const tasksOnlyRun = yield* invoke(silk, ['run', '--stdlib', standardLibrary], tasksOnly, requestEnv, 120_000)
  assert.equal(tasksOnlyRun.status, 1, tasksOnlyRun.stderr)
  assert.match(tasksOnlyRun.stderr, /^silk: package `tasks-only` has no root module: src\/main\.silk does not exist$/m)
  assert.match(tasksOnlyRun.stderr, /`silk task` lists its tasks/)
  assert.equal(tasksOnlyRun.stderr.match(/^ *Compiling /gm)?.length, 1, 'only the tasks program is compiled')
  const tasksOnlyBuild = yield* invoke(silk, ['build', '--stdlib', standardLibrary, '--code', '29'], tasksOnly, requestEnv, 120_000)
  assert.equal(tasksOnlyBuild.status, 29, tasksOnlyBuild.stderr)
  yield* fs.writeFileString(join(tasksOnly, 'src/tasks.silk'), aliasSource(['Run']))
  const tasksOnlyBuiltBuild = yield* invoke(silk, ['build', '--stdlib', standardLibrary], tasksOnly, requestEnv, 120_000)
  assert.equal(tasksOnlyBuiltBuild.status, 0, tasksOnlyBuiltBuild.stderr)
  const tasksOnlyRunTask = yield* invoke(silk, ['run', '--stdlib', standardLibrary, '--code', '31'], tasksOnly, requestEnv, 120_000)
  assert.equal(tasksOnlyRunTask.status, 31, tasksOnlyRunTask.stderr)
  const tasksOnlyTargets = (yield* fs.readDirectory(join(tasksOnly, 'build'))).filter((entry) => /^(x86_64|aarch64)-/.test(entry))
  assert.deepEqual(tasksOnlyTargets, [], 'no package artifact is built')
  // Without its root module, the built-in names the missing file and points to the tasks.
  yield* fs.rename(join(aliased, 'src/main.silk'), join(aliased, 'main.silk.away'))
  const rootless = yield* invoke(silk, ['run', '--stdlib', standardLibrary], aliased, requestEnv, 120_000)
  yield* fs.rename(join(aliased, 'main.silk.away'), join(aliased, 'src/main.silk'))
  assert.equal(rootless.status, 1, rootless.stderr)
  assert.match(rootless.stderr, /^silk: package `aliased` has no root module: src\/main\.silk does not exist$/m)
  assert.match(rootless.stderr, /`silk task` lists its tasks/)
  const builtinPlan = yield* invoke(silk, ['task', '--stdlib', standardLibrary, 'plan'], aliased, requestEnv, 120_000)
  assert.equal(builtinPlan.status, 0, builtinPlan.stderr)
  const aliasRequests = yield* fs.readDirectory(join(aliased, 'build/requests'))
  assert.ok(aliasRequests.some((name) => name.startsWith('aliased.') && name.endsWith('.dev.toml')))
  yield* fs.copyFile(join(graphSources, 'plan_task.silk'), join(aliased, 'src/tasks.silk'))
  const customPlan = yield* invoke(silk, ['plan', '--stdlib', standardLibrary], aliased, requestEnv, 300_000)
  assert.equal(customPlan.status, 0, customPlan.stderr)
  const customSet = JSON.parse(yield* fs.readFileString(join(aliased, 'build/requests/plan.json')))
  assert.ok(customSet.files.length > 0, 'a child task publishes its pending requests through the parent')
  // The fixture's `when` lambdas set speed and turn debug information off.
  const customRequest = yield* fs.readFileString(join(aliased, 'build/requests', customSet.files[0]))
  assert.match(customRequest, /\boptimization = "speed"/)
  assert.match(customRequest, /\bdebug = false/)
  assert.equal(yield* fs.exists(join(aliased, 'build/requests/.pending-plan.json')), false)
  // `silk check` checks the compilation a plan published for its target: here the plan selects a
  // runtime the manifest lists but does not default to, which only the published request names.
  const runtimes = join(directory, 'planned-runtime')
  yield* fs.makeDirectory(join(runtimes, 'src'), { recursive: true })
  yield* fs.writeFileString(join(runtimes, 'silk.toml'), [
    '[package]', 'name = "planned"', 'version = "0.1.0"', 'silk-version = "0.0.0"', '',
    '[unstable.composition]',
    'runtimes = [{ name = "hosted", module = "silk/platform/native/start" }, { name = "standalone", module = "silk/platform/wasm/start" }]',
    'defaults = ["hosted"]',
    'components = [{ capability = "execution-storage", bindings = [',
    ...['create', 'acquire', 'release', 'destroy'].map((operation) =>
      `  { operation = "${operation}", module = "silk/concurrency/execution_storage", declaration = "silk_execution_storage_${operation}" },`),
    '] }]', '',
  ].join('\n'))
  yield* fs.writeFileString(join(runtimes, 'src/main.silk'), 'pub fn main() -> i32 {\n  return 7\n}\n')
  yield* fs.copyFile(join(graphSources, 'runtime_task.silk'), join(runtimes, 'src/tasks.silk'))
  const wasmTarget = ['--target', 'wasm32-unknown-unknown', '--stdlib', standardLibrary]
  const unplanned = yield* invoke(silk, ['check', '--no-server', ...wasmTarget], runtimes, requestEnv, 300_000)
  assert.equal(unplanned.status, 1, unplanned.stderr)
  assert.match(unplanned.stderr, /runtime module silk\/platform\/native\/start does not support the target wasm32-unknown-unknown/)
  const wasmPlan = yield* invoke(silk, ['plan', ...wasmTarget], runtimes, requestEnv, 300_000)
  assert.equal(wasmPlan.status, 0, wasmPlan.stderr)
  const plannedCheck = yield* invoke(silk, ['check', '--no-server', ...wasmTarget], runtimes, requestEnv, 300_000)
  assert.equal(plannedCheck.status, 0, plannedCheck.stderr)
  assert.match(plannedCheck.stderr, /^Checking planned \(wasm32-unknown-unknown\)/m)
  // The host check has no published request and keeps the manifest's default runtime.
  const hosted = yield* invoke(silk, ['check', '--no-server', '--stdlib', standardLibrary], runtimes, requestEnv, 300_000)
  assert.equal(hosted.status, 0, hosted.stderr)
  // A graph of a custom step, a compilation that embeds its output and a custom step that reads
  // the artifact: the task program runs the custom steps and the compiler runs the compilation.
  yield* fs.copyFile(join(graphSources, 'mixed_task.silk'), join(aliased, 'src/tasks.silk'))
  for (const round of ['first', 'unchanged']) {
    const mixed = yield* invoke(silk, ['build', '--stdlib', standardLibrary], aliased, requestEnv, 300_000)
    assert.equal(mixed.status, 0, `${round}: ${mixed.stderr}`)
    assert.match(mixed.stderr, /^Finished build\/[^/\n]+\/dev\/aliased(\.exe)? in /m, `${round}: the build reports its artifact`)
    if (round === 'first') assert.match(mixed.stderr, /^Compiling aliased \(/m, 'the compilation reports its progress')
  }
  const mixedSteps = yield* fs.readDirectory(join(aliased, 'build/steps'))
  const mixedSizes: Array<string> = []
  for (const name of mixedSteps) {
    // A step directory is named by its key; lock files and records sit beside them.
    if (/^[0-9a-f]{64}$/.test(name) && (yield* fs.exists(join(aliased, 'build/steps', name, 'size.txt')))) mixedSizes.push(name)
  }
  assert.equal(mixedSizes.length, 1, 'the custom step that reads the artifact ran once')
  // `silk check` checks the tasks program too.
  yield* fs.writeFileString(join(aliased, 'src/tasks.silk'), 'pub fn main() -> i32 {\n  return "seven"\n}\n')
  const checkedTasks = yield* invoke(silk, ['check', '--stdlib', standardLibrary], aliased, requestEnv, 120_000)
  assert.equal(checkedTasks.status, 1, checkedTasks.stderr)
  assert.match(checkedTasks.stderr, /src\/tasks\.silk:2:/)
  // A package-root `tasks.silk` takes precedence over `src/tasks.silk`, still resolves package
  // imports below the source root, and compiles with the direct backend where the host supports it.
  yield* fs.writeFileString(join(aliased, 'src/task_helper.silk'), 'pub fn code() -> i32 { return 27 }\n')
  yield* fs.writeFileString(join(aliased, 'tasks.silk'), [
    'import task_helper',
    'import silk.cli.command { Command, CommandLine }',
    'import silk.cli.task { Task, TaskSet, TaskError }',
    'import silk.mem.allocator { Allocator, OutOfMemoryError }',
    'import silk.text.string { String }',
    'import silk.system.host_input { HostInput }',
    'union Tasks { Root }',
    'impl CommandLine for Tasks {',
    '  static fn command() -> Command<Tasks> {',
    '    return Command<Tasks>.make("tasks", "Root tasks") |> Command.variant("Root", "Return helper code")',
    '  }',
    '}',
    'impl TaskSet for Tasks {',
    '  effect fn perform(self: Self) -> () ! TaskError | OutOfMemoryError ? &mut Allocator {',
    '    drop self',
    '    fail TaskError { message: run String.copy("root tasks selected"), status: task_helper.code() }',
    '  }',
    '}',
    'pub effect fn main() -> i32 ? &mut HostInput { return run Task.main<Tasks>() }',
    '',
  ].join('\n'))
  const rootTask = yield* invoke(silk, ['task', '--progress', 'plain', '--stdlib', standardLibrary, 'root'], aliased, requestEnv, 120_000)
  assert.equal(rootTask.status, 27, rootTask.stderr)
  assert.match(rootTask.stderr, /root tasks selected/)
  if ((process.platform === 'linux' && process.arch === 'x64') || (process.platform === 'darwin' && process.arch === 'arm64')) {
    assert.match(rootTask.stderr, /(elf|macho)-(link|patch|cached)/, 'tasks program uses direct backend by default on supported hosts')
  }
  const checkedRootTasks = yield* invoke(silk, ['check', '--no-server', '--stdlib', standardLibrary], aliased, requestEnv, 120_000)
  assert.equal(checkedRootTasks.status, 0, checkedRootTasks.stderr)
  yield* fs.writeFileString(join(aliased, 'tasks.silk'), 'pub fn main() -> i32 {\n  return "seven"\n}\n')
  const checkedBrokenRootTasks = yield* invoke(silk, ['check', '--no-server', '--stdlib', standardLibrary], aliased, requestEnv, 120_000)
  assert.equal(checkedBrokenRootTasks.status, 1, checkedBrokenRootTasks.stderr)
  assert.match(checkedBrokenRootTasks.stderr, /(^|\n)tasks\.silk:2:/)
  yield* fs.remove(join(aliased, 'tasks.silk'))
  yield* fs.remove(join(aliased, 'src/task_helper.silk'))
  // `-p` / `--package` selects a single workspace member for custom tasks and `silk task --help`
  // from either the workspace root or a sibling member, while rejecting multi-package selections.
  const taskWorkspace = join(directory, 'task-workspace')
  yield* fs.makeDirectory(join(taskWorkspace, 'alpha/src'), { recursive: true })
  yield* fs.makeDirectory(join(taskWorkspace, 'beta/src'), { recursive: true })
  yield* fs.writeFileString(
    join(taskWorkspace, 'silk.toml'),
    '[workspace]\nmembers = ["alpha", "beta"]\n',
  )
  yield* fs.writeFileString(
    join(taskWorkspace, 'alpha/silk.toml'),
    '[package]\nname = "alpha"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n',
  )
  yield* fs.writeFileString(join(taskWorkspace, 'alpha/src/main.silk'), 'pub fn main() -> i32 { return 0 }\n')
  yield* fs.writeFileString(
    join(taskWorkspace, 'alpha/tasks.silk'),
    [
      'import silk.cli.command { Command, CommandLine }',
      'import silk.cli.task { Task, TaskSet, TaskError }',
      'import silk.mem.allocator { Allocator, OutOfMemoryError }',
      'import silk.text.string { String }',
      'import silk.system.host_input { HostInput }',
      'union Tasks { Ping }',
      'impl CommandLine for Tasks {',
      '  static fn command() -> Command<Tasks> {',
      '    return Command<Tasks>.make("tasks", "Alpha tasks") |> Command.variant("Ping", "Ping alpha")',
      '  }',
      '}',
      'impl TaskSet for Tasks {',
      '  effect fn perform(self: Self) -> () ! TaskError | OutOfMemoryError ? &mut Allocator {',
      '    drop self',
      '    fail TaskError { message: run String.copy("alpha pinged"), status: 31 }',
      '  }',
      '}',
      'pub effect fn main() -> i32 ? &mut HostInput { return run Task.main<Tasks>() }',
      '',
    ].join('\n'),
  )
  yield* fs.writeFileString(
    join(taskWorkspace, 'beta/silk.toml'),
    '[package]\nname = "beta"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n',
  )
  yield* fs.writeFileString(join(taskWorkspace, 'beta/src/main.silk'), 'pub fn main() -> i32 { return 0 }\n')
  const memberTask = yield* invoke(silk, ['task', '-p', 'alpha', '--stdlib', standardLibrary, 'ping'], taskWorkspace, requestEnv, 120_000)
  assert.equal(memberTask.status, 31, memberTask.stderr)
  assert.match(memberTask.stderr, /alpha pinged/)
  const siblingTask = yield* invoke(silk, ['task', '--package=alpha', '--stdlib', standardLibrary, 'ping'], join(taskWorkspace, 'beta'), requestEnv, 120_000)
  assert.equal(siblingTask.status, 31, siblingTask.stderr)
  const memberHelp = yield* invoke(silk, ['task', '-p', 'alpha', '--stdlib', standardLibrary, '--help'], taskWorkspace, requestEnv, 120_000)
  assert.equal(memberHelp.status, 0, memberHelp.stderr)
  assert.match(memberHelp.stdout, /Ping alpha/)
  const memberHelpJson = yield* invoke(silk, ['task', '-p', 'alpha', '--stdlib', standardLibrary, '--help=json'], taskWorkspace, requestEnv, 120_000)
  assert.equal(memberHelpJson.status, 0, memberHelpJson.stderr)
  const parsedMemberHelp = JSON.parse(memberHelpJson.stdout) as { commands: Array<{ name: string }> }
  assert.ok(parsedMemberHelp.commands.some((entry) => entry.name === 'silk task ping'), memberHelpJson.stdout)
  const multiMemberTask = yield* invoke(silk, ['task', '-p', 'alpha', '-p', 'beta', '--stdlib', standardLibrary, 'ping'], taskWorkspace, requestEnv, 120_000)
  assert.equal(multiMemberTask.status, 2, multiMemberTask.stderr)
  assert.match(multiMemberTask.stderr, /a custom task needs one package; pass --package <name> or --manifest-path/)
  const workspaceTask = yield* invoke(silk, ['task', '--workspace', '--stdlib', standardLibrary, 'ping'], taskWorkspace, requestEnv, 120_000)
  assert.equal(workspaceTask.status, 2, workspaceTask.stderr)
  const implicitWorkspaceTask = yield* invoke(silk, ['task', '--stdlib', standardLibrary, 'ping'], taskWorkspace, requestEnv, 120_000)
  assert.equal(implicitWorkspaceTask.status, 2, implicitWorkspaceTask.stderr)
  // A tasks program takes its package's own native plan only once it reaches a module of the
  // package besides tasks.silk, the way a dependency's plan applies once reached: this package's C
  // calls a function nothing links, so its tasks program links only while it leaves that C out.
  const held = join(directory, 'held-native')
  yield* fs.makeDirectory(join(held, 'src'), { recursive: true })
  yield* fs.makeDirectory(join(held, 'native'), { recursive: true })
  yield* fs.writeFileString(join(held, 'silk.toml'), '[package]\nname="held-native"\nsilk-version = "0.0.0"\n')
  yield* fs.writeFileString(join(held, 'build.silk'), [
    'import silk.build.plan { Plan }',
    'import silk.build.step { sourcePath }',
    'static fn plan() -> Plan {',
    '  return Plan.empty() |> Plan.compileNative("c", sourcePath("native/needs.c"), &[], &[])',
    '}',
    'pub const PLAN: Plan = plan()',
    '',
  ].join('\n'))
  yield* fs.writeFileString(join(held, 'native/needs.c'),
    'extern int held_missing_symbol(void);\nint held_uses_missing(void) { return held_missing_symbol(); }\n')
  yield* fs.writeFileString(join(held, 'src/main.silk'), 'pub fn main() -> i32 { return 0 }\n')
  yield* fs.writeFileString(join(held, 'src/helper.silk'), 'pub fn code() -> i32 { return 31 }\n')
  const heldTasks = (imported: boolean) => [
    ...(imported ? ['import helper'] : []),
    'import silk.cli.command { Command, CommandLine }',
    'import silk.cli.task { Task, TaskSet, TaskError }',
    'import silk.mem.allocator { Allocator, OutOfMemoryError }',
    'import silk.text.string { String }',
    'import silk.system.host_input { HostInput }',
    'union Tasks { Code }',
    'impl CommandLine for Tasks {',
    '  static fn command() -> Command<Tasks> {',
    '    return Command<Tasks>.make("tasks", "Held native fixture") |> Command.variant("Code", "Fail with a code")',
    '  }',
    '}',
    'impl TaskSet for Tasks {',
    '  effect fn perform(self: Self) -> () ! TaskError | OutOfMemoryError ? &mut Allocator {',
    `    fail TaskError {message: run String.copy("task selected"), status: ${imported ? 'helper.code()' : '29'}}`,
    '  }',
    '}',
    'pub effect fn main() -> i32 ? &mut HostInput { return run Task.main<Tasks>() }',
    '',
  ].join('\n')
  yield* fs.writeFileString(join(held, 'src/tasks.silk'), heldTasks(false))
  const unreached = yield* invoke(silk, ['task', '--stdlib', standardLibrary, 'code'], held, requestEnv, 120_000)
  assert.equal(unreached.status, 29, unreached.stderr)
  yield* fs.writeFileString(join(held, 'src/tasks.silk'), heldTasks(true))
  const reached = yield* invoke(silk, ['task', '--stdlib', standardLibrary, 'code'], held, requestEnv, 120_000)
  assert.notEqual(reached.status, 0, 'a tasks program that reaches the package links its C')
  assert.match(reached.stderr, /held_missing_symbol/)
  // A C-only dependency that nothing imports links only when the dependent's plan names it with
  // Plan.linkDependency; declaring it is not enough, and naming an undeclared one refuses the plan.
  const heldC = join(held, 'held-c')
  yield* fs.makeDirectory(join(heldC, 'src'), { recursive: true })
  yield* fs.writeFileString(join(heldC, 'silk.toml'), '[package]\nname="held-c"\nexports=["lib"]\nsilk-version = "0.0.0"\n')
  yield* fs.writeFileString(join(heldC, 'src/lib.silk'), '//! Only C.\n')
  yield* fs.writeFileString(join(heldC, 'build.silk'), [
    'import silk.build.plan { Plan }',
    'import silk.build.step { sourcePath }',
    'static fn plan() -> Plan {',
    '  return Plan.empty() |> Plan.compileNative("c", sourcePath("defines.c"), &[], &[])',
    '}',
    'pub const PLAN: Plan = plan()',
    '',
  ].join('\n'))
  yield* fs.writeFileString(join(heldC, 'defines.c'), 'int held_missing_symbol(void) { return 7; }\n')
  yield* fs.writeFileString(join(held, 'silk.toml'), '[package]\nname="held-native"\nsilk-version = "0.0.0"\n[dependencies]\nheld_c = {path="held-c"}\n')
  yield* fs.writeFileString(join(held, 'src/tasks.silk'), heldTasks(false))
  const heldPlan = (linked: string | undefined) => [
    'import silk.build.plan { Plan }',
    'import silk.build.step { sourcePath }',
    'static fn plan() -> Plan {',
    `  return Plan.empty() |> Plan.compileNative("c", sourcePath("native/needs.c"), &[], &[])${linked === undefined ? '' : ` |> Plan.linkDependency("${linked}")`}`,
    '}',
    'pub const PLAN: Plan = plan()',
    '',
  ].join('\n')
  const declaredOnly = yield* invoke(silk, ['run', '--stdlib', standardLibrary], held, requestEnv, 120_000)
  assert.notEqual(declaredOnly.status, 0, 'a declared dependency nothing imports does not link')
  assert.match(declaredOnly.stderr, /held_missing_symbol/)
  yield* fs.writeFileString(join(held, 'build.silk'), heldPlan('held_c'))
  const heldLinkedRun = yield* invoke(silk, ['run', '--stdlib', standardLibrary], held, requestEnv, 120_000)
  assert.equal(heldLinkedRun.status, 0, heldLinkedRun.stderr)
  const stillHeld = yield* invoke(silk, ['task', '--stdlib', standardLibrary, 'code'], held, requestEnv, 120_000)
  assert.equal(stillHeld.status, 29, stillHeld.stderr)
  // Each package's tasks program has a directory of its own, so one package's task can run
  // another's in the same workspace even where a running executable cannot be replaced.
  assert.ok(existsSync(join(held, 'build/steps/tasks/held-native')), 'the tasks program is under its package name')
  // The tasks program never evaluates the plan it does not reach, so an archive the package uses
  // but its tasks manifest lacks, or one only a task prepares, does not stop the task.
  yield* fs.writeFileString(join(held, 'build.silk'), [
    'import silk.build.plan { Plan }',
    'static fn plan() -> Plan {',
    '  return Plan.empty() |> Plan.compileNative("c", Plan.archivePath("undeclared", "x.c"), &[], &[])',
    '}',
    'pub const PLAN: Plan = plan()',
    '',
  ].join('\n'))
  const unevaluated = yield* invoke(silk, ['task', '--stdlib', standardLibrary, 'code'], held, requestEnv, 120_000)
  assert.equal(unevaluated.status, 29, unevaluated.stderr)
  // A check compiles no native code, so it never fetches an archive that native code reads; a
  // build still does, and says which archive it could not fetch.
  yield* fs.writeFileString(join(held, 'silk.toml'), [
    '[package]',
    'name="held-native"',
    'silk-version = "0.0.0"',
    '[dependencies]',
    'held_c = {path="held-c"}',
    '[native.archive.prepared]',
    'url = "file:///nonexistent-prepared-by-a-task"',
    'sha256 = "0000000000000000000000000000000000000000000000000000000000000000"',
    '',
  ].join('\n'))
  yield* fs.writeFileString(join(held, 'build.silk'), [
    'import silk.build.plan { Plan }',
    'static fn plan() -> Plan {',
    '  return Plan.empty() |> Plan.compileNative("c", Plan.archivePath("prepared", "x.c"), &[], &[])',
    '}',
    'pub const PLAN: Plan = plan()',
    '',
  ].join('\n'))
  const checkedUnfetched = yield* invoke(silk, ['check', '--stdlib', standardLibrary], held, requestEnv, 120_000)
  assert.equal(checkedUnfetched.status, 0, checkedUnfetched.stderr)
  const builtUnfetched = yield* invoke(silk, ['build', '--stdlib', standardLibrary], held, requestEnv, 120_000)
  assert.notEqual(builtUnfetched.status, 0)
  assert.match(builtUnfetched.stderr, /cannot fetch archive prepared/)
  yield* fs.writeFileString(join(held, 'silk.toml'), '[package]\nname="held-native"\nsilk-version = "0.0.0"\n[dependencies]\nheld_c = {path="held-c"}\n')
  yield* fs.writeFileString(join(held, 'build.silk'), heldPlan('absent'))
  const undeclared = yield* invoke(silk, ['run', '--stdlib', standardLibrary], held, requestEnv, 120_000)
  assert.notEqual(undeclared.status, 0)
  assert.match(undeclared.stderr, /Plan\.linkDependency names `absent`, which the package's manifest does not declare/)
  const argumentsFor = (output: string) => [
    'build',
    'main.silk',
    '-o',
    output,
    '--stdlib',
    standardLibrary,
  ]
  // `--version` and `--help` answer on standard output without reading any source.
  const versioned = yield* invoke(silk, ['--version'], directory)
  assert.equal(versioned.status, 0, versioned.stderr)
  const emittedVersion = versioned.stdout.match(/^silk v(.+)\n$/)?.[1]
  assert.ok(emittedVersion !== undefined && isVersion(emittedVersion), versioned.stdout)
  const helped = yield* invoke(silk, ['--help'], directory)
  assert.equal(helped.status, 0, helped.stderr)
  // The overview leads with the project commands, one line each.
  assert.match(helped.stdout, /^usage: silk <command> \[options\]\n\nProject commands:\n {2}init /)
  assert.doesNotMatch(helped.stdout, /\n {2}changes /)
  assert.match(helped.stdout, /\n {2}doc-reference /)
  // `silk help` prints the same overview, and `silk help <command>` that command's synopsis.
  const helpCommand = yield* invoke(silk, ['help'], directory)
  assert.equal(helpCommand.status, 0, helpCommand.stderr)
  assert.equal(helpCommand.stdout, helped.stdout)
  const helpFormat = yield* invoke(silk, ['help', 'format'], directory)
  assert.equal(helpFormat.status, 0, helpFormat.stderr)
  assert.match(helpFormat.stdout, /^Usage: silk format \[options\] <paths>\n\nFormat Silk source and TOML files\n\nOptions:\n {6}--check /)
  const helpDocReference = yield* invoke(silk, ['help', 'doc-reference'], directory)
  assert.equal(helpDocReference.status, 0, helpDocReference.stderr)
  assert.match(helpDocReference.stdout, /^Usage: silk doc-reference \[options\]\n\nWrite the standard library reference pages\n/)
  assert.match(helpDocReference.stdout, /\n  -o, --output <value> /)
  // The options of the project form of `build` come before the single-file form.
  const helpBuild = yield* invoke(silk, ['help', 'build'], directory)
  assert.equal(helpBuild.status, 0, helpBuild.stderr)
  assert.match(helpBuild.stdout, /^Usage: silk build \[options\]\n\nBuild the package or the workspace members\n\nOptions:\n {6}--manifest-path <value> /)
  assert.match(helpBuild.stdout, /\n {2}-p, --package <value> /)
  assert.match(helpBuild.stdout, /\n\nUsage: silk build \[options\] <source>\n\nBuild one source file\n/)
  assert.match(helpBuild.stdout, /\n  -o, --output <value> +Where to write the artifact \(required\)\n/)
  const helpUnknown = yield* invoke(silk, ['help', 'frobnicate'], directory)
  assert.equal(helpUnknown.status, 2, helpUnknown.stderr)
  assert.match(helpUnknown.stderr, /^silk: unknown command `frobnicate`\nusage: silk <command>/)
  // `silk <command> --help` prints the same help as `silk help <command>`.
  const commandHelp = yield* invoke(silk, ['format', '--check', '--help'], directory)
  assert.equal(commandHelp.status, 0, commandHelp.stderr)
  assert.equal(commandHelp.stdout, helpFormat.stdout)
  // `run` lists the progress options it accepts, and answers `--help` after other options.
  const runHelp = yield* invoke(silk, ['run', '--release', '--help'], directory)
  assert.equal(runHelp.status, 0, runHelp.stderr)
  assert.match(runHelp.stdout, /^Usage: silk run \[options\] <arguments>\n/)
  assert.match(runHelp.stdout, /\n {6}--progress <value> +How to report progress on standard error \[choices: auto, live, plain, never\]\n/)
  assert.match(runHelp.stdout, /\n {6}--coredump <value> /)
  const debugHelp = yield* invoke(silk, ['debug', '--help'], directory)
  assert.equal(debugHelp.status, 0, debugHelp.stderr)
  assert.match(debugHelp.stdout, /\n {6}--port <value> .*\[default: 1234\]\n/)
  // Toolchains belong to the silk tool, not the compiler: `silk toolchain` and `+<version>` are unknown here.
  const toolchain = yield* invoke(silk, ['toolchain'], directory)
  assert.equal(toolchain.status, 2, toolchain.stderr)
  assert.match(toolchain.stderr, /^silk: unknown command `toolchain`\n/)
  // A command line that does not parse is a usage error, status 2, like format's and doc's.
  const unparsed = yield* invoke(silk, ['check', '--bogus'], directory)
  assert.equal(unparsed.status, 2, unparsed.stderr)
  assert.equal(unparsed.stderr, 'silk check: unknown option `--bogus`\nRun `silk help check` for its options.\n')
  // A misspelled option is named with the closest one the command takes.
  const relase = yield* invoke(silk, ['check', '--relase'], directory)
  assert.equal(relase.status, 2, relase.stderr)
  assert.match(relase.stderr, /^silk check: unknown option `--relase`; did you mean `--release`\?\n/)
  const combined = yield* invoke(silk, ['init', '--lib', '--workspace'], directory)
  assert.equal(combined.status, 2, combined.stderr)
  assert.match(combined.stderr, /^silk init: `--lib` and `--workspace` cannot be combined/)
  // A lone word is a mistyped command, even one that names a source file.
  for (const word of ['frobnicate', 'main.silk']) {
    const unknown = yield* invoke(silk, [word], directory)
    assert.equal(unknown.status, 2, unknown.stderr)
    assert.ok(unknown.stderr.startsWith(`silk: unknown command \`${word}\`\n`), unknown.stderr)
  }
  // `silk dump` prints one stage of the compiler on standard output, without Clang.
  const dumpEnv = { ...process.env, SILK_CLANG: sentinel }
  const tokens = yield* invoke(silk, ['dump', 'tokens', 'main.silk'], directory, dumpEnv)
  assert.equal(tokens.status, 0, tokens.stderr)
  const tokenLines = tokens.stdout.trimEnd().split('\n')
  assert.deepEqual(tokenLines.slice(0, 3), ['#0 PubKeyword 0..3 "pub"', '#1 Whitespace 3..4 " "', '#2 FnKeyword 4..6 "fn"'])
  assert.match(tokenLines[tokenLines.length - 1], /^#\d+ EndOfFile (\d+)\.\.\1 ""$/)
  const syntax = yield* invoke(silk, ['dump', 'syntax', 'main.silk'], directory, dumpEnv)
  assert.equal(syntax.status, 0, syntax.stderr)
  // Each element is indented one level under its node, and a token shows its text: `5 * 8` is
  // nested inside `2 + ...`.
  assert.match(syntax.stdout, /^SourceFile 0\.\.41\n {2}FunctionDeclaration 0\.\.41\n {4}PubKeyword 0\.\.3 "pub"\n/)
  assert.match(syntax.stdout, /\n {10}Plus 32\.\.33 "\+"\n {10}InfixExpression 34\.\.39\n(?: {12,}.*\n)* {12}Star 36\.\.37 "\*"\n/)
  assert.match(syntax.stdout, /\ndiagnostics 0\n$/)
  const hir = yield* invoke(silk, ['dump', 'hir', 'main.silk'], directory, dumpEnv)
  assert.equal(hir.status, 0, hir.stderr)
  assert.match(hir.stdout, /^documentation none\ndeclarations \[#\d+\]\n/)
  const mir = yield* invoke(silk, ['dump', 'mir', 'main.silk', '--stdlib', standardLibrary], directory, dumpEnv)
  assert.equal(mir.status, 0, mir.stderr)
  // Only the package's own functions are listed; the constant expression is still a multiply and
  // an add, since MIR is listed before LLVM optimizes it.
  assert.deepEqual([...mir.stdout.matchAll(/^fn (.*)$/gm)].map((header) => header[1]), ['main.main() -> i32'])
  assert.match(mir.stdout, /\n {2}let _0: i32 {2}\/\/ return\n/)
  assert.match(mir.stdout, /\nbb0:\n(?: {2}.*\n)* {2}_\d+ = 5_i32 \* 8_i32\n/)
  assert.match(mir.stdout, /\n {2}return\n\n$/)
  const single = yield* fs.makeTempDirectoryScoped({ prefix: 'silk-erased-mir-' })
  yield* fs.copyFile(join(repository, 'corpus/native/erased-dispatch-single/main.silk'), join(single, 'main.silk'))
  const dispatched = yield* invoke(silk, ['dump', 'mir', 'main.silk', '--stdlib', standardLibrary], single, dumpEnv)
  assert.equal(dispatched.status, 0, dispatched.stderr)
  const dispatcher = dispatched.stdout.split(/^fn /m).find((body) => body.startsWith('main.Read.read<any '))
  assert.ok(dispatcher, dispatched.stdout)
  assert.match(dispatcher, /call main\.Read for Letter\.read\(move _1\.1\)/)
  assert.doesNotMatch(dispatcher, /switch|discriminant/)
  const everything = yield* invoke(silk, ['dump', 'mir', 'main.silk', '--all', '--stdlib', standardLibrary, '--target', 'wasm32-wasip1'], directory, dumpEnv)
  assert.equal(everything.status, 0, everything.stderr)
  assert.match(everything.stdout, /^fn silk\/platform\/wasi\//m)
  assert.ok(!existsSync(marker), 'silk dump ran Clang')
  const badStage = yield* invoke(silk, ['dump', 'llvm', 'main.silk'], directory)
  assert.equal(badStage.status, 2, badStage.stderr)
  assert.equal(badStage.stderr, 'silk dump: `<stage>` takes tokens, syntax, hir or mir\nRun `silk help dump` for its options.\n')
  const optioned = yield* invoke(silk, ['dump', 'syntax', 'main.silk', '--all'], directory)
  assert.equal(optioned.status, 2, optioned.stderr)
  assert.match(optioned.stderr, /^silk dump: the tokens, syntax and hir stages take no options\n/)
  const absent = yield* invoke(silk, ['dump', 'syntax', 'missing.silk'], directory)
  assert.equal(absent.status, 2, absent.stderr)
  assert.equal(absent.stderr, 'silk dump: no such source file `missing.silk`\n')
  // Release notes belong to the silk tool (`silk change`), not the compiler.
  const changes = yield* invoke(silk, ['changes'], directory)
  assert.equal(changes.status, 2, changes.stderr)
  assert.match(changes.stderr, /^silk: unknown command `changes`\n/)
  // Build the silk tool with the compiler under test and exercise its linked changes library through
  // the native entry point. No compiler, Git, or other tool is available on this subprocess PATH.
  const silkTool = join(directory, 'silktool')
  const toolDefinition = join(directory, 'tool-definition.toml')
  const toolRequest = join(directory, 'tool-request.toml')
  yield* fs.writeFileString(toolDefinition,
    `manifest = ${encodeJson(join(repository, 'tool/silk.toml'))}\nstdlib = ${encodeJson(standardLibrary)}\n[settings]\nmodules = []\n[settings.profile]\n[settings.native]\nsources = []\nlink = []\n`)
  const toolResolved = yield* invoke(silk, ['resolve', '--definition', toolDefinition, '--output', toolRequest], directory,
    { ...process.env, SILK_CLANG: clang }, 600_000)
  assert.equal(toolResolved.status, 0, toolResolved.stderr)
  const toolBuild = yield* invoke(silk, ['compile', '--request', toolRequest], directory,
    { ...process.env, SILK_CLANG: clang }, 600_000)
  assert.equal(toolBuild.status, 0, toolBuild.stderr)
  yield* fs.copyFile(join(directory, 'artifact'), silkTool)
  const releaseWorkspace = join(directory, 'release-workspace')
  const releaseMember = join(releaseWorkspace, 'compiler')
  const releaseNested = join(releaseMember, 'src/nested')
  const changesEnvironment = { ...process.env, PATH: '' }
  const workspaceManifest = '[workspace]\nmembers = ["compiler", "changes"]\n'
  yield* fs.makeDirectory(releaseNested, { recursive: true })
  yield* fs.makeDirectory(join(releaseWorkspace, 'changes'), { recursive: true })
  yield* fs.writeFileString(join(releaseWorkspace, 'silk.toml'), workspaceManifest)
  yield* fs.writeFileString(
    join(releaseMember, 'silk.toml'),
    '[package]\nname = "native-release"\nversion = "1.0.0"\nsilk-version = "0.0.0"\n[release]\nversion-file = "src/ReleaseVersion.silk"\n',
  )
  yield* fs.writeFileString(
    join(releaseWorkspace, 'changes/silk.toml'),
    '[package]\nname = "release-consumer"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n\n[dependencies]\nreleased = { path = "../compiler" }\n',
  )
  for (const args of [
    ['change'],
    ['change', '--help'],
    ['change', '--dir', 'compiler', '--help'],
  ]) {
    const help = yield* invoke(silkTool, args, releaseWorkspace, changesEnvironment)
    assert.equal(help.status, 0, help.stderr)
    assert.match(help.stdout, /^Usage: silk change \[options\] <command>\n/)
    assert.match(help.stdout, /\n  patch +Record a patch change\n/)
    assert.equal(help.stderr, '')
  }
  const missingDirectory = yield* invoke(silkTool,
    ['change', '--dir'],
    releaseWorkspace,
    changesEnvironment,
  )
  assert.equal(missingDirectory.status, 2)
  assert.match(missingDirectory.stderr, /^error: --dir needs a value\n/)
  assert.doesNotMatch(missingDirectory.stderr, /\.lock/, 'an argument error writes nothing to recover')
  for (const args of [
    ['patch', 'Must not create a workspace release'],
    ['status'],
    ['version'],
    ['recover'],
  ]) {
    const refused = yield* invoke(silkTool, ['change', ...args], releaseWorkspace, changesEnvironment)
    assert.equal(refused.status, 1)
    assert.match(refused.stderr, /silk change: .*virtual workspace/)
    assert.equal(refused.stdout, '')
  }
  assert.equal(yield* fs.exists(join(releaseWorkspace, '.changes')), false)
  assert.equal(yield* fs.readFileString(join(releaseWorkspace, 'silk.toml')), workspaceManifest)
  const summary = 'Use native release commands'
  const migration =
    'Replace "silk changes" with "silk change".\nKeep release records in version control.'
  // Notes nest a migration under its change, so its later lines are indented.
  const renderedMigration = migration.replaceAll('\n', '\n    ')
  const addedChange = yield* invoke(silkTool,
    ['change', 'minor', summary, '--migration', migration],
    releaseNested,
    changesEnvironment,
  )
  assert.equal(addedChange.status, 0, addedChange.stderr)
  const pendingChanges = yield* fs.readDirectory(join(releaseMember, '.changes'))
  assert.equal(pendingChanges.length, 1)
  const [pendingChange] = pendingChanges
  assert.ok(pendingChange)
  assert.match(pendingChange, /^[0-9a-f]{32}\.md$/)
  const preview = yield* invoke(silkTool,
    ['change', '--dir', 'compiler', 'status', '--tag', 'beta'],
    releaseWorkspace,
    changesEnvironment,
  )
  assert.equal(preview.status, 0, preview.stderr)
  assert.match(preview.stdout, /native-release: 1\.0\.0 -> 1\.1\.0-beta\.1/)
  assert.match(yield* fs.readFileString(join(releaseMember, 'silk.toml')), /version = "1.0.0"/)
  const prereleased = yield* invoke(silkTool,
    ['change', '--dir', 'compiler', 'version', '--tag', 'beta'],
    releaseWorkspace,
    changesEnvironment,
  )
  assert.equal(prereleased.status, 0, prereleased.stderr)
  const archive = join(releaseMember, '.changes/releases/1.1.0-beta.1.toml')
  const releaseArchive = yield* fs.readFileString(archive)
  assert.equal(yield* fs.exists(join(releaseMember, '.changes', pendingChange)), false)
  assert.match(yield* fs.readFileString(join(releaseMember, 'CHANGELOG.md')), /## 1\.1\.0-beta\.1/)
  // The release TOML, not hand-edited Markdown, supplies carried promotion notes.
  const correctedSummary = 'Use corrected native release commands'
  assert.ok(releaseArchive.includes(summary))
  yield* fs.writeFileString(archive, releaseArchive.replace(summary, correctedSummary))
  yield* fs.writeFileString(join(releaseMember, 'CHANGELOG.md'), 'Manual notes must disappear.\n')
  // Publication reads corrected TOML, not the hand-edited derived Markdown.
  const betaPublication = yield* invoke(silkTool,
    ['change', 'release', '--json'],
    releaseNested,
    changesEnvironment,
  )
  assert.equal(betaPublication.status, 0, betaPublication.stderr)
  const beta = yield* decodeRelease(betaPublication.stdout)
  assert.equal(beta.package, 'native-release')
  assert.equal(beta.version, '1.1.0-beta.1')
  assert.equal(beta.tag, 'v1.1.0-beta.1')
  assert.equal(beta.prerelease, true)
  assert.ok(beta.notes.includes(correctedSummary))
  assert.ok(beta.notes.includes(renderedMigration))
  assert.ok(!beta.notes.includes('Manual notes'))
  const promoted = yield* invoke(silkTool, ['change', 'version'], releaseNested, changesEnvironment)
  assert.equal(promoted.status, 0, promoted.stderr)
  assert.match(yield* fs.readFileString(join(releaseMember, 'silk.toml')), /version = "1.1.0"/)
  const changelog = yield* fs.readFileString(join(releaseMember, 'CHANGELOG.md'))
  assert.match(changelog, /## 1\.1\.0\n/)
  assert.ok(changelog.includes(correctedSummary))
  assert.ok(changelog.includes(renderedMigration))
  assert.ok(!changelog.includes('Manual notes'))
  const stableArchive = yield* fs.readFileString(
    join(releaseMember, '.changes/releases/1.1.0.toml'),
  )
  assert.match(stableArchive, /\nfrom = "1\.1\.0-beta\.1"\nversion = "1\.1\.0"\n/)
  assert.ok(stableArchive.includes(correctedSummary))
  const stablePublication = yield* invoke(silkTool,
    ['change', 'release', '--json'],
    releaseNested,
    changesEnvironment,
  )
  assert.equal(stablePublication.status, 0, stablePublication.stderr)
  const stable = yield* decodeRelease(stablePublication.stdout)
  assert.equal(stable.version, '1.1.0')
  assert.equal(stable.tag, 'v1.1.0')
  assert.equal(stable.prerelease, false)
  assert.ok(stable.notes.includes(correctedSummary))
  assert.ok(stable.notes.includes(renderedMigration))
  const expectedHistory = {
    package: 'native-release',
    from: '1.0.0',
    to: '1.1.0',
    releases: [
      {
        format: 1,
        package: 'native-release',
        from: '1.1.0-beta.1',
        version: '1.1.0',
        base: '1.0.0',
        changes: [
          {
            id: pendingChange,
            bump: 'minor',
            summary: correctedSummary,
            migration,
            updated: false,
          },
        ],
      },
    ],
  }
  for (const args of [
    ['change', '--dir', 'compiler', 'since', '1.0.0', '--json'],
    [
      'change',
      '--dir',
      'changes',
      'since',
      'released',
      '--from',
      '1.0.0',
      '--source',
      '../compiler',
      '--json',
    ],
  ]) {
    const history = yield* invoke(silkTool, args, releaseWorkspace, changesEnvironment)
    assert.equal(history.status, 0, history.stderr)
    assert.equal(history.stderr, '')
    assert.deepEqual(yield* decodeJson(history.stdout), expectedHistory)
  }
  // A writer interrupted before its ready marker leaves a lock but no applied changes.
  const releaseLock = join(releaseMember, '.changes/.lock')
  yield* fs.makeDirectory(releaseLock)
  const locked = yield* invoke(silkTool, ['change', 'status'], releaseNested, changesEnvironment)
  assert.equal(locked.status, 1)
  assert.match(locked.stderr, /silk change .*recover/)
  const recovered = yield* invoke(silkTool,
    ['change', '--dir', 'compiler', 'recover'],
    releaseWorkspace,
    changesEnvironment,
  )
  assert.equal(recovered.status, 0, recovered.stderr)
  assert.equal(yield* fs.exists(releaseLock), false)
  assert.equal(
    yield* fs.readFileString(join(releaseMember, '.changes/releases/1.1.0.toml')),
    stableArchive,
  )
  assert.equal(yield* fs.exists(join(releaseWorkspace, 'changes/.changes')), false)
  const ir = yield* invoke(silk, [...argumentsFor('module.ll'), '--emit', 'llvm-ir'], directory, {
    ...process.env,
    SILK_CLANG: sentinel,
  })
  assert.equal(ir.status, 0, ir.stderr)
  assert.equal(ir.error, undefined)
  assert.equal(yield* fs.exists(marker), false, 'IR output must not invoke Clang')
  assert.equal(yield* fs.exists(join(directory, 'module.ll.silk.bc')), false)
  const bytes = yield* fs.readFile(join(directory, 'module.ll'))
  assert.ok(bytes.length > 0)
  const verified = yield* invoke(
    clang,
    ['-x', 'ir', '-c', 'module.ll', '-o', 'verified.o'],
    directory,
  )
  assert.equal(verified.status, 0, verified.stderr)
  // A debug build's IR carries the line tables its objects get, which Clang reads as written.
  const debugIr = yield* invoke(silk, [...argumentsFor('debug.ll'), '--debug', 'true', '--optimization', 'none', '--emit', 'llvm-ir'],
    directory, { ...process.env, SILK_CLANG: sentinel })
  assert.equal(debugIr.status, 0, debugIr.stderr)
  const debugText = yield* fs.readFileString(join(directory, 'debug.ll'))
  assert.match(debugText, /^define [^\n]* !dbg !\d+ \{$/m)
  assert.match(debugText, /= distinct !DISubprogram\(name: "main\.main", scope: !\d+, file: !\d+, line: \d+,/)
  assert.match(debugText, /, !dbg !\d+\n/)
  assert.match(debugText, /= !DIFile\(filename: "[^"]*main\.silk"/)
  const debugObject = yield* invoke(clang, ['-x', 'ir', '-c', 'debug.ll', '-o', 'debug.o'], directory)
  assert.equal(debugObject.status, 0, debugObject.stderr)
  const debugRows = yield* invoke(join(dirname(clang), 'llvm-dwarfdump'), ['--debug-line', 'debug.o'], directory)
  assert.equal(debugRows.status, 0, debugRows.stderr)
  assert.match(debugRows.stdout, /^0x[0-9a-f]+\s+[1-9]\d*\s+\d+\s/m)
  // A debug build declares each parameter and binding at the slot that holds it, with its type, so
  // a debugger reads them by name. A binding a return writes in place is declared at the result.
  yield* fs.writeFileString(
    join(directory, 'variables.silk'),
    'fn pick(values: &[i32], index: usize) -> i32 {\n  let total = values[index] + 1\n  return total\n}\n\n' +
      'pub fn main() -> i32 {\n  let values = [1, 2, 3]\n  let chosen = pick(&values, 1)\n  return chosen - 3\n}\n',
  )
  const variablesIr = yield* invoke(silk, ['build', 'variables.silk', '-o', 'variables.ll', '--stdlib', standardLibrary,
    '--debug', 'true', '--optimization', 'none', '--emit', 'llvm-ir'], directory, { ...process.env, SILK_CLANG: sentinel })
  assert.equal(variablesIr.status, 0, variablesIr.stderr)
  assert.match(yield* fs.readFileString(join(directory, 'variables.ll')), /#dbg_declare\(ptr %[\w.]+, !\d+, !DIExpression\(\), !\d+\)/)
  // The slots and parameter spills before a function's first statement carry no location, so a
  // debugger's prologue ends after them and a breakpoint on the function reads its parameters.
  const variablesBitcode = yield* invoke(silk, ['build', 'variables.silk', '-o', 'variables.bc', '--stdlib', standardLibrary,
    '--debug', 'true', '--optimization', 'none', '--emit', 'llvm-bitcode'], directory, { ...process.env, SILK_CLANG: clang })
  assert.equal(variablesBitcode.status, 0, variablesBitcode.stderr)
  const fromBitcode = yield* invoke(join(dirname(clang), 'llvm-dis'), ['variables.bc', '-o', 'variables-bitcode.ll'], directory)
  assert.equal(fromBitcode.status, 0, fromBitcode.stderr)
  for (const listing of ['variables.ll', 'variables-bitcode.ll']) {
    const text = yield* fs.readFileString(join(directory, listing))
    const subprogram = text.match(/^(!\d+) = distinct !DISubprogram\(name: "variables\.pick"/m)?.[1]
    assert.ok(subprogram, listing)
    // Its body up to the first located instruction holds the slots and a spill of each parameter.
    const body = text.slice(text.indexOf(`!dbg ${subprogram} {\n`))
    const opening = body.slice(0, body.indexOf(', !dbg '))
    assert.match(opening, /^\s*%[\w.]+ = alloca /m, listing)
    assert.ok((opening.match(/^\s*store /gm)?.length ?? 0) >= 3, listing)
  }
  const fromText = yield* invoke(clang, ['-x', 'ir', '-c', 'variables.ll', '-o', 'variables-text.o'], directory)
  assert.equal(fromText.status, 0, fromText.stderr)
  const variablesObject = yield* invoke(silk, ['build', 'variables.silk', '-o', 'variables.o', '--stdlib', standardLibrary,
    '--debug', 'true', '--optimization', 'none', '--emit', 'object'], directory, { ...process.env, SILK_CLANG: clang })
  assert.equal(variablesObject.status, 0, variablesObject.stderr)
  const literal = (text: string) => text.replace(/[[\]&;().]/g, '\\$&')
  // One debug-info entry with `tag`, `name` and `type`, without crossing into the next entry.
  const declared = (tag: string, name: string, type: string) =>
    new RegExp(`${tag}\\n(?:[ \\t]+DW_AT_\\w+[^\\n]*\\n)*?[ \\t]+DW_AT_name\\t\\("${name}"\\)\\n` +
      `(?:[ \\t]+DW_AT_\\w+[^\\n]*\\n)*?[ \\t]+DW_AT_type\\t\\([^"\\n]*"${literal(type)}"\\)`)
  for (const object of ['variables-text.o', 'variables.o']) {
    const variablesInfo = yield* invoke(join(dirname(clang), 'llvm-dwarfdump'), ['--debug-info', object], directory)
    assert.equal(variablesInfo.status, 0, variablesInfo.stderr)
    assert.doesNotMatch(variablesInfo.stderr, /invalid|error/i, object)
    assert.match(variablesInfo.stdout, declared('DW_TAG_formal_parameter', 'values', '&[i32]'), object)
    assert.match(variablesInfo.stdout, declared('DW_TAG_formal_parameter', 'index', 'usize'), object)
    assert.match(variablesInfo.stdout, declared('DW_TAG_variable', 'total', 'i32'), object)
    assert.match(variablesInfo.stdout, declared('DW_TAG_variable', 'values', '[i32; 3]'), object)
    assert.match(variablesInfo.stdout, /DW_TAG_member\n[ \t]+DW_AT_name\t\("length"\)/, object)
    assert.match(variablesInfo.stdout, /DW_TAG_member\n[ \t]+DW_AT_name\t\("\[2\]"\)/, object)
  }
  const captured = join(directory, 'completed-backend.bc')
  const linker = join(directory, 'clang-capture')
  yield* fs.writeFileString(
    linker,
    `#!/bin/sh\nfor input in "$@"; do\ncase "$input" in\n*.silk.bc) cp "$input" ${quote(captured)} ;;\nesac\ndone\nexec ${quote(clang)} "$@"\n`,
  )
  yield* fs.chmod(linker, 0o755)
  const linked = yield* invoke(silk, argumentsFor('program'), directory, {
    ...process.env,
    SILK_CLANG: linker,
  })
  assert.equal(linked.status, 0, linked.stderr)
  // Borrow-check receipts are for the harnesses that set SILK_RECEIPTS, not a successful build.
  assert.doesNotMatch(linked.stderr, /SILK_GAP/)
  const receipted = yield* invoke(silk, argumentsFor('receipted'), directory, {
    ...process.env,
    SILK_CLANG: clang,
    SILK_RECEIPTS: '1',
  })
  assert.equal(receipted.status, 0, receipted.stderr)
  assert.match(receipted.stderr, /^SILK_GAP borrow-check: \d+ bodies not borrow-checked/m)
  // The single-source `Compiled` line names the paths from the working directory, never with `../`
  // steps relative to the source's directory, and an output outside it absolutely.
  assert.match(linked.stdout, /^Compiled main\.silk -> program \(llvm, /)
  const outsidePath = join(dirname(directory), `${basename(directory)}-outside.ll`)
  const outside = yield* invoke(
    silk,
    [...argumentsFor(outsidePath), '--emit', 'llvm-ir'],
    directory,
  )
  assert.equal(outside.status, 0, outside.stderr)
  assert.ok(outside.stdout.startsWith(`Compiled main.silk -> ${outsidePath} (llvm, `), outside.stdout)
  yield* fs.remove(outsidePath)
  // A single-source rejection prints the human diagnostic; only SILK_RECEIPTS selects the
  // SILK_BUILD_ERROR record the corpus harness parses.
  yield* fs.writeFileString(join(directory, 'bad.silk'), 'pub fn main() -> i32 { return "x" }\n')
  const badArguments = ['build', 'bad.silk', '-o', 'bad', '--stdlib', standardLibrary]
  const human = yield* invoke(silk, badArguments, directory, { ...process.env, SILK_CLANG: clang })
  assert.notEqual(human.status, 0)
  assert.doesNotMatch(human.stderr, /SILK_BUILD_ERROR/)
  assert.match(human.stderr, /SEM\d{4}/)
  assert.match(human.stderr, /bad\.silk:1:/)
  const machine = yield* invoke(silk, badArguments, directory, {
    ...process.env,
    SILK_CLANG: clang,
    SILK_RECEIPTS: '1',
  })
  assert.match(machine.stderr, /^SILK_BUILD_ERROR=\{"code":"SEM\d{4}"/m)
  // A shuffle index out of range is refused with the range, not the vector shape rule (SEM0239).
  yield* fs.writeFileString(
    join(directory, 'shuffle.silk'),
    'pub fn main() -> i32 {\n  let u = Intrinsic.simdSplat<simd<u32, 4>>(1)\n' +
      '  let h = Intrinsic.simdShuffle<simd<u32, 4>, simd<u32, 4>>(u, u, [0, 1, 2, 8])\n  return 0\n}\n',
  )
  const shuffled = yield* invoke(
    silk,
    ['build', 'shuffle.silk', '-o', 'shuffle', '--stdlib', standardLibrary],
    directory,
    { ...process.env, SILK_CLANG: clang },
  )
  assert.notEqual(shuffled.status, 0)
  assert.match(
    shuffled.stderr,
    /shuffle\.silk:3:67: error\[SEM0239\] Intrinsic\.simdShuffle needs 4 static lane indices, one per result lane, each below 8/,
  )
  // The linked bitcode and the printed IR are one module: LLVM reads both back to the same text,
  // apart from the module's own file name and the local value names the linked bitcode leaves out.
  const disassembled = Effect.fnUntraced(function* (input: string, output: string) {
    const read = yield* invoke(join(dirname(clang), 'opt'), ['-S', '-passes=strip', input, '-o', output], directory)
    assert.equal(read.status, 0, read.stderr)
    return (yield* fs.readFileString(join(directory, output)))
      .split('\n')
      .filter((line) => !line.startsWith('; ModuleID') && !line.startsWith('source_filename'))
      .join('\n')
  })
  const assembled = yield* invoke(join(dirname(clang), 'llvm-as'), ['module.ll', '-o', 'module.bc'], directory)
  assert.equal(assembled.status, 0, assembled.stderr)
  assert.equal(
    yield* disassembled(captured, 'completed-backend.ll'),
    yield* disassembled('module.bc', 'module-read.ll'),
    'IR output must print the exact module passed to executable linking',
  )
  assert.equal(yield* fs.exists(join(directory, 'program.silk.bc')), false)
  const ran = yield* invoke(join(directory, 'program'), [], directory)
  assert.equal(ran.status, 42, ran.stderr)
  const explicit = yield* invoke(
    silk,
    [...argumentsFor('explicit'), '--emit', 'final'],
    directory,
    { ...process.env, SILK_CLANG: clang },
  )
  assert.equal(explicit.status, 0, explicit.stderr)
  assert.equal(yield* fs.exists(join(directory, 'explicit.silk.bc')), false)
  // Without SILK_CLANG the compiler runs the first `clang` on PATH, also through a symbolic link
  // as PATH entries usually are, and with none there it refuses before linking.
  const ambient = Object.fromEntries(
    Object.entries(process.env).filter(([name]) => name !== 'SILK_CLANG'),
  )
  const pathTools = join(directory, 'tools')
  yield* fs.makeDirectory(pathTools)
  yield* fs.symlink(sentinel, join(pathTools, 'clang'))
  const onPath = yield* invoke(silk, argumentsFor('on-path'), directory, {
    ...ambient,
    PATH: `${pathTools}:${yield* ambientPath}`,
  })
  assert.notEqual(onPath.status, 0, 'the sentinel clang fails the link')
  assert.equal(yield* fs.exists(marker), true, 'the clang on PATH must run')
  yield* fs.remove(marker)
  yield* fs.makeDirectory(join(directory, 'no-tools'))
  const clangless = yield* invoke(silk, argumentsFor('clangless'), directory, {
    ...ambient,
    PATH: join(directory, 'no-tools'),
  })
  assert.equal(clangless.status, 2, 'a missing clang is an operational failure')
  assert.equal(yield* fs.exists(join(directory, 'clangless')), false)
  // `--clang` wins over SILK_CLANG: a path resolves against the working directory and a bare name
  // is searched on PATH.
  const flagged = yield* invoke(
    silk,
    [...argumentsFor('flagged'), '--clang', './clang-sentinel'],
    directory,
    { ...process.env, SILK_CLANG: clang },
  )
  assert.notEqual(flagged.status, 0, 'the sentinel clang fails the link')
  assert.equal(yield* fs.exists(marker), true, 'the --clang path must run')
  yield* fs.remove(marker)
  const named = yield* invoke(silk, [...argumentsFor('named'), '--clang', 'clang'], directory, {
    ...process.env,
    SILK_CLANG: clang,
    PATH: `${pathTools}:${yield* ambientPath}`,
  })
  assert.notEqual(named.status, 0, 'the sentinel clang fails the link')
  assert.equal(yield* fs.exists(marker), true, 'a bare --clang name must run from PATH')
  yield* fs.remove(marker)
  const unnamed = yield* invoke(
    silk,
    [...argumentsFor('unnamed'), '--clang', 'no-such-clang'],
    directory,
    { ...process.env, SILK_CLANG: clang },
  )
  assert.equal(unnamed.status, 2, 'a --clang name missing from PATH is an operational failure')
  // A SILK_CLANG that cannot start is named with where it came from.
  const unstarted = yield* invoke(silk, argumentsFor('unstarted'), directory, {
    ...process.env,
    SILK_CLANG: join(directory, 'no-such-clang'),
  })
  assert.equal(unstarted.status, 2, unstarted.stderr)
  assert.match(
    unstarted.stderr,
    /silk: cannot run the C compiler .*no-such-clang \(from SILK_CLANG\)/,
  )
  // A --stdlib that holds no standard library is named, not reported as ARTIFACT-001.
  const noLibrary = yield* invoke(
    silk,
    ['build', 'main.silk', '-o', 'no-library', '--stdlib', join(directory, 'no-library')],
    directory,
    { ...process.env, SILK_CLANG: clang },
  )
  assert.equal(noLibrary.status, 1, noLibrary.stderr)
  assert.match(noLibrary.stderr, /--stdlib .*no-library is not a standard library directory/)
  assert.equal(yield* fs.exists(join(directory, 'unnamed')), false)
  // Another native target emits its IR without linking; only the host links a native executable.
  const foreign =
    process.platform === 'darwin' ? 'x86_64-unknown-linux-gnu' : 'aarch64-apple-darwin'
  const cross = yield* invoke(
    silk,
    [...argumentsFor('cross.ll'), '--emit', 'llvm-ir', '--target', foreign],
    directory,
    { ...process.env, SILK_CLANG: sentinel },
  )
  assert.equal(cross.status, 0, cross.stderr)
  assert.equal(yield* fs.exists(marker), false, 'cross-target IR output must not invoke Clang')
  const crossIr = yield* fs.readFile(join(directory, 'cross.ll'))
  assert.ok(crossIr.length > 0)
  assert.notDeepEqual(crossIr, bytes, 'IR must follow the requested target, not the host')
  // ARM64 inline assembly shares the machine contract across Linux and Darwin. Exercise
  // source admission, flags normalization and the actual instruction, not just a successful build.
  const hintSource = [
    'unsafe fn hint() -> () {',
    '  unsafe Intrinsic.assembly<()>("yield", "", "", "write", true, false, ())',
    '}',
    'unsafe fn add(left: u64, right: u64) -> u64 {',
    '  return unsafe Intrinsic.assembly<u64>("adds $0, $1, $2", "={x0},0,{x17}", "flags", "none", false, false, (left, right))',
    '}',
    'pub fn main() -> i32 {',
    '  unsafe hint()',
    '  let total = unsafe add(40, 2)',
    '  if total == 42 { return 42 }',
    '  return 1',
    '}',
    '',
  ].join('\n')
  yield* fs.writeFileString(join(directory, 'hint.silk'), hintSource)
  for (const target of ['aarch64-apple-darwin', 'aarch64-unknown-linux-gnu']) {
    const hintArguments = (output: string) => [
      'build', 'hint.silk', '-o', output, '--stdlib', standardLibrary, '--target', target,
    ]
    const hintIr = yield* invoke(
      silk,
      [...hintArguments('hint.ll'), '--emit', 'llvm-ir'],
      directory,
      { ...process.env, SILK_CLANG: sentinel },
    )
    assert.equal(hintIr.status, 0, hintIr.stderr)
    const hintText = yield* fs.readFileString(join(directory, 'hint.ll'))
    assert.match(hintText, /call void asm sideeffect "yield", "~\{memory\}"\(\) memory\(write,/)
    assert.match(hintText, /call i64 asm "adds \$0, \$1, \$2", "=\{x0\},0,\{x17\},~\{cc\}"/)
    const hintAssembly = yield* invoke(
      silk,
      [...hintArguments('hint.s'), '--emit', 'assembly'],
      directory,
      { ...process.env, SILK_CLANG: clang },
    )
    assert.equal(hintAssembly.status, 0, hintAssembly.stderr)
    const machineText = yield* fs.readFileString(join(directory, 'hint.s'))
    assert.match(machineText, /^\s*yield\s*$/m)
    assert.match(machineText, /^\s*adds\s+x0,\s*x0,\s*x17\s*$/m)
    const nativeHost = process.arch === 'arm64' &&
      ((process.platform === 'darwin' && target === 'aarch64-apple-darwin') ||
        (process.platform === 'linux' && target === 'aarch64-unknown-linux-gnu'))
    if (nativeHost) {
      const hintBuild = yield* invoke(
        silk,
        hintArguments('hint'),
        directory,
        { ...process.env, SILK_CLANG: clang },
      )
      assert.equal(hintBuild.status, 0, hintBuild.stderr)
      const hinted = yield* invoke(join(directory, 'hint'), [], directory)
      assert.equal(hinted.status, 42, hinted.stderr)
    }
  }
  // Reserved/ABI registers are invalid as inputs, outputs and clobbers. Unsupported targets,
  // lane shapes, operand references, overlaps and contradictory effects still fail before Clang.
  const rejectedAssembly = [
    ['reserved output', 'u64', 'mov $0, #0', '={x18}', '', 'none', true, '()'],
    ['reserved input', '()', 'yield', '{x18}', '', 'none', true, '.(word)'],
    ...['x18', 'x19', 'x29', 'x30', 'sp', 'rax'].map((register) =>
      [`clobber ${register}`, '()', 'yield', '', register, 'none', true, '()'] as const),
    ['overlapping clobber', 'u64', 'mov $0, #0', '={x0}', 'x0', 'none', true, '()'],
    ['invalid operand lane', '()', 'yield', '{x0}', '', 'none', true, '.(narrow)'],
    ['missing operand', '()', 'yield', '{x0}', '', 'none', true, '()'],
    ['unknown operand reference', '()', 'mov $0, #0', '', '', 'none', true, '()'],
    ['unobservable write', '()', 'yield', '', '', 'write', false, '()'],
  ] as const
  for (const [name, result, template, constraints, clobbers, memory, sideEffects, inputs] of rejectedAssembly) {
    yield* fs.writeFileString(
      join(directory, 'invalid-assembly.silk'),
      `pub fn main() -> i32 {\n  let word: u64 = 1\n  let narrow: u32 = 1\n  unsafe Intrinsic.assembly<${result}>("${template}", "${constraints}", "${clobbers}", "${memory}", ${sideEffects}, false, ${inputs})\n  return 0\n}\n`,
    )
    const rejected = yield* invoke(
      silk,
      ['build', 'invalid-assembly.silk', '-o', 'invalid-assembly.ll', '--stdlib', standardLibrary,
        '--target', 'aarch64-apple-darwin', '--emit', 'llvm-ir'],
      directory,
      { ...process.env, SILK_CLANG: sentinel },
    )
    assert.notEqual(rejected.status, 0, `accepted ${name}`)
    assert.match(rejected.stderr, /SEM0214/, `${name}: ${rejected.stderr}`)
  }
  const wasmHint = yield* invoke(
    silk,
    ['build', 'hint.silk', '-o', 'wasm-hint.ll', '--stdlib', standardLibrary, '--target', 'wasm32-unknown-unknown',
      '--emit', 'llvm-ir'],
    directory,
    { ...process.env, SILK_CLANG: sentinel },
  )
  assert.notEqual(wasmHint.status, 0, 'Wasm must not admit native CPU hints')
  assert.match(wasmHint.stderr, /SEM0214/)
  // wasm32 links freestanding on any host, with no C runtime and no host imports.
  const wasm = yield* invoke(
    silk,
    [...argumentsFor('program.wasm'), '--target', 'wasm32-unknown-unknown'],
    directory,
    { ...process.env, SILK_CLANG: clang },
  )
  assert.equal(wasm.status, 0, wasm.stderr)
  const wasmModule = new WebAssembly.Module(yield* fs.readFile(join(directory, 'program.wasm')))
  assert.deepEqual(WebAssembly.Module.imports(wasmModule), [])
  assert.deepEqual(
    WebAssembly.Module.exports(wasmModule)
      .map((entry) => entry.name)
      .sort(),
    ['main', 'memory', 'silk_report', 'silk_report_length'],
    'a module exports only its named C exports, its memory and its report buffer',
  )
  const wasmMain = new WebAssembly.Instance(wasmModule, {}).exports.main as () => number
  assert.equal(wasmMain(), 42)
  // A trap and an unhandled error write their Silk report into the module, and the std lib's
  // runner turns it into an Error whose stack names the module's frames (#2599).
  const runner = (yield* Effect.promise(
    () => import(pathToFileURL(join(standardLibrary, 'host/wasm-runner.mjs')).href),
  )) as {
    runWasm: (
      bytes: Uint8Array,
      options?: { onReport?: (report: string) => void; onLog?: (level: string, text: string) => void },
    ) => Promise<number>
    SilkError: new (...values: Array<unknown>) => Error & { report: string }
  }
  // `pick` lives in a second file, so the line table names two sources.
  yield* fs.writeFileString(
    join(directory, 'picking.silk'),
    'pub fn pick(values: &[i32], at: usize) -> i32 { return values[at] }\n',
  )
  yield* fs.writeFileString(
    join(directory, 'trap.silk'),
    [
      'import picking',
      'fn outer(at: usize) -> i32 { let values: [i32; 2] = [1, 2] return picking.pick(&values, at) }',
      'pub fn main() -> i32 { return outer(5) }',
      '',
    ].join('\n'),
  )
  yield* fs.writeFileString(
    join(directory, 'failure.silk'),
    [
      'import silk.io.writer {Writer, WriterError}',
      'import silk.text.format {Debug, Format, Formatter}',
      'pub struct ConfigError { pub code: i32 }',
      'impl Debug for ConfigError {',
      '  effect fn debug(self: &Self, formatter: &mut Formatter) -> () ! WriterError ? &mut Writer {',
      '    return run Format.debugFields(self, "ConfigError", &mut formatter)',
      '  }',
      '}',
      'effect fn load(code: i32) -> i32 ! ConfigError { if code > 0 { fail ConfigError { code: code } } return code }',
      'pub effect fn main() -> () ! ConfigError { drop run load(7) }',
      '',
    ].join('\n'),
  )
  for (const name of ['trap', 'failure']) {
    const built = yield* invoke(
      silk,
      ['build', `${name}.silk`, '-o', `${name}.wasm`, '--stdlib', standardLibrary, '--target', 'wasm32-unknown-unknown',
        '--optimization', 'none', '--debug', 'true'],
      directory,
      { ...process.env, SILK_CLANG: clang },
    )
    assert.equal(built.status, 0, built.stderr)
  }
  // A debug browser module ships without its DWARF: the module with it is `<output>.debug.wasm`,
  // and a source map derived from its lines is `<output>.map`, each named by a custom section.
  const shipped = new WebAssembly.Module(yield* fs.readFile(join(directory, 'trap.wasm')))
  const sectionText = (name: string) =>
    WebAssembly.Module.customSections(shipped, name).map((section) => {
      const bytes = new Uint8Array(section)
      return new TextDecoder().decode(bytes.subarray(1, 1 + bytes[0]))
    })
  assert.deepEqual(WebAssembly.Module.customSections(shipped, '.debug_info'), [])
  assert.deepEqual(sectionText('external_debug_info'), ['trap.wasm.debug.wasm'])
  assert.deepEqual(sectionText('sourceMappingURL'), ['trap.wasm.map'])
  const withDwarf = new WebAssembly.Module(yield* fs.readFile(join(directory, 'trap.wasm.debug.wasm')))
  assert.equal(WebAssembly.Module.customSections(withDwarf, '.debug_line').length, 1)
  const sourceMap = JSON.parse(yield* fs.readFileString(join(directory, 'trap.wasm.map'))) as {
    version: number
    sources: Array<string>
    sourcesContent: Array<string | null>
    mappings: string
  }
  assert.equal(sourceMap.version, 3)
  const trapSource = sourceMap.sources.findIndex((path) => path.endsWith('/trap.silk'))
  assert.ok(trapSource >= 0, sourceMap.sources.join(', '))
  assert.equal(sourceMap.sourcesContent[trapSource], yield* fs.readFileString(join(directory, 'trap.silk')))
  // Each sequence starts in file 1, so a function there names it without `set_file`.
  const pickingSource = sourceMap.sources.findIndex((path) => path.endsWith('/picking.silk'))
  assert.ok(pickingSource >= 0, sourceMap.sources.join(', '))
  assert.match(sourceMap.mappings, /^[A-Za-z0-9+/]+(,[A-Za-z0-9+/]+)*$/)
  const trapBytes = yield* fs.readFile(join(directory, 'trap.wasm'))
  const trapped = yield* Effect.promise(() =>
    runner.runWasm(trapBytes).then(
      () => undefined,
      (error: unknown) => error,
    )
  )
  assert.ok(trapped instanceof runner.SilkError, String(trapped))
  assert.equal(trapped.message, 'fatal trap: index out of bounds')
  assert.match(trapped.report, /^fatal trap: index out of bounds\n {2}at picking\.pick \(picking:1:\d+\)\n/)
  assert.match(trapped.stack ?? '', /trap\.outer/, 'the engine stack names the callers from the name section')
  const reports: Array<string> = []
  const failureBytes = yield* fs.readFile(join(directory, 'failure.wasm'))
  const failedStatus = yield* Effect.promise(() =>
    runner.runWasm(failureBytes, { onReport: (report) => reports.push(report) })
  )
  assert.equal(failedStatus, 1)
  assert.match(
    reports.join(''),
    /^unhandled error: failure\.ConfigError\n {2}at failure\.load \(failure:9:\d+\)\n {2}at failure\.main \(failure:10:\d+\)\nunhandled value: ConfigError \{ code: 7 \}\n$/,
  )
  // `ConsoleLogger` hands each message to the host's console through the one import a module
  // that logs this way has; a message longer than its buffer arrives in parts the runner joins.
  yield* fs.writeFileString(
    join(directory, 'logging.silk'),
    [
      'import silk.core.effect { Effect }',
      'import silk.io.logger { Logger }',
      'import silk.concurrency.sync { Arc }',
      'import silk.mem.allocator { Allocator, OutOfMemoryError }',
      'import silk.io.logger_console { ConsoleLogger }',
      'pub effect fn main() -> () ! OutOfMemoryError {',
      '  let mut allocator = Allocator.systemAllocatorProvider()',
      '  let logger = run Arc<ConsoleLogger>.make(ConsoleLogger.make()) |> Effect.provideMut<Allocator>(&mut allocator)',
      `  let values = .{ name: "silk", long: "${'x'.repeat(600)}" }`,
      '  run Effect.logInfo("{name} started", &values) |> Effect.provideAmbient<Logger>(&logger)',
      '  run Effect.logError("long {long}!", &values) |> Effect.provideAmbient<Logger>(&logger)',
      '  return ()',
      '}',
      '',
    ].join('\n'),
  )
  const logBuilt = yield* invoke(
    silk,
    ['build', 'logging.silk', '-o', 'logging.wasm', '--stdlib', standardLibrary, '--target', 'wasm32-unknown-unknown'],
    directory,
    { ...process.env, SILK_CLANG: clang },
  )
  assert.equal(logBuilt.status, 0, logBuilt.stderr)
  const logBytes = yield* fs.readFile(join(directory, 'logging.wasm'))
  assert.deepEqual(WebAssembly.Module.imports(new WebAssembly.Module(logBytes)), [
    { module: 'silk', name: 'console', kind: 'function' },
  ])
  const consoleLines: Array<[string, string]> = []
  const loggedStatus = yield* Effect.promise(() =>
    runner.runWasm(logBytes, { onLog: (level, text) => consoleLines.push([level, text]) })
  )
  assert.equal(loggedStatus, 0)
  assert.deepEqual(consoleLines, [['info', 'silk started'], ['error', `long ${'x'.repeat(600)}!`]])
  // Clang's generic wasm CPU enables bulk memory only from Clang 19, and the runtime needs it: the
  // compiler asks for it, so a Clang whose default leaves it off still builds the module.
  const withoutBulkMemory = join(directory, 'clang-without-bulk-memory')
  yield* fs.writeFileString(
    withoutBulkMemory,
    `#!/bin/sh\nexec ${quote(clang)} -mno-bulk-memory "$@"\n`,
  )
  yield* fs.chmod(withoutBulkMemory, 0o755)
  const olderClang = yield* invoke(
    silk,
    [...argumentsFor('older.wasm'), '--target', 'wasm32-unknown-unknown'],
    directory,
    { ...process.env, SILK_CLANG: withoutBulkMemory },
  )
  assert.equal(olderClang.status, 0, olderClang.stderr)
  const olderModule = new WebAssembly.Module(yield* fs.readFile(join(directory, 'older.wasm')))
  const olderMain = new WebAssembly.Instance(olderModule, {}).exports.main as () => number
  assert.equal(olderMain(), 42)
  // An adopted allocation's drop calls its reclaim function. wasm32 numbers functions by table
  // index from 1, and an exported reclaim whose address is the module's first takes index 1, the
  // value that once marked system storage: both drops must reach the reclaim, not `free`.
  const adopted = join(directory, 'adopted')
  yield* fs.makeDirectory(adopted, { recursive: true })
  yield* fs.writeFileString(
    join(adopted, 'silk.toml'),
    '[package]\nname = "adopted"\nversion = "0.0.0"\nsilk-version = "0.0.0"\nsource = "."\n',
  )
  yield* fs.writeFileString(
    join(adopted, 'main.silk'),
    [
      'import silk.mem.layout { Layout }',
      'import silk.mem.pointer { Pointer }',
      '',
      '// Counts every reclaim through the context address, a `usize` the program owns.',
      'export "C" fn countReclaim(context: ?*mut u8) -> () {',
      '  let present = unsafe Intrinsic.pointerRequalify<?*mut u8, *mut u8>(context)',
      '  let counter = unsafe Intrinsic.pointerReinterpret<*mut u8, *mut usize>(present)',
      '  unsafe { Pointer.write<usize>(counter, Pointer.read<usize>(counter) + 1) }',
      '  return ()',
      '}',
      '',
      '// Adopts two allocations over its own storage and drops them; both drops must reach `countReclaim`.',
      'fn adoptTwice() -> usize {',
      '  let mut first: u32 = 0',
      '  let mut second: u32 = 0',
      '  let mut count: usize = 0',
      '  let counter = unsafe Intrinsic.pointerReinterpret<*mut usize, *mut u8>(Pointer.fromMutRef(&mut count))',
      '  let reclaim: extern "C" fn(?*mut u8) -> () = countReclaim',
      '  let at = unsafe Intrinsic.pointerReinterpret<*mut u32, *mut u8>(Pointer.fromMutRef(&mut first))',
      '  let next = unsafe Intrinsic.pointerReinterpret<*mut u32, *mut u8>(Pointer.fromMutRef(&mut second))',
      '  let one = unsafe Intrinsic.allocationAdopt(at, Layout { bytes: 4, alignment: 4 }, reclaim, counter)',
      '  let two = unsafe Intrinsic.allocationAdopt(next, Layout { bytes: 4, alignment: 4 }, reclaim, counter)',
      '  drop one',
      '  drop two',
      '  return count',
      '}',
      '',
      '// Exported so the reclaim address is the first function address the module takes.',
      'export "C" fn exercise() -> usize { return adoptTwice() }',
      '',
      'pub fn main() -> i32 {',
      '  return 42',
      '}',
      '',
    ].join('\n'),
  )
  const adoptedBuild = yield* invoke(
    silk,
    [
      'build',
      'main.silk',
      '-o',
      'adopted.wasm',
      '--target',
      'wasm32-unknown-unknown',
      '--stdlib',
      standardLibrary,
    ],
    adopted,
    { ...process.env, SILK_CLANG: clang },
  )
  assert.equal(adoptedBuild.status, 0, adoptedBuild.stderr)
  const adoptedModule = new WebAssembly.Instance(
    new WebAssembly.Module(yield* fs.readFile(join(adopted, 'adopted.wasm'))),
    {},
  )
  const exercise = adoptedModule.exports.exercise as () => number
  assert.equal(exercise(), 2, 'both adopted drops reach their reclaim function on wasm32')
  for (const selectors of [
    ['--emit', 'invalid'],
    ['--emit'],
    ['--emit', 'llvm-ir', '--emit', 'llvm-ir'],
    ['--emit', 'final', '--emit', 'llvm-ir'],
    // The artifact form is the manifest's `[package].kind`; `--emit` names only a stage.
    ['--emit', 'executable'],
    ['--emit', 'llvm-ir', '--target', 'no-such-target'],
    ['--emit', 'llvm-ir', '--target', foreign, '--target', foreign],
  ]) {
    const rejected = yield* invoke(silk, [...argumentsFor('rejected'), ...selectors], directory, {
      ...process.env,
      SILK_CLANG: sentinel,
    })
    assert.notEqual(rejected.status, 0, `accepted invalid selector ${selectors.join(' ')}`)
    assert.equal(yield* fs.exists(join(directory, 'rejected')), false)
    assert.equal(yield* fs.exists(marker), false)
  }
  // `run` builds the nearest project's debug executable below its output directory, then
  // becomes that program: the program's arguments and exit status pass through unchanged.
  const project = yield* invoke(
    silk,
    ['run', '--stdlib', standardLibrary, 'first', '--', '--stdlib'],
    directory,
    { ...process.env, SILK_CLANG: clang },
  )
  assert.equal(project.status, 42, project.stderr)
  const hostTarget = (yield* fs.readDirectory(join(directory, 'build'))).find((entry) => /^(x86_64|aarch64)-/.test(entry))
  assert.ok(hostTarget, 'run must place its executable below build/<target>')
  assert.equal(
    yield* fs.exists(join(directory, 'build', hostTarget, 'dev/native-build')),
    true,
  )
  // `debug` builds the same executable and becomes LLDB on it, with the program's arguments after
  // its path; `--coredump` belongs to WASI programs and is refused for a native one.
  const lldb = join(directory, 'fake-lldb')
  yield* fs.writeFileString(lldb, '#!/bin/sh\nprintf "%s\\n" "$@"\n')
  yield* fs.chmod(lldb, 0o755)
  const debugged = yield* invoke(
    silk,
    ['debug', '--stdlib', standardLibrary, 'first', '--', '--stdlib'],
    directory,
    { ...process.env, SILK_CLANG: clang, SILK_LLDB: lldb },
  )
  assert.equal(debugged.status, 0, debugged.stderr)
  // Before the program, LLDB gets a summary that shows a `string` by its length.
  const stringSummary = /^-o\nscript def silk_string\(value, internal\): [^\n]+\n-o\ntype summary add -x '\^string\(<\.\+>\)\?\$' -F silk_string\n/
  const debuggedProgram = /--\n\S*\/build\/[^/]+\/dev\/native-build\nfirst\n--stdlib\n$/
  assert.match(debugged.stdout, new RegExp(stringSummary.source + debuggedProgram.source))
  // An empty `SILK_LLDB` is unset: `debug` uses `lldb` on PATH.
  const lldbDirectory = join(directory, 'lldb-path')
  yield* fs.makeDirectory(lldbDirectory)
  yield* fs.copyFile(lldb, join(lldbDirectory, 'lldb'))
  yield* fs.chmod(join(lldbDirectory, 'lldb'), 0o755)
  const defaulted = yield* invoke(
    silk,
    ['debug', '--stdlib', standardLibrary],
    directory,
    { ...process.env, SILK_CLANG: clang, SILK_LLDB: '', PATH: `${lldbDirectory}:${process.env.PATH ?? ''}` },
  )
  assert.equal(defaulted.status, 0, defaulted.stderr)
  assert.match(defaulted.stdout, new RegExp(stringSummary.source + /--\n\S*\/dev\/native-build\n$/.source))
  const nativeCore = yield* invoke(
    silk,
    ['run', '--stdlib', standardLibrary, '--coredump', 'core.dump'],
    directory,
    { ...process.env, SILK_CLANG: clang },
  )
  assert.equal(nativeCore.status, 2, nativeCore.stderr)
  assert.match(nativeCore.stderr, /`--coredump` needs a WASI target/)
  // `clean` removes the whole output directory; a project already clean stays clean.
  const cleaned = yield* invoke(silk, ['clean'], directory)
  assert.equal(cleaned.status, 0, cleaned.stderr)
  assert.equal(yield* fs.exists(join(directory, 'build')), false)
  assert.equal(yield* fs.exists(join(directory, 'main.silk')), true)
  assert.match(cleaned.stdout, /^Removed \S+build\n$/)
  const recleaned = yield* invoke(silk, ['clean'], directory)
  assert.equal(recleaned.status, 0, recleaned.stderr)
  assert.match(recleaned.stdout, /^Nothing to clean: \S+build does not exist\n$/)
  // `init -t minimal` writes, offline, a project whose generated entry `run` builds and runs.
  const initialized = yield* invoke(silk, ['init', 'greeting', '-t', 'minimal'], directory)
  assert.equal(initialized.status, 0, initialized.stderr)
  // It names the project relative to the working directory, then what to run next: `cd` into the
  // project, then `silk run` with what it does. Output that is not a terminal has no escape codes.
  assert.equal(initialized.stdout, '  Created greeting from the minimal template\n\n  Next steps:\n    cd greeting\n    silk dev   run it, and run it again when you change it\n')
  const greeted = yield* invoke(
    silk,
    ['run', '--stdlib', standardLibrary],
    join(directory, 'greeting'),
    { ...process.env, SILK_CLANG: clang },
  )
  assert.equal(greeted.status, 0, greeted.stderr)
  assert.match(greeted.stdout, /Hello, world!/)
  // An installed compiler finds `<prefix>/lib/silk/stdlib` beside `<prefix>/bin` without
  // `--stdlib`, also through a symbolic link in another directory and as a bare name on PATH.
  const prefix = join(directory, 'prefix')
  yield* fs.makeDirectory(join(prefix, 'bin'), { recursive: true })
  yield* fs.makeDirectory(join(prefix, 'lib/silk'), { recursive: true })
  yield* fs.copyFile(silk, join(prefix, 'bin/silk'))
  yield* fs.chmod(join(prefix, 'bin/silk'), 0o755)
  yield* fs.copy(standardLibrary, join(prefix, 'lib/silk/stdlib'))
  const links = join(directory, 'links')
  yield* fs.makeDirectory(links)
  yield* fs.symlink(join(prefix, 'bin/silk'), join(links, 'silk'))
  const symlinked = yield* invoke(join(links, 'silk'), ['run'], join(directory, 'greeting'), {
    ...process.env,
    SILK_CLANG: clang,
  })
  assert.equal(symlinked.status, 0, symlinked.stderr)
  assert.match(symlinked.stdout, /Hello, world!/)
  const searched = yield* invoke('silk', ['run'], join(directory, 'greeting'), {
    ...process.env,
    PATH: `${links}:${yield* ambientPath}`,
    SILK_CLANG: clang,
  })
  assert.equal(searched.status, 0, searched.stderr)
  // A package manager can install the library itself as a symbolic link, and `--stdlib` can name one.
  const linkedPrefix = join(directory, 'linked-prefix')
  yield* fs.makeDirectory(join(linkedPrefix, 'bin'), { recursive: true })
  yield* fs.makeDirectory(join(linkedPrefix, 'lib/silk'), { recursive: true })
  yield* fs.copyFile(silk, join(linkedPrefix, 'bin/silk'))
  yield* fs.chmod(join(linkedPrefix, 'bin/silk'), 0o755)
  yield* fs.symlink(join(prefix, 'lib/silk/stdlib'), join(linkedPrefix, 'lib/silk/stdlib'))
  const linkedLibrary = yield* invoke(join(linkedPrefix, 'bin/silk'), ['run'], join(directory, 'greeting'), {
    ...process.env,
    SILK_CLANG: clang,
  })
  assert.equal(linkedLibrary.status, 0, linkedLibrary.stderr)
  const linkedArgument = yield* invoke(
    silk,
    ['check', '--stdlib', join(linkedPrefix, 'lib/silk/stdlib')],
    join(directory, 'greeting'),
  )
  assert.equal(linkedArgument.status, 0, linkedArgument.stderr)
  // Without an installation beside it, the compiler still needs `--stdlib`.
  yield* fs.makeDirectory(join(directory, 'bare/bin'), { recursive: true })
  yield* fs.copyFile(silk, join(directory, 'bare/bin/silk'))
  yield* fs.chmod(join(directory, 'bare/bin/silk'), 0o755)
  const uninstalled = yield* invoke(
    join(directory, 'bare/bin/silk'),
    ['run'],
    join(directory, 'greeting'),
    { ...process.env, SILK_CLANG: sentinel },
  )
  assert.notEqual(uninstalled.status, 0, 'a compiler without an installation needs --stdlib')
  assert.equal(yield* fs.exists(marker), false)
  // `check` analyzes every planned target without producing an artifact, a foreign one too, and
  // reports rejections of unreached declarations as `silk check` does.
  const checked = yield* invoke(
    silk,
    ['check', '--target', 'host', '--target', foreign, '--stdlib', standardLibrary],
    join(directory, 'greeting'),
    { ...process.env, SILK_CLANG: sentinel },
  )
  assert.equal(checked.status, 0, checked.stderr)
  // Each target reports its progress on standard error, as plain lines when that is not a terminal;
  // standard output stays empty.
  assert.equal(checked.stdout, '')
  assert.match(checked.stderr, new RegExp(`^Checking greeting \\(${hostTarget}\\)\n`))
  assert.match(checked.stderr, new RegExp(`^Checking greeting \\(${foreign}\\)\n`, 'm'))
  // The two targets, and first the package's tasks program, which `silk init` writes.
  assert.equal(checked.stderr.match(/^Finished greeting in /gm)?.length, 3, checked.stderr)
  assert.doesNotMatch(checked.stderr, /\x1b/)
  assert.equal(yield* fs.exists(marker), false, 'check must not invoke Clang')
  yield* fs.makeDirectory(join(directory, 'rejected/src'), { recursive: true })
  yield* fs.writeFileString(
    join(directory, 'rejected/silk.toml'),
    '[package]\nname = "rejected"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n',
  )
  yield* fs.writeFileString(
    join(directory, 'rejected/src/main.silk'),
    'pub fn main() -> i32 {\n  return 0\n}\n\nfn unused() -> i32 {\n  let x: i32 = true\n  return x\n}\n',
  )
  const rejected = yield* invoke(
    silk,
    ['check', '--stdlib', standardLibrary],
    join(directory, 'rejected'),
  )
  assert.equal(rejected.status, 1, rejected.stderr)
  // The progress report heads standard error, so the target heading starts a later line.
  assert.match(rejected.stderr, new RegExp(`^\\[${hostTarget}\\]\n`, 'm'))
  // A human diagnostic names its file from the package directory.
  assert.match(rejected.stderr, /^src\/main\.silk:6:16: error\[SEM0037\]/m)
  assert.match(rejected.stderr, /^Failed rejected in /m)
  assert.equal(rejected.stdout, '')
  // `build` heads its diagnostics with the target as `check` and `run` do, also for an import of
  // a module that does not exist.
  yield* fs.makeDirectory(join(directory, 'unknown/src'), { recursive: true })
  yield* fs.writeFileString(
    join(directory, 'unknown/silk.toml'),
    '[package]\nname = "unknown"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n',
  )
  yield* fs.writeFileString(
    join(directory, 'unknown/src/main.silk'),
    'import nowhere.thing\n\npub fn main() -> i32 {\n  return 0\n}\n',
  )
  const unknownModule = yield* invoke(
    silk,
    ['build', '--stdlib', standardLibrary],
    join(directory, 'unknown'),
  )
  assert.equal(unknownModule.status, 1, unknownModule.stderr)
  assert.match(
    unknownModule.stderr,
    new RegExp(`^\\[${hostTarget}\\]\nsrc/main\\.silk:1:8: error\\[MOD0001\\]`, 'm'),
  )
  assert.match(unknownModule.stderr, /^Failed unknown in /m)
  // Module paths match file names exactly, also where the filesystem ignores case; an import that
  // differs from a file only in letter case names the file's spelling.
  yield* fs.makeDirectory(join(directory, 'casing/src/util'), { recursive: true })
  yield* fs.writeFileString(
    join(directory, 'casing/silk.toml'),
    '[package]\nname = "casing"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n',
  )
  yield* fs.writeFileString(join(directory, 'casing/src/util/Math.silk'), 'pub fn twice(value: i32) -> i32 {\n  return value * 2\n}\n')
  yield* fs.writeFileString(
    join(directory, 'casing/src/main.silk'),
    'import util.math { twice }\n\npub fn main() -> i32 {\n  return twice(0)\n}\n',
  )
  const casing = yield* invoke(silk, ['check', '--stdlib', standardLibrary], join(directory, 'casing'))
  assert.equal(casing.status, 1, casing.stderr)
  assert.match(
    casing.stderr,
    /^src\/main\.silk:1:8: error\[MOD0001\] Unknown module util\.math\n  note: did you mean `util\.Math`\? Module paths match file names exactly, including letter case$/m,
  )
  // Unused bindings are warnings, and a warning fails `check` and `build` unless `--ignore-warnings`
  // allows it. Each command runs at least twice, so a warm run reports the warnings of a module it
  // does not parse again, and a build that reuses an allowed build's artifact fails for its
  // warnings again. An interface import that only method syntax uses is not reported.
  yield* fs.makeDirectory(join(directory, 'unused/src'), { recursive: true })
  yield* fs.writeFileString(
    join(directory, 'unused/silk.toml'),
    '[package]\nname = "unused"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n',
  )
  yield* fs.writeFileString(
    join(directory, 'unused/src/main.silk'),
    'import helper { value }\nimport shape { Area, Square }\n\npub fn main() -> i32 {\n  let idle = 1\n  let _kept = 2\n  let square = Square {side: 0}\n  return value() + square.area()\n}\n',
  )
  yield* fs.writeFileString(
    join(directory, 'unused/src/helper.silk'),
    'import silk.num.usize\n\npub fn value() -> i32 {\n  let spare = 1\n  return 0\n}\n',
  )
  yield* fs.writeFileString(
    join(directory, 'unused/src/shape.silk'),
    'pub interface Area {\n  fn area(self: &Self) -> i32\n}\n\npub struct Square {\n  pub side: i32,\n}\n\nimpl Area for Square {\n  fn area(self: &Self) -> i32 {\n    return self.side * self.side\n  }\n}\n',
  )
  const unusedRuns: ReadonlyArray<readonly [string, boolean]> = [
    ['check', false], ['check', false], ['check', true],
    ['build', true], ['build', false], ['build', false], ['build', true],
  ]
  for (const [command, ignored] of unusedRuns) {
    const unused = yield* invoke(silk, [
      command, '--stdlib', standardLibrary,
      ...(command === 'build' ? ['--clang', clang] : []),
      ...(ignored ? ['--ignore-warnings'] : []),
    ], join(directory, 'unused'))
    assert.equal(unused.status, ignored ? 0 : 1, unused.stderr)
    assert.match(unused.stderr, /^src\/main\.silk:5:7: warning\[SEM0255\] `idle` is never used/m)
    assert.match(unused.stderr, /^src\/helper\.silk:4:7: warning\[SEM0255\] `spare` is never used/m)
    assert.match(unused.stderr, /^src\/helper\.silk:1:17: warning\[MOD0007\] Import `usize` is never used/m)
    assert.doesNotMatch(unused.stderr, /_kept|`Area`/)
    if (ignored) assert.doesNotMatch(unused.stderr, /--ignore-warnings/)
    else assert.match(unused.stderr, /^silk: warnings fail this command; fix them, or pass --ignore-warnings to allow them$/m)
  }
  // A path dependency is the author's own code, so its warnings are reported and fail the
  // dependent's check and build too (#3149).
  yield* fs.makeDirectory(join(directory, 'unuseddep/src'), { recursive: true })
  yield* fs.makeDirectory(join(directory, 'unusedapp/src'), { recursive: true })
  yield* fs.writeFileString(
    join(directory, 'unuseddep/silk.toml'),
    '[package]\nname = "unuseddep"\nversion = "0.1.0"\nexports = ["lib"]\nsilk-version = "0.0.0"\n',
  )
  yield* fs.writeFileString(join(directory, 'unuseddep/src/lib.silk'), 'import silk.num.u64\n\npub fn value() -> i32 {\n  return 0\n}\n')
  yield* fs.writeFileString(
    join(directory, 'unusedapp/silk.toml'),
    '[package]\nname = "unusedapp"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n\n[dependencies]\nunuseddep = { path = "../unuseddep" }\n',
  )
  yield* fs.writeFileString(join(directory, 'unusedapp/src/main.silk'), 'import unuseddep.lib\n\npub fn main() -> i32 {\n  return lib.value()\n}\n')
  for (const command of ['check', 'build']) {
    const dependent = yield* invoke(silk, [
      command, '--stdlib', standardLibrary, ...(command === 'build' ? ['--clang', clang] : []),
    ], join(directory, 'unusedapp'))
    assert.equal(dependent.status, 1, dependent.stderr)
    assert.match(dependent.stderr, /unuseddep\/src\/lib\.silk:1:17: warning\[MOD0007\] Import `u64` is never used/m)
  }
  // A package that cannot be loaded ends its load row as failed and still names itself on its
  // final line.
  yield* fs.makeDirectory(join(directory, 'unexported/src'), { recursive: true })
  yield* fs.writeFileString(
    join(directory, 'unexported/silk.toml'),
    '[package]\nname = "unexported"\nversion = "0.1.0"\nexports = ["nope"]\nsilk-version = "0.0.0"\n',
  )
  yield* fs.writeFileString(
    join(directory, 'unexported/src/main.silk'),
    'pub fn main() -> i32 {\n  return 0\n}\n',
  )
  const unexported = yield* invoke(
    silk,
    ['check', '--stdlib', standardLibrary],
    join(directory, 'unexported'),
  )
  assert.equal(unexported.status, 2, unexported.stderr)
  assert.match(
    unexported.stderr,
    /^Checking unexported \([^\n]*\)\n  load      failed: 1 error +[0-9.ms ]+s\nInvalid Silk project manifest [^\n]*unexported\/silk\.toml:4: [^\n]+\nFailed unexported in /,
  )
  const json = yield* invoke(
    silk,
    ['check', '--json', '--stdlib', standardLibrary],
    join(directory, 'rejected'),
  )
  assert.equal(json.status, 1, json.stderr)
  const reported = json.stderr
    .split('\n')
    .filter((line) => line.startsWith('{'))
    .map(
      (line) =>
        JSON.parse(line) as {
          code: string
          path: string
          line: number
          column: number
          target: string
        },
    )
  assert.ok(
    reported.some(
      (entry) =>
        entry.code === 'SEM0037' &&
        entry.path.endsWith('/rejected/src/main.silk') &&
        entry.line === 6 &&
        entry.column === 16,
    ),
    json.stderr,
  )
  // The synchronous runtime starts only an i32 Effect requiring HostInput: check reports another
  // `main` at the entry (SEM0225), as build does, rather than inside the runtime source.
  yield* fs.makeDirectory(join(directory, 'synchronous/src'), { recursive: true })
  yield* fs.writeFileString(
    join(directory, 'synchronous/silk.toml'),
    '[package]\nname = "synchronous"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n\n[unstable]\ncomposition = { runtimes = [{ name = "synchronous", module = "silk/platform/native/start_sync" }], defaults = ["synchronous"] }\n',
  )
  yield* fs.writeFileString(
    join(directory, 'synchronous/src/main.silk'),
    'pub fn main() -> i32 {\n  return 7\n}\n',
  )
  for (const command of ['check', 'build']) {
    const refused = yield* invoke(
      silk,
      [command, '--stdlib', standardLibrary],
      join(directory, 'synchronous'),
    )
    assert.equal(refused.status, 1, refused.stderr)
    assert.match(
      refused.stderr,
      /^src\/main\.silk:1:8: error\[SEM0225\] Entry point `main` has a result or requirement the selected runtime `silk\/platform\/native\/start_sync` cannot start/m,
    )
    assert.doesNotMatch(refused.stderr, /platform\/native\/start_sync\.silk:/)
  }
  // A `main` that returns a borrow such as `string` gets the entry point error once, not the
  // `'static` hint that only leads to it.
  yield* fs.makeDirectory(join(directory, 'textmain/src'), { recursive: true })
  yield* fs.writeFileString(
    join(directory, 'textmain/silk.toml'),
    '[package]\nname = "textmain"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n',
  )
  yield* fs.writeFileString(join(directory, 'textmain/src/main.silk'), 'pub fn main() -> string {\n  return "x"\n}\n')
  for (const command of ['check', 'build']) {
    const refused = yield* invoke(silk, [command, '--stdlib', standardLibrary], join(directory, 'textmain'))
    assert.equal(refused.status, 1, refused.stderr)
    assert.equal(refused.stderr.match(/error\[SEM0225\] Entry point `main` has a result the selected runtime cannot start/g)?.length, 1, refused.stderr)
    assert.doesNotMatch(refused.stderr, /SEM0210/)
  }
  // Errors new users meet in the book's later chapters name their subject and the fix, and a
  // `var` binding adds no unknown-value error at each later use.
  const fiberRoot = (body: string) =>
    'import silk.core.effect { Effect }\nimport silk.concurrency.fiber { Fiber }\nimport silk.io.writer { Writer, WriterError }\nimport silk.system.monotonic_clock { MonotonicClock }\nimport silk.mem.allocator { OutOfMemoryError }\nimport silk.concurrency.scheduler { Scheduler, TaskIdExhaustedError }\nimport silk.text.string { String }\n\n' +
    `effect fn root<'text>(title: string<'text>) -> () ! OutOfMemoryError | TaskIdExhaustedError ? &mut Scheduler | &mut MonotonicClock {\n  ${body}\n  drop fiber\n}\n\npub fn main() -> i32 {\n  return 0\n}\n`
  // A method call that borrows its receiver names the receiver, not the method.
  const boardRoot = (body: string) =>
    'struct Board {\n  pub items: [i32; 2],\n  pub count: usize,\n}\n\nimpl Board {\n  fn add(self: &mut Self, value: i32) -> usize {\n    self.items[0] = value\n    return self.count\n  }\n\n  fn first(self: &Self) -> &i32 {\n    return &self.items[0]\n  }\n}\n\n' +
    `pub fn main() -> i32 {\n  ${body}\n  return 0\n}\n`
  const testRoot = (body: string) =>
    `import silk.testing.testing { AssertionError, Testing }\n\n${body}\npub fn main() -> i32 {\n  return 0\n}\n`
  const subjects: Array<{ name: string; files: Record<string, string>; pattern: RegExp; errors?: number }> = [
    {
      name: 'fiberwriter',
      files: {
        'main.silk': fiberRoot('let fiber = run Fiber<(), WriterError>.forkChild(shout())') +
          'effect fn shout() -> () ! WriterError ? &mut Writer { run Writer.writeString("reminder!\\n") }\n',
      },
      pattern: /error\[SEM0076\] The Effect passed here also requires &mut Writer, but the expected Effect may only require &mut Scheduler \| &mut MonotonicClock/,
    },
    {
      name: 'fiberborrow',
      files: {
        'main.silk': fiberRoot('let fiber = run Fiber<usize, never>.forkChild(measure(title))') +
          'effect fn measure(title: string) -> usize ? &mut Scheduler | &mut MonotonicClock { return String.byteLength(title) }\n',
      },
      pattern: /error\[SEM0212\] This value must live for `'static`, but it borrows something/,
    },
    {
      name: 'localborrow',
      files: {
        'main.silk': "fn first<'a>(value: u8) -> &'a [u8] {\n  return &[value]\n}\n\npub fn main() -> i32 {\n  let _one = first(1)\n  return 0\n}\n",
      },
      pattern: /error\[SEM0212\] This borrows a value that lives only inside this function, but the borrow must stay valid after the function returns/,
    },
    {
      name: 'arrayprovider',
      files: {
        'main.silk': 'interface Shown {}\nimpl Shown for [u8; 4] {}\n\npub fn main() -> i32 {\n  return 0\n}\n',
      },
      pattern: /error\[SEM0083\] Invalid conformance: `\[u8; 4\]` cannot be the type an impl is for; that type is a declared struct, tuple, enum or union, a scalar, `string`, or a slice such as `&\[T\]`; declare a tuple or struct that holds the array/,
    },
    {
      name: 'privatefn',
      files: {
        'geo/shapes.silk': 'fn secret() -> i32 { return 0 }\n',
        'main.silk': 'import geo.shapes { secret }\n\npub fn main() -> i32 {\n  return secret()\n}\n',
      },
      pattern: /error\[SEM0015\] `secret` is private to geo\.shapes; mark it `pub`/,
    },
    {
      name: 'twobindings',
      files: {
        'geo/shapes.silk': 'pub fn shapes() -> i32 { return 0 }\n',
        'main.silk': 'import geo.shapes\nimport geo.shapes { shapes }\n\npub fn main() -> i32 {\n  return shapes()\n}\n',
      },
      pattern: /error\[SEM0016\] Multiple bindings claim shapes; rename one with `as`/,
    },
    {
      name: 'privatefield',
      files: {
        'geo/shapes.silk': 'pub struct P { x: i32, }\n\npub fn make() -> P { return P { x: 1 } }\n',
        'main.silk': 'import geo.shapes { make }\n\npub fn main() -> i32 {\n  let p = make()\n  return p.x\n}\n',
      },
      pattern: /error\[SEM0028\] Field `x` of geo\.shapes\.P is private; mark it `pub x`/,
    },
    {
      name: 'copybound',
      files: { 'main.silk': 'fn dup<C: Copy>(c: C) -> C {\n  return c\n}\n\npub fn main() -> i32 {\n  return dup(0)\n}\n' },
      pattern: /error\[SEM0001\] Unknown type Copy; is `import silk\.core\.ownership \{ Copy \}` missing\?/,
    },
    {
      name: 'moduletypo',
      files: {
        'geo/shapes.silk': 'pub fn f() -> i32 { return 0 }\n',
        'main.silk': 'import geo.shape { f }\n\npub fn main() -> i32 {\n  return f()\n}\n',
      },
      pattern: /error\[MOD0001\] Unknown module geo\.shape\n  note: did you mean `geo\.shapes`\?\n/,
    },
    {
      name: 'varbinding',
      files: { 'main.silk': 'pub fn main() -> i32 {\n  var x = 0\n  x = x + 1\n  return x\n}\n' },
      pattern: /error\[PAR0010\] `var` is not a Silk keyword; declare a binding you reassign with `let mut`/,
    },
    {
      name: 'receivermut',
      files: { 'main.silk': boardRoot('let board = Board { items: [0, 0], count: 0 }\n  drop board.add(1)') },
      pattern: /error\[SEM0057\] `board` is not mutable; declare it with `mut`, as in `let mut board`/,
    },
    {
      name: 'receiverloan',
      files: {
        'main.silk': boardRoot('let mut board = Board { items: [0, 0], count: 0 }\n  let first = &board.items[0]\n  drop board.add(1)\n  let read = first.*'),
      },
      pattern: /error\[OWN0010\] A mutable borrow of `board` conflicts with an earlier shared borrow of it/,
    },
    {
      name: 'receiverreferent',
      files: {
        'main.silk': boardRoot('let board = Board { items: [0, 0], count: 0 }\n  let first = board.first()\n  drop board\n  let read = first.*'),
      },
      pattern: /error\[OWN0019\] `first` is used after `board`, which it borrows, ended or was replaced/,
      errors: 2,
    },
    // A module that moved into a directory is suggested by name, and modules are spelled dotted.
    {
      name: 'movedmodule',
      files: {
        'geo/helper.silk': 'pub fn twice(value: i32) -> i32 { return value * 2 }\n',
        'main.silk': 'import helper { twice }\n\npub fn main() -> i32 {\n  return twice(1)\n}\n',
      },
      pattern: /error\[MOD0001\] Unknown module helper\n  note: did you mean `geo\.helper`\?\n/,
    },
    {
      name: 'missingmember',
      files: {
        'geo/helper.silk': 'pub fn double(value: i32) -> i32 { return value * 2 }\n',
        'main.silk': 'import geo.helper { twice }\n\npub fn main() -> i32 {\n  return twice(1)\n}\n',
      },
      pattern: /error\[SEM0014\] Module geo\.helper has no member twice/,
    },
    // A struct without a C layout is refused at the extern declaration, told how to declare one.
    {
      name: 'cplainstruct',
      files: {
        'main.silk': 'struct Point { x: f64, y: f64 }\n\nunsafe extern "C" fn lonely(p: Point) -> i32\n\npub fn main() -> i32 {\n  return 0\n}\n',
      },
      pattern: /main\.silk:3:32: error\[SEM0187\] main\.Point has no C layout; declare it `extern "C" struct` to pass it to C by value/,
    },
    {
      name: 'cstringlane',
      files: { 'main.silk': 'unsafe extern "C" fn puts(text: string) -> i32\n\npub fn main() -> i32 {\n  return 0\n}\n' },
      pattern: /error\[SEM0187\] string is not admitted by the C ABI/,
    },
    {
      name: 'cfieldtype',
      files: { 'main.silk': 'extern "C" struct Flag { ok: bool }\n\npub fn main() -> i32 {\n  return 0\n}\n' },
      pattern: /error\[SEM0206\] Field ok of C-layout record main\.Flag has unsupported type bool/,
    },
    // SEM0010 names every receiver: a tuple, a type declared inside `static if`, and a dotted
    // standard-library path.
    {
      name: 'tuplemethod',
      files: { 'main.silk': 'pub fn main() -> i32 {\n  let t = (1, 2)\n  drop t.frob()\n  return 0\n}\n' },
      pattern: /error\[SEM0010\] \(i32, i32\) has no method `frob`/,
    },
    {
      name: 'loggermethod',
      files: {
        'main.silk': 'import silk.io.logger_native { StdoutLogger }\n\npub fn main() -> i32 {\n  let l = StdoutLogger.make()\n  drop l.info("x")\n  return 0\n}\n',
      },
      pattern: /error\[SEM0010\] silk\.io\.logger_native\.StdoutLogger has no method `info`/,
    },
    {
      name: 'optionmethod',
      files: {
        'main.silk': 'import silk.core.option { Option }\n\npub fn main() -> i32 {\n  let o = Option<i32>.some(1)\n  drop o.frob()\n  return 0\n}\n',
      },
      pattern: /error\[SEM0010\] silk\.core\.option\.Option<i32> has no method `frob`/,
    },
    // `==` on two values whose type implements Equal is told to compare shared borrows.
    {
      name: 'borrowedequal',
      files: {
        'main.silk': 'import silk.core.equal { Equal }\n\nstruct Id { value: i32, }\n\nfn same(left: &Id, right: &Id) -> bool { return left.value == right.value }\n\nimpl Equal for Id { equals: same }\n\npub fn main() -> i32 {\n  let a = Id { value: 1 }\n  let b = Id { value: 1 }\n  if a == b { return 1 }\n  return 0\n}\n',
      },
      pattern: /error\[SEM0135\] Operator == does not accept \(main\.Id, main\.Id\); compare shared borrows, as in `&a == &b`/,
    },
    {
      name: 'plainequal',
      files: {
        'main.silk': 'struct Plain { value: i32, }\n\npub fn main() -> i32 {\n  let a = Plain { value: 1 }\n  let b = Plain { value: 1 }\n  if a == b { return 1 }\n  return 0\n}\n',
      },
      pattern: /error\[SEM0135\] Operator == does not accept \(main\.Plain, main\.Plain\)\n/,
    },
    // A name a module only imports is told where it is declared, not to be marked `pub`.
    {
      name: 'reimportstd',
      files: { 'main.silk': 'import silk.num.i64 { ParseError }\n\npub fn main() -> i32 {\n  return 0\n}\n' },
      pattern: /error\[SEM0015\] `ParseError` is not declared in silk\.num\.i64, which only imports it; import it from silk\.text\.format/,
    },
    {
      name: 'reimportlocal',
      files: {
        'base.silk': 'pub struct Err { pub code: i32, }\n',
        'mid.silk': 'import base { Err }\n\npub fn code(value: &Err) -> i32 { return value.code }\n',
        'main.silk': 'import mid { Err }\n\npub fn main() -> i32 {\n  return 0\n}\n',
      },
      pattern: /error\[SEM0015\] `Err` is not declared in mid, which only imports it; import it from base/,
    },
    {
      name: 'privatemember',
      files: {
        'mid.silk': 'fn hidden() -> i32 { return 1 }\n\npub fn shown() -> i32 { return hidden() }\n',
        'main.silk': 'import mid { hidden }\n\npub fn main() -> i32 {\n  return 0\n}\n',
      },
      pattern: /error\[SEM0015\] `hidden` is private to mid; mark it `pub` there to use it here/,
    },
    // A template value with Debug but not Display is pointed at `{value:?}`.
    {
      name: 'displaydebug',
      files: {
        'main.silk': 'import silk.core.effect { Effect }\nimport silk.core.option { Option }\n\npub effect fn main() -> () {\n  let o = Option<i32>.some(3)\n  run Effect.log("v {o}", &.{ o: move o })\n}\n',
      },
      pattern: /no implementation of `silk\.text\.format\.Display` exists for `silk\.core\.option\.Option<i32>`; it implements `silk\.text\.format\.Debug`, so a template prints it with `\{value:\?\}`/,
    },
    {
      name: 'displaynodebug',
      files: {
        'main.silk': 'import silk.core.effect { Effect }\n\nstruct Plain { value: i32, }\n\npub effect fn main() -> () {\n  let p = Plain { value: 1 }\n  run Effect.log("v {p}", &.{ p: move p })\n}\n',
      },
      pattern: /no implementation of `silk\.text\.format\.Display` exists for `main\.Plain`\n/,
    },
    // Operands read through a reference print with their lifetime elided.
    {
      name: 'fieldoperator',
      files: { 'main.silk': "struct W<'t> { text: string<'t>, }\n\nfn f(l: &W<'_>, r: &W<'_>) -> bool { return l.text < r.text }\n\npub fn main() -> i32 {\n  return 0\n}\n" },
      pattern: /error\[SEM0135\] Operator < does not accept \(string, string\)/,
    },
    // The arm blocks of a match used as a statement yield nothing.
    {
      name: 'blockarmvalue',
      files: { 'main.silk': 'pub fn main() -> i32 {\n  let n = 1\n  match n {\n    1 => {\n      0\n    }\n    _ => ()\n  }\n  return 0\n}\n' },
      pattern: /main\.silk:5:7: error\[SEM0087\] This match is a statement, so the last value of its arm block is ignored; use the match as a value, as in `let x = match \.\.\.`, or `drop` this value/,
    },
    // An `if` used as a value needs a final `else`.
    {
      name: 'ifwithoutelse',
      files: { 'main.silk': 'pub fn main() -> i32 {\n  let n = 1\n  let v = if n > 0 { 1 }\n  return v\n}\n' },
      pattern: /main\.silk:3:11: error\[PAR0009\] An `if` used as a value needs a final `else` branch, so that every path produces a value; add `else \{ \.\.\. \}`, or write the `if` as a statement/,
    },
    // `if` branches that cannot join are named as branches, not match arms.
    {
      name: 'ifbranchjoin',
      files: { 'main.silk': 'pub fn main() -> i32 {\n  let n = 1\n  let t = if n > 0 { let a = 3 } else { 4 }\n  return 0\n}\n' },
      pattern: /main\.silk:3:11: error\[SEM0049\] The branches of this `if` have no common result type; a branch whose block ends in a statement, such as `let`, produces `\(\)`/,
    },
    // A value left at the end of a statement `if` branch says the `if` is a statement.
    {
      name: 'ifstatementvalue',
      files: { 'main.silk': 'pub fn main() -> i32 {\n  let n = 1\n  if n > 0 { 3 } else { 4 }\n  return 0\n}\n' },
      pattern: /main\.silk:3:14: error\[SEM0087\] This `if` is a statement, so the last value of its branch block is ignored; with a final `else`, use the `if` as a value, as in `let x = if \.\.\.`, or `drop` this value/,
    },
    {
      name: 'blockarmearly',
      files: { 'main.silk': 'pub fn main() -> i32 {\n  let n = 1\n  match n {\n    1 => {\n      0\n      return 1\n    }\n    _ => ()\n  }\n  return 0\n}\n' },
      pattern: /error\[SEM0087\] Expression statement produces i32, but only \(\) or never may be ignored/,
    },
    // A private field the declaring module reads through a public function points at that function.
    {
      name: 'fieldaccessor',
      files: {
        'main.silk': 'import reading { Reading }\n\nfn f(now: &Reading) -> i64 { return now.seconds }\n\npub fn main() -> i32 {\n  return 0\n}\n',
        'reading.silk': 'pub struct Reading { seconds: i64, }\n\npub struct Clock {}\n\nimpl Clock {\n  pub fn seconds(self: &Reading) -> i64 { return self.seconds }\n}\n',
      },
      pattern: /error\[SEM0028\] Field `seconds` of reading\.Reading is private; read it with `Clock\.seconds\(&value\)` instead/,
    },
    // A provision that matches nothing names the provider, the service and what the Effect requires.
    {
      name: 'providerselector',
      files: { 'main.silk': 'import silk.core.effect { Effect }\n\nservice Doorbell {\n  effect fn ring() -> () ? &mut Doorbell\n}\n\nstruct Counting { rung: i32, }\n\nimpl Doorbell for Counting {\n  effect fn ring(self: &mut Self) -> () {\n    self.rung = self.rung + 1\n  }\n}\n\neffect fn visit() -> () ? &mut Doorbell {\n  run Doorbell.ring()\n}\n\nimport silk.system.system_clock { SystemClock }\n\npub effect fn main() -> i32 {\n  let mut bell = Counting { rung: 0 }\n  run visit() |> Effect.provideMut<SystemClock>(&mut bell)\n  return bell.rung\n}\n' },
      pattern: /error\[SEM0123\] The Effect does not require silk\.system\.system_clock\.SystemClock; it requires &mut main\.Doorbell/,
    },
    {
      name: 'providerunimplemented',
      files: { 'main.silk': 'import silk.core.effect { Effect }\n\nservice Doorbell {\n  effect fn ring() -> () ? &mut Doorbell\n}\n\nstruct Counting { rung: i32, }\n\nimpl Doorbell for Counting {\n  effect fn ring(self: &mut Self) -> () {\n    self.rung = self.rung + 1\n  }\n}\n\neffect fn visit() -> () ? &mut Doorbell {\n  run Doorbell.ring()\n}\n\npub effect fn main() -> i32 {\n  let mut plain = 3\n  run visit() |> Effect.provideMut<Doorbell>(&mut plain)\n  return plain\n}\n' },
      pattern: /error\[SEM0123\] i32 does not implement main\.Doorbell, so it cannot provide it/,
    },
    {
      name: 'providernone',
      files: { 'main.silk': 'import silk.core.effect { Effect }\n\nservice Doorbell {\n  effect fn ring() -> () ? &mut Doorbell\n}\n\nstruct Counting { rung: i32, }\n\nimpl Doorbell for Counting {\n  effect fn ring(self: &mut Self) -> () {\n    self.rung = self.rung + 1\n  }\n}\n\neffect fn visit() -> () ? &mut Doorbell {\n  run Doorbell.ring()\n}\n\npub effect fn main() -> i32 {\n  let mut plain = 3\n  run visit() |> Effect.provideMut(&mut plain)\n  return plain\n}\n' },
      pattern: /error\[SEM0123\] i32 implements none of the services the Effect requires: &mut main\.Doorbell/,
    },
    // A test cannot declare a requirement row, so SEM0071 there only offers a provider.
    {
      name: 'testrequirement',
      files: { 'main.silk': 'import silk.core.effect { Effect }\n\nservice Doorbell {\n  effect fn ring() -> () ? &mut Doorbell\n}\n\nstruct Counting { rung: i32, }\n\nimpl Doorbell for Counting {\n  effect fn ring(self: &mut Self) -> () {\n    self.rung = self.rung + 1\n  }\n}\n\neffect fn visit() -> () ? &mut Doorbell {\n  run Doorbell.ring()\n}\n\npub fn main() -> i32 {\n  return 0\n}\n\ntest effect fn rings() -> () {\n  run visit()\n}\n' },
      pattern: /error\[SEM0071\] This `run` needs `&mut Doorbell`, which a test cannot declare; provide it with `\|> Effect\.provideMut\(&mut value\)`/,
    },
    // A conformance member returning another type names both types.
    {
      name: 'witnessresult',
      files: { 'main.silk': 'import silk.system.system_clock { SystemClock }\n\nstruct Fixed {}\n\nimpl SystemClock for Fixed {\n  effect fn now(self: &mut Self) -> i64 { return 0 }\n  effect fn getResolution(self: &mut Self) -> u64 { return 1 }\n}\n\npub fn main() -> i32 {\n  return 0\n}\n' },
      pattern: /error\[SEM0083\] Invalid conformance: member `now` does not match the operation of `SystemClock`: it returns `i64`, but the operation returns `silk\.time\.instant\.Instant`/,
    },
    // A plain `test fn` that runs or declares a failure is told to become a `test effect fn`.
    {
      name: 'testrun',
      files: { 'main.silk': testRoot('test fn adds() {\n  run Testing.expect(1 + 1 == 2, "sum")\n}\n') },
      pattern: /error\[SEM0066\] This `run` can fail with `AssertionError<'static>`, but only an effect function can declare failures; write `test effect fn`/,
    },
    {
      name: 'testchannel',
      files: { 'main.silk': testRoot("test fn adds() ! AssertionError<'static> {\n  run Testing.expect(1 + 1 == 2, \"sum\")\n}\n") },
      pattern: /error\[SEM0062\] Only an effect function can declare failures; write `test effect fn` instead of `test fn`/,
    },
    {
      name: 'testshape',
      files: { 'main.silk': testRoot('test fn takes(value: i32) {}\n') },
      pattern: /error\[SEM0218\] Invalid test declaration: a test takes no parameters/,
    },
  ]
  for (const entry of subjects) {
    yield* fs.makeDirectory(join(directory, entry.name, 'src/geo'), { recursive: true })
    yield* fs.writeFileString(
      join(directory, entry.name, 'silk.toml'),
      `[package]\nname = "${entry.name}"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n`,
    )
    for (const [path, text] of Object.entries(entry.files)) {
      yield* fs.writeFileString(join(directory, entry.name, 'src', path), text)
    }
    const refused = yield* invoke(silk, ['check', '--stdlib', standardLibrary], join(directory, entry.name))
    assert.equal(refused.status, 1, refused.stderr)
    assert.match(refused.stderr, entry.pattern)
    assert.equal(refused.stderr.match(/error\[/g)?.length, entry.errors ?? 1, refused.stderr)
  }
  // A workspace member's diagnostics name their files from the workspace root, also when the
  // member is built from its own directory; `--json` keeps the absolute path.
  yield* fs.makeDirectory(join(directory, 'relative/broken/src'), { recursive: true })
  yield* fs.writeFileString(join(directory, 'relative/silk.toml'), '[workspace]\nmembers = ["broken"]\n')
  yield* fs.writeFileString(
    join(directory, 'relative/broken/silk.toml'),
    '[package]\nname = "broken"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n',
  )
  yield* fs.writeFileString(
    join(directory, 'relative/broken/src/main.silk'),
    'pub fn main() -> i32 {\n  let x: i32 = true\n  return x\n}\n',
  )
  for (const working of ['relative', 'relative/broken']) {
    const relative = yield* invoke(silk, ['check', '--stdlib', standardLibrary], join(directory, working))
    assert.equal(relative.status, 1, relative.stderr)
    assert.match(relative.stderr, /^broken\/src\/main\.silk:2:16: error\[SEM0037\]/m)
  }
  const absolute = yield* invoke(
    silk,
    ['check', '--json', '--stdlib', standardLibrary],
    join(directory, 'relative'),
  )
  assert.equal(absolute.status, 1, absolute.stderr)
  assert.match(absolute.stderr, /"path":"\/[^"]*\/relative\/broken\/src\/main\.silk"/)
  // A runtime the package writes itself keeps its own errors: they are not blamed on a valid `main`.
  yield* fs.makeDirectory(join(directory, 'ownruntime/src/support'), { recursive: true })
  yield* fs.writeFileString(
    join(directory, 'ownruntime/silk.toml'),
    '[package]\nname = "ownruntime"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n\n[unstable]\ncomposition = { runtimes = [{ name = "start", module = "support/start" }], defaults = ["start"] }\n',
  )
  yield* fs.writeFileString(
    join(directory, 'ownruntime/src/main.silk'),
    'pub fn main() -> i32 {\n  return 3\n}\n',
  )
  yield* fs.writeFileString(
    join(directory, 'ownruntime/src/support/start.silk'),
    'import Intrinsic.application\n\nfn none<T>() -> i32 { return 0 }\n\nexport "C" fn enter() -> i32 as "main" {\n  let x = none()\n  return application.main() + x\n}\n',
  )
  for (const command of ['check', 'build']) {
    const refused = yield* invoke(
      silk,
      [command, '--stdlib', standardLibrary],
      join(directory, 'ownruntime'),
    )
    assert.equal(refused.status, 1, refused.stderr)
    assert.match(refused.stderr, /SEM0052/)
    assert.doesNotMatch(refused.stderr, /SEM0225/)
  }
  // A library's static `compileError`, selected by a call from a `main` that requires a provider,
  // is reported by check as by build, at the user's call with the library's site as a note.
  yield* fs.makeDirectory(join(directory, 'staticspec/app/src'), { recursive: true })
  yield* fs.makeDirectory(join(directory, 'staticspec/spec'), { recursive: true })
  yield* fs.writeFileString(join(directory, 'staticspec/silk.toml'), '[workspace]\nmembers = ["app", "spec"]\n')
  yield* fs.writeFileString(
    join(directory, 'staticspec/spec/silk.toml'),
    '[package]\nname = "spec"\nversion = "0.1.0"\nsource = "."\nexports = ["sized"]\nsilk-version = "0.0.0"\n',
  )
  yield* fs.writeFileString(
    join(directory, 'staticspec/spec/sized.silk'),
    'pub fn sized(static n: i64) -> i64 {\n  static if n > 3 { compileError("size too big") }\n  return n\n}\n',
  )
  yield* fs.writeFileString(
    join(directory, 'staticspec/app/silk.toml'),
    '[package]\nname = "app"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n\n[dependencies]\nspec = { path = "../spec" }\n',
  )
  yield* fs.writeFileString(
    join(directory, 'staticspec/app/src/main.silk'),
    'import silk.system.host_input { HostInput }\nimport spec.sized { sized }\n\npub effect fn main() -> i32\n  ? &mut HostInput {\n  if sized(5) != 5 { return 1 }\n  return 0\n}\n',
  )
  for (const command of ['check', 'build']) {
    const refused = yield* invoke(
      silk,
      [command, '--stdlib', standardLibrary],
      join(directory, 'staticspec/app'),
    )
    assert.equal(refused.status, 1, refused.stderr)
    assert.match(
      refused.stderr,
      /^app\/src\/main\.silk:6:6: error\[SEM0177\] size too big\n {2}note: spec\/sized\.silk:2:21: related location$/m,
    )
  }
  // Another package's module is named as the importer spells it, and its private field gets no
  // advice to edit that package.
  yield* fs.makeDirectory(join(directory, 'privatedep/app/src'), { recursive: true })
  yield* fs.makeDirectory(join(directory, 'privatedep/core'), { recursive: true })
  yield* fs.writeFileString(join(directory, 'privatedep/silk.toml'), '[workspace]\nmembers = ["app", "core"]\n')
  yield* fs.writeFileString(
    join(directory, 'privatedep/core/silk.toml'),
    '[package]\nname = "core"\nversion = "0.1.0"\nsource = "."\nexports = ["Store"]\nsilk-version = "0.0.0"\n',
  )
  yield* fs.writeFileString(
    join(directory, 'privatedep/core/Store.silk'),
    'pub struct Box { value: i32, }\n\npub fn make() -> Box { return Box { value: 1 } }\n\nfn hidden() -> i32 { return 1 }\n\npub fn shown() -> i32 { return hidden() }\n',
  )
  yield* fs.writeFileString(
    join(directory, 'privatedep/app/silk.toml'),
    '[package]\nname = "app"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n\n[dependencies]\ntaskcore = { path = "../core", package = "core" }\n',
  )
  yield* fs.writeFileString(
    join(directory, 'privatedep/app/src/main.silk'),
    'import taskcore.Store\nimport taskcore.Store { hidden }\n\npub fn main() -> i32 {\n  return Store.make().value\n}\n',
  )
  const privateDependency = yield* invoke(silk, ['check', '--stdlib', standardLibrary], join(directory, 'privatedep/app'))
  assert.equal(privateDependency.status, 1, privateDependency.stderr)
  assert.match(privateDependency.stderr, /error\[SEM0015\] `hidden` is private to taskcore\.Store; mark it `pub` there to use it here/)
  assert.match(privateDependency.stderr, /error\[SEM0028\] Field `value` of [A-Za-z.]*Box is private to the module that declares it\n/)
  // FFI-010: a loaded dependency module's C exports are roots. No Silk code names the function or
  // the static; the application's C unit links against both by symbol.
  yield* fs.makeDirectory(join(directory, 'depexport/core'), { recursive: true })
  yield* fs.makeDirectory(join(directory, 'depexport/app/native'), { recursive: true })
  yield* fs.writeFileString(
    join(directory, 'depexport/core/silk.toml'),
    '[package]\nname = "core"\nversion = "0.1.0"\nsource = "."\nexports = ["probes"]\nsilk-version = "0.0.0"\n',
  )
  yield* fs.writeFileString(
    join(directory, 'depexport/core/probes.silk'),
    'pub export "C" fn silk_test_dependency_probe(value: i32) -> i32 { return value + 1 }\n\nexport "C" static silk_test_dependency_version: i32 = 40\n\npub fn touch() -> i32 {\n  return 0\n}\n',
  )
  yield* fs.writeFileString(
    join(directory, 'depexport/app/silk.toml'),
    '[package]\nname = "app"\nversion = "0.1.0"\nsource = "."\nsilk-version = "0.0.0"\n\n[dependencies]\ncore = { path = "../core" }\n',
  )
  yield* fs.writeFileString(
    join(directory, 'depexport/app/native/caller.c'),
    '#include <stdint.h>\nextern const int32_t silk_test_dependency_version;\nint32_t silk_test_dependency_probe(int32_t);\nint32_t silk_test_call_dependency(void) { return silk_test_dependency_probe(1) + silk_test_dependency_version; }\n',
  )
  yield* fs.writeFileString(
    join(directory, 'depexport/app/main.silk'),
    'import core.probes\n\nunsafe extern "C" fn silk_test_call_dependency() -> i32\n\npub fn main() -> i32 {\n  return probes.touch() + unsafe silk_test_call_dependency()\n}\n',
  )
  const dependencyExportApp = join(directory, 'depexport/app')
  yield* writePlan(dependencyExportApp, '  plan = Plan.compileC(plan, sourcePath("native/caller.c"))')
  const dependencyExportBuilt = yield* invoke(silk, ['build', '--stdlib', standardLibrary], dependencyExportApp, { ...process.env, SILK_CLANG: clang })
  assert.equal(dependencyExportBuilt.status, 0, dependencyExportBuilt.stderr)
  const dependencyExportRan = yield* invoke(join(dependencyExportApp, `build/${hostTarget}/dev/app`), [], dependencyExportApp)
  assert.equal(dependencyExportRan.status, 42, dependencyExportRan.stderr)
  // A library's types are named with their package, an impl outside the modules IMPL-004 allows
  // names the rule, and a refusal of the library's own generic body is reported once, at its site.
  yield* fs.makeDirectory(join(directory, 'libmsg/geo/src'), { recursive: true })
  yield* fs.makeDirectory(join(directory, 'libmsg/app/src'), { recursive: true })
  yield* fs.writeFileString(join(directory, 'libmsg/silk.toml'), '[workspace]\nmembers = ["geo", "app"]\n')
  yield* fs.writeFileString(
    join(directory, 'libmsg/geo/silk.toml'),
    '[package]\nname = "geo"\nversion = "0.1.0"\nexports = ["lib"]\nsilk-version = "0.0.0"\n',
  )
  yield* fs.writeFileString(
    join(directory, 'libmsg/geo/src/lib.silk'),
    'pub interface Shape {\n  fn area(shape: &Self) -> i64\n}\n\npub struct Square {\n  side: i64,\n}\n\npub struct Best<T> {\n  value: T,\n  score: i64,\n}\n\npub fn keep<T>(value: T) -> Best<T> {\n  let best = Best<T> { value: move value, score: 1 }\n  return best\n}\n',
  )
  yield* fs.writeFileString(
    join(directory, 'libmsg/app/silk.toml'),
    '[package]\nname = "app"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n\n[dependencies]\ngeo = { path = "../geo" }\n',
  )
  yield* fs.writeFileString(
    join(directory, 'libmsg/app/src/main.silk'),
    'import geo.lib { Shape, Square, keep }\n\nimpl Shape for i64 {\n  fn area(shape: &Self) -> i64 {\n    return 0\n  }\n}\n\nstruct Circle { radius: i64, }\nstruct Tri { base: i64, }\n\npub fn main() -> i32 {\n  let kept = keep(5)\n  let square = Square { side: 2 }\n  let shapes = [Circle { radius: 1 }, Tri { base: 2 }]\n  return 0\n}\n',
  )
  const libraryCheck = yield* invoke(silk, ['check', '--stdlib', standardLibrary], join(directory, 'libmsg/app'))
  assert.equal(libraryCheck.status, 1, libraryCheck.stderr)
  assert.match(
    libraryCheck.stderr,
    /error\[SEM0083\] Invalid conformance: `geo\.lib\.Shape` is declared in `geo\.lib` and `i64` is a builtin type, so this impl must be in `geo\.lib`\n/,
  )
  assert.match(libraryCheck.stderr, /error\[SEM0021\] Cannot construct geo\.lib\.Square here/)
  assert.match(libraryCheck.stderr, /error\[SEM0030\] This element is main\.Tri, but the array holds main\.Circle\n/)
  assert.equal(libraryCheck.stderr.match(/error\[OWN0003\]/g)?.length, 1, libraryCheck.stderr)
  assert.match(libraryCheck.stderr, /geo\/src\/lib\.silk:16:10: error\[OWN0003\] Moving best requires an explicit move/)
  // An unhandled failure of another package is reported with that package's name.
  yield* fs.writeFileString(
    join(directory, 'libmsg/geo/src/lib.silk'),
    'import silk.text.format { Debug, Format, Formatter }\nimport silk.io.writer { Writer, WriterError }\n\npub struct BadSide {}\n\nimpl Debug for BadSide {\n  effect fn debug(self: &Self, formatter: &mut Formatter) -> () ! WriterError ? &mut Writer {\n    return run Format.debugFields(self, "BadSide", &mut formatter)\n  }\n}\n\npub effect fn side(length: i64) -> i64 ! BadSide {\n  if length < 0 { fail BadSide {} }\n  return length\n}\n',
  )
  yield* fs.writeFileString(
    join(directory, 'libmsg/app/src/main.silk'),
    'import geo.lib { BadSide, side }\n\npub effect fn main() -> i32 ! BadSide {\n  let _length = run side(-1)\n  return 0\n}\n',
  )
  const escaped = yield* invoke(
    silk,
    ['run', '--stdlib', standardLibrary],
    join(directory, 'libmsg/app'),
    { ...process.env, SILK_CLANG: clang },
  )
  assert.equal(escaped.status, 1, escaped.stderr)
  assert.match(escaped.stderr, /^unhandled error: geo\.lib\.BadSide\n {2}at geo\.lib\.side \(/m)
  // Without `exports`, `geo` still checks its own `src/lib.silk`, while `app` cannot import `geo.lib`.
  yield* fs.writeFileString(join(directory, 'libmsg/geo/silk.toml'), '[package]\nname = "geo"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n')
  const kindless = yield* invoke(silk, ['check', '--stdlib', standardLibrary], join(directory, 'libmsg'))
  assert.equal(kindless.status, 1, kindless.stderr)
  assert.doesNotMatch(kindless.stderr, /Skipping geo/)
  assert.match(kindless.stderr, /Checking geo\b/)
  // A member's first check adopts its dependency's semantic cache, and what changed in the
  // dependency since that cache was written is checked again: the stale result is not reused.
  yield* fs.makeDirectory(join(directory, 'adopt/core/src'), { recursive: true })
  yield* fs.makeDirectory(join(directory, 'adopt/app/src'), { recursive: true })
  yield* fs.writeFileString(join(directory, 'adopt/silk.toml'), '[workspace]\nmembers = ["core", "app"]\n')
  yield* fs.writeFileString(
    join(directory, 'adopt/core/silk.toml'),
    '[package]\nname = "adoptcore"\nversion = "0.1.0"\nexports = ["lib"]\nsilk-version = "0.0.0"\n',
  )
  yield* fs.writeFileString(join(directory, 'adopt/core/src/lib.silk'), 'pub fn size() -> i64 {\n  return 2\n}\n')
  yield* fs.writeFileString(
    join(directory, 'adopt/app/silk.toml'),
    '[package]\nname = "adoptapp"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n\n[dependencies]\nadoptcore = { path = "../core" }\n',
  )
  yield* fs.writeFileString(
    join(directory, 'adopt/app/src/main.silk'),
    'import adoptcore.lib { size }\n\npub fn main() -> i32 {\n  let n: i64 = size()\n  return 0\n}\n',
  )
  const coreChecked = yield* invoke(silk, ['check', '--cache-mode', 'workspace', '--stdlib', standardLibrary], join(directory, 'adopt/core'))
  assert.equal(coreChecked.status, 0, coreChecked.stderr)
  assert.ok(yield* fs.exists(join(directory, 'adopt/build/cache/adoptcore')), 'the library check leaves its cache in the workspace output')
  yield* fs.writeFileString(join(directory, 'adopt/core/src/lib.silk'), 'pub fn size() -> bool {\n  return true\n}\n')
  const adoptedCheck = yield* invoke(silk, ['check', '--cache-mode', 'workspace', '--stdlib', standardLibrary], join(directory, 'adopt/app'))
  assert.equal(adoptedCheck.status, 1, adoptedCheck.stderr)
  assert.match(adoptedCheck.stderr, /app\/src\/main\.silk:4:\d+: error\[/)
  // A `mut fn` binding is lent to each call it is passed to, so it stays usable afterwards, and one
  // call cannot be lent it twice. Callable diagnostics name the binding and the fix.
  // Match and pattern mistakes are one diagnostic each, naming the fix or the types involved.
  const patternCases: Array<[string, string, RegExp]> = [
    ["armreturn", "enum Kind { Fruit, Tool, }\n\nstruct Refused { reason: i32, }\n\nunion Event {\n  Retag {index: usize, kind: Kind},\n  Restock {index: usize, amount: i32},\n  Close,\n}\n\nfn handle(event: Event) -> i32 {\n  return match move event {\n    Event.Retag { index, kind: Kind.Fruit } => 1\n    Event.Retag { index, kind } => 2\n    Event.Restock { index, amount } => amount\n    Event.Close => 0\n  }\n}\n\nfn price(kind: Kind) -> i32 {\n  return match kind {\n    Kind.Fruit => 1\n    Kind.Tool => 2\n  }\n}\n\nfn score(outcome: i32 | Refused | bool) -> i32 {\n  return match move outcome {\n    i32 stock => stock\n    Refused { reason } => reason\n    bool closed => 3\n  }\n}\n\nfn count(n: i32) -> i32 {\n  return match n {\n    0 => return 1\n    i32 other => other\n  }\n}\n\npub fn main() -> i32 {\n  return handle(Event.Close) + price(Kind.Fruit) + score(true) + count(0) - 5\n}\n", /error\[PAR0010\] `return` is a statement, so it cannot be a match arm's value; write the arm as a block, as in `=> \{ return 1 \}`\n/],
    ["fieldliteral", "enum Kind { Fruit, Tool, }\n\nstruct Refused { reason: i32, }\n\nunion Event {\n  Retag {index: usize, kind: Kind},\n  Restock {index: usize, amount: i32},\n  Close,\n}\n\nfn handle(event: Event) -> i32 {\n  return match move event {\n    Event.Retag { index, kind: 3 } => 1\n    Event.Retag { index, kind } => 2\n    Event.Restock { index, amount } => amount\n    Event.Close => 0\n  }\n}\n\nfn price(kind: Kind) -> i32 {\n  return match kind {\n    Kind.Fruit => 1\n    Kind.Tool => 2\n  }\n}\n\nfn score(outcome: i32 | Refused | bool) -> i32 {\n  return match move outcome {\n    i32 stock => stock\n    Refused { reason } => reason\n    bool closed => 3\n  }\n}\n\nfn count(n: i32) -> i32 {\n  return match n {\n    0 => {\n      return 1\n    }\n    i32 other => other\n  }\n}\n\npub fn main() -> i32 {\n  return handle(Event.Close) + price(Kind.Fruit) + score(true) + count(0) - 5\n}\n", /error\[PAR0010\] A field pattern cannot match a literal; bind the field and compare it in a guard/],
    ["armcomma", "enum Kind { Fruit, Tool, }\n\nstruct Refused { reason: i32, }\n\nunion Event {\n  Retag {index: usize, kind: Kind},\n  Restock {index: usize, amount: i32},\n  Close,\n}\n\nfn handle(event: Event) -> i32 {\n  return match move event {\n    Event.Retag { index, kind: Kind.Fruit } => 1\n    Event.Retag { index, kind } => 2\n    Event.Restock { index, amount } => amount\n    Event.Close => 0\n  }\n}\n\nfn price(kind: Kind) -> i32 {\n  return match kind {\n    Kind.Fruit => 1,\n    Kind.Tool => 2\n  }\n}\n\nfn score(outcome: i32 | Refused | bool) -> i32 {\n  return match move outcome {\n    i32 stock => stock\n    Refused { reason } => reason\n    bool closed => 3\n  }\n}\n\nfn count(n: i32) -> i32 {\n  return match n {\n    0 => {\n      return 1\n    }\n    i32 other => other\n  }\n}\n\npub fn main() -> i32 {\n  return handle(Event.Close) + price(Kind.Fruit) + score(true) + count(0) - 5\n}\n", /error\[PAR0010\] Match arms are not separated by commas; remove the `,`\n/],
    ["barepattern", "enum Kind { Fruit, Tool, }\n\nstruct Refused { reason: i32, }\n\nunion Event {\n  Retag {index: usize, kind: Kind},\n  Restock {index: usize, amount: i32},\n  Close,\n}\n\nfn handle(event: Event) -> i32 {\n  return match move event {\n    Event.Retag { index, kind: Kind.Fruit } => 1\n    Event.Retag { index, kind } => 2\n    Event.Restock { index, amount } => amount\n    Event.Close => 0\n  }\n}\n\nfn price(kind: Kind) -> i32 {\n  return match kind {\n    Kind.Fruit => 1\n    Kind.Tool => 2\n  }\n}\n\nfn score(outcome: i32 | Refused | bool) -> i32 {\n  return match move outcome {\n    i32 stock => stock\n    Refused { reason } => reason\n    bool closed => 3\n  }\n}\n\nfn count(n: i32) -> i32 {\n  return match n {\n    0 => {\n      return 1\n    }\n    other => other\n  }\n}\n\npub fn main() -> i32 {\n  return handle(Event.Close) + price(Kind.Fruit) + score(true) + count(0) - 5\n}\n", /error\[PAR0010\] A pattern that takes the whole value names its type, as in `i32 value`, or is `_`\n/],
    ["missingfield", "enum Kind { Fruit, Tool, }\n\nstruct Refused { reason: i32, }\n\nunion Event {\n  Retag {index: usize, kind: Kind},\n  Restock {index: usize, amount: i32},\n  Close,\n}\n\nfn handle(event: Event) -> i32 {\n  return match move event {\n    Event.Retag { index, kind: Kind.Fruit } => 1\n    Event.Retag { index, kind } => 2\n    Event.Restock { index } => 4\n    Event.Close => 0\n  }\n}\n\nfn price(kind: Kind) -> i32 {\n  return match kind {\n    Kind.Fruit => 1\n    Kind.Tool => 2\n  }\n}\n\nfn score(outcome: i32 | Refused | bool) -> i32 {\n  return match move outcome {\n    i32 stock => stock\n    Refused { reason } => reason\n    bool closed => 3\n  }\n}\n\nfn count(n: i32) -> i32 {\n  return match n {\n    0 => {\n      return 1\n    }\n    i32 other => other\n  }\n}\n\npub fn main() -> i32 {\n  return handle(Event.Close) + price(Kind.Fruit) + score(true) + count(0) - 5\n}\n", /error\[SEM0046\] This pattern leaves out field `amount`; name it, or end the fields with `\.\.` to skip the rest\n/],
    ["notmember", "enum Kind { Fruit, Tool, }\n\nstruct Refused { reason: i32, }\n\nunion Event {\n  Retag {index: usize, kind: Kind},\n  Restock {index: usize, amount: i32},\n  Close,\n}\n\nfn handle(event: Event) -> i32 {\n  return match move event {\n    Event.Retag { index, kind: Kind.Fruit } => 1\n    Event.Retag { index, kind } => 2\n    Event.Restock { index, amount } => amount\n    Event.Close => 0\n  }\n}\n\nfn price(kind: Kind) -> i32 {\n  return match kind {\n    Kind.Fruit => 1\n    Kind.Tool => 2\n  }\n}\n\nfn score(outcome: i32 | Refused | bool) -> i32 {\n  return match move outcome {\n    i64 stock => 5\n    Refused { reason } => reason\n    bool closed => 3\n  }\n}\n\nfn count(n: i32) -> i32 {\n  return match n {\n    0 => {\n      return 1\n    }\n    i32 other => other\n  }\n}\n\npub fn main() -> i32 {\n  return handle(Event.Close) + price(Kind.Fruit) + score(true) + count(0) - 5\n}\n", /error\[SEM0042\] i64 is not a member of the matched union, whose members are i32, main\.Refused, bool\n/],
    ["narrowing", "enum Kind { Fruit, Tool, }\n\nstruct Refused { reason: i32, }\n\nunion Event {\n  Retag {index: usize, kind: Kind},\n  Restock {index: usize, amount: i32},\n  Close,\n}\n\nfn handle(event: Event) -> i32 {\n  return match move event {\n    Event.Retag { index, kind: Kind.Fruit } => 1\n    Event.Retag { index, kind } => 2\n    Event.Restock { index, amount } => amount\n    Event.Close => 0\n  }\n}\n\nfn price(kind: Kind) -> i32 {\n  return match kind {\n    Kind.Fruit => 1\n    Kind.Tool => 2\n  }\n}\n\nfn narrow(o: i32 | Refused | bool) -> i32 | bool {\n  return o\n}\n\nfn score(outcome: i32 | Refused | bool) -> i32 {\n  return match move outcome {\n    i32 stock => stock\n    Refused { reason } => reason\n    bool closed => 3\n  }\n}\n\nfn count(n: i32) -> i32 {\n  return match n {\n    0 => {\n      return 1\n    }\n    i32 other => other\n  }\n}\n\npub fn main() -> i32 {\n  return handle(Event.Close) + price(Kind.Fruit) + score(true) + count(0) - 5\n}\n", /error\[SEM0040\] The value can be main\.Refused, which the target type does not hold; match on it to handle that case first\n/],
    ["unitbraces", "enum Kind { Fruit, Tool, }\n\nstruct Refused { reason: i32, }\n\nunion Event {\n  Retag {index: usize, kind: Kind},\n  Restock {index: usize, amount: i32},\n  Close,\n}\n\nfn handle(event: Event) -> i32 {\n  return match move event {\n    Event.Retag { index, kind: Kind.Fruit } => 1\n    Event.Retag { index, kind } => 2\n    Event.Restock { index, amount } => amount\n    Event.Close {} => 0\n  }\n}\n\nfn price(kind: Kind) -> i32 {\n  return match kind {\n    Kind.Fruit => 1\n    Kind.Tool => 2\n  }\n}\n\nfn score(outcome: i32 | Refused | bool) -> i32 {\n  return match move outcome {\n    i32 stock => stock\n    Refused { reason } => reason\n    bool closed => 3\n  }\n}\n\nfn count(n: i32) -> i32 {\n  return match n {\n    0 => {\n      return 1\n    }\n    i32 other => other\n  }\n}\n\npub fn main() -> i32 {\n  return handle(Event.Close) + price(Kind.Fruit) + score(true) + count(0) - 5\n}\n", /error\[SEM0224\] Event\.Close has no fields, so its pattern takes no braces; write `Event\.Close`\n/],
    ["unrun", "effect fn tick() -> i32 {\n  return 1\n}\n\npub fn main() -> i32 {\n  tick()\n  return 0\n}\n", /error\[SEM0087\] Expression statement produces an Effect of `i32` that is never run \(write `run` before it to run it, or `drop` it to discard it\), but only \(\) or never may be ignored\n/],
  ]
  const lendCases: Array<[string, string, RegExp]> = [
    ["lendtwice", "fn both(mut f: mut fn(i32) -> i32, mut g: mut fn(i32) -> i32) -> i32 {\n  return f(1) + g(2)\n}\n\npub fn main() -> i32 {\n  let mut total = 0\n  let mut acc = |x: i32| -> i32 {\n    total = total + x\n    return total\n  }\n  return both(acc, acc)\n}\n", /src\/main\.silk:11:20: error\[OWN0010\] A mutable borrow of `acc` conflicts with an earlier mutable borrow of it that is still in use/],
    ["closureescape", "struct Base { value: i32, }\n\nimpl Base {\n  fn peek(self: &Self) -> i32 { return self.value }\n}\n\nfn make() -> fn<'static>(i32) -> i32 {\n  let base = Base { value: 2 }\n  return |x: i32| -> i32 { return x + base.peek() }\n}\n\npub fn main() -> i32 {\n  return make()(1)\n}\n", /error\[OWN0018\] The returned callable borrows `base`, a local of this function; move it into the callable instead, which makes the result a `once fn<'static>`\n/],
    ["callableresult", "fn adder(n: i32) -> fn(i32) -> i32 {\n  return |x: i32| -> i32 { return x + n }\n}\n\npub fn main() -> i32 {\n  return adder(1)(2)\n}\n", /error\[SEM0210\] The result is a callable whose captures could borrow, but the function has no borrowed input they could come from; for a callable that captures only owned data, write `fn<'static>\(\.\.\.\)`, as in `fn<'static>\(i32\) -> i32`\n/],
    ["boundmove", "struct Counter { count: i32, }\n\nimpl Counter {\n  fn peek(self: &Self) -> i32 { return self.count }\n  fn finish(self: Self) -> i32 { return self.count }\n}\n\npub fn main() -> i32 {\n  let counter = Counter { count: 1 }\n  let finish = counter.finish\n  return counter.peek()\n}\n", /error\[OWN0001\] counter was moved and cannot be used again\n/],
    ["callableassign", "struct Counter { count: i32, }\n\nimpl Counter {\n  fn peek(self: &Self) -> i32 { return self.count }\n  fn total(self: &Self) -> i32 { return self.count }\n}\n\npub fn main() -> i32 {\n  let counter = Counter { count: 1 }\n  let mut get = counter.total\n  get = counter.peek\n  return get()\n}\n", /error\[SEM0037\] Every function and closure has its own type, so a binding that holds one cannot be assigned a different one\n/],
    ["plainmismatch", "pub fn main() -> i32 {\n  let count: i32 = \"three\"\n  return count\n}\n", /error\[SEM0037\] Assignment expected i32 but received string<'static>\n/],
    ["ignored", "fn bump(n: i32) -> i32 { return n + 1 }\n\npub fn main() -> i32 {\n  bump(2)\n  return 0\n}\n", /error\[SEM0087\] Expression statement produces i32, but only \(\) or never may be ignored; write `drop` before it to discard the value\n/],
  ]
  const staticCases: Array<[string, string, RegExp]> = [
    ["staticoverflow", "static fn grow(n: u8) -> u8 { return n + 100 }\nconst BIG: u8 = grow(200)\npub fn main() -> i32 { return 0 }\n", /error\[SEM0176\] Static evaluation of `n \+ 100` overflows its integer type\n/],
    ["staticzero", "static fn fib(n: u64) -> u64 { if n < 2 { return n } return fib(n - 1) + fib(n - 2) }\nconst Q: u64 = fib(20) / (fib(0))\npub fn main() -> i32 { return 0 }\n", /error\[SEM0176\] Static evaluation of `fib\(20\) \/ \(fib\(0\)\)` divides by zero\n/],
    ["staticbyte", "import silk.core.static_text { StaticText }\nstatic fn at(text: string<'static>) -> u8 { return StaticText.byteAt(text, 50) }\nconst L: u8 = at(\"loud!!\")\npub fn main() -> i32 { return 0 }\n", /error\[SEM0176\] Static evaluation stops: index 50 is past the end of the 6-byte text\n/],
    ["staticplain", "unsafe fn plain() -> i32 { return 3 }\nstatic fn s() -> i32 { return unsafe plain() }\nconst P: i32 = s()\npub fn main() -> i32 { return 0 }\n", /error\[SEM0176\] `plain` is an ordinary fn, so static evaluation cannot call it; mark it `static fn` to call it here\n/],
    ["phasebinding", "import silk.core.reflect { Reflect }\npub struct Stats { pub hits: i32, }\npub fn main() -> i32 { let f = Reflect.fields<Stats>() return 0 }\n", /error\[SEM0176\] Phase-only values exist only during static evaluation, so a runtime binding of a phase-only value is not allowed\n/],
    ["constcycle", "const A: i32 = B\nconst B: i32 = A\npub fn main() -> i32 { return A }\n", /error\[SEM0223\] `A` and `B` depend on each other in a cycle, so none of them can be resolved\n/],
  ]
  const interopCases: Array<[string, string, RegExp]> = [
    ["safeexport", "export \"C\" fn twice(v: i32) -> i32 {\n  return v * 2\n}\n\npub fn main() -> i32 {\n  return twice(0)\n}\n", /error\[SEM0082\] `twice\(\.\.\.\)` is unsafe; write `unsafe twice\(\.\.\.\)`, or put it in an `unsafe \{ \}` block\n/],
    ["staticread", "export \"C\" static calls: i32 = 4\n\npub fn main() -> i32 {\n  return calls\n}\n", /error\[SEM0082\] Reading `calls` is unsafe; put it in an `unsafe \{ \}` block\n/],
    ["nocallbacks", "unsafe extern \"C\" fn qsort(base: [*]mut u8, count: usize, size: usize, compare: extern \"C\" fn([*]const u8, [*]const u8) -> i32) -> ()\n\nexport \"C\" fn cmp(a: [*]const u8, b: [*]const u8) -> i32 { return 0 }\n\npub fn main() -> i32 {\n  return 0\n}\n", /error\[SEM0187\] A C function-pointer parameter must be named in the declaration's directives; add `@callbacks\("compare"\)` before the declaration\n/],
    ["plaincallback", "import silk.mem.pointer { Pointer }\n@callbacks(\"compare\")\nunsafe extern \"C\" fn qsort(base: ?[*]mut u8, count: usize, size: usize, compare: extern \"C\" fn([*]const u8, [*]const u8) -> i32) -> ()\n\nfn cmp(a: [*]const u8, b: [*]const u8) -> i32 { return 0 }\n\npub fn main() -> i32 {\n  let mut items: [u8; 4] = [3, 1, 2, 0]\n  unsafe qsort(Pointer.fromMutSlice(&mut items), 4, 1, cmp)\n  return 0\n}\n", /error\[SEM0012\] This parameter takes a C function pointer, and a Silk fn has no C address; pass an `export "C" fn` here\n/],
    ["boolstatic", "export \"C\" static calls: bool = false\n\npub fn main() -> i32 {\n  return 0\n}\n", /error\[SEM0187\] A C static holds one C integer, float, or pointer, so it cannot have type bool\n/],
    ["assignstatic", "export \"C\" static calls: i32 = 0\n\npub fn main() -> i32 {\n  unsafe { calls = 1 }\n  return 0\n}\n", /error\[SEM0036\] `calls` is a C static, which Silk code can read but not assign\n/],
  ]
  // Template errors say what the placeholder needs, at the call, with no note into the standard library.
  const templateUse = (call: string) => `import silk.io.writer_native { StderrWriter }\n\npub fn main() -> i32 {\n  ${call}\n  return 0\n}\n`
  const templateCases: Array<[string, string, RegExp]> = [
    ["lonebrace", templateUse('StderrWriter.print("} {name}\\n", &.{ name: "Ada" })'), /error\[SEM0177\] a lone `\}` in a template must be written `\}\}`, which writes one `\}`\n/],
    ["widthtext", templateUse('StderrWriter.print("{name:>w$}\\n", &.{ name: "Ada", w: "x" })'), /error\[SEM0121\] A width or precision read from a field, as in `\{name:w\$\}`, needs an integer, and this field is `string<'static>`\n/],
    ["radixtext", templateUse('StderrWriter.print("{:x}\\n", &.("Ada"))'), /error\[SEM0121\] A `\{:x\}`, `\{:X\}`, `\{:o\}`, or `\{:b\}` placeholder needs an integer, and this value is `string<'static>`\n/],
    ["exponentint", templateUse('StderrWriter.print("{:e}\\n", &.(5))'), /error\[SEM0121\] A `\{:e\}` or `\{:E\}` placeholder needs a float, and this value is `i32`\n/],
    ["unborrowed", templateUse('StderrWriter.print("{}\\n", 5)'), /error\[SEM0012\] This parameter takes a borrow, and this argument is i32; write `&` before it\n/],
    ["surrogate", "pub fn main() -> i32 {\n  let s = \"\\u{D800}\"\n  return 0\n}\n", /error\[SEM0085\] Invalid static literal: `\\u\{D800\}` is a UTF-16 surrogate, which is not a Unicode scalar value\n/],
    ["abovescalar", "pub fn main() -> i32 {\n  let c = '\\u{110000}'\n  return 0\n}\n", /error\[SEM0085\] Invalid static literal: `\\u\{110000\}` is above `\\u\{10FFFF\}`, the largest Unicode scalar value\n/],
    ["notbyte", "pub fn main() -> i32 {\n  let b = b\"\\u{100}\"\n  return 0\n}\n", /error\[SEM0085\] Invalid static literal: `\\u\{100\}` is not a byte; a byte string holds values up to `\\u\{FF\}`, also written `\\xFF`\n/],
    ["badescape", "pub fn main() -> i32 {\n  let s = \"a\\qb\"\n  return 0\n}\n", /error\[SEM0085\] Invalid static literal: `\\q` is not an escape; /],
    ["textlength", "pub fn main() -> i32 {\n  let t = \"abc\"\n  let n = t.length\n  return 0\n}\n", /error\[SEM0026\] A string has no fields; call the `silk\.text\.string` functions on it, as in `String\.byteLength\(text\)` for its length in bytes\n/],
    ["textindex", "pub fn main() -> i32 {\n  let t = \"abc\"\n  let n = t[0]\n  return 0\n}\n", /error\[SEM0032\] A string cannot be indexed, because a character can take more than one byte; read a byte with `String\.utf8Bytes\(text\)\[i\]`, or step through characters with `String\.nextScalar`\n/],
    ["textmethod", "pub fn main() -> i32 {\n  let t = \"abc\"\n  let n = t.startsWith(\"a\")\n  return 0\n}\n", /error\[SEM0010\] A string has no methods; call `String\.startsWith\(text, \.\.\.\)` instead, with `import silk\.text\.string \{ String \}`\n/],
    ["textplus", "pub fn main() -> i32 {\n  let t = \"abc\"\n  let n = t + \"!\"\n  return 0\n}\n", /error\[SEM0135\] Operator \+ does not join strings; build an owned `String` with `String\.copy` and `String\.append`, or write the text with a `Format\.format` template\n/],
    ["reflectimport", "struct P { x: i32 }\n\npub fn main() -> i32 {\n  let mut n = 0\n  static for f in Reflect.fields<P>() { n = n + 1 }\n  return n\n}\n", /error\[SEM0009\] Unknown name Reflect; is `import silk\.core\.reflect \{ Reflect \}` missing\?\n/],
    ["prefixstar", "fn bump(n: &mut i32) -> () {\n  *n = *n + 1\n}\n\npub fn main() -> i32 {\n  let mut x = 1\n  bump(&mut x)\n  return x\n}\n", /error\[PAR0010\] Silk has no prefix `\*`; a dereference follows the value, as in `n\.\* = n\.\* \+ 1`\n/],
    ["floatkey", "import silk.collections.hash { Hash }\nimport silk.collections.hash_map { HashMap }\n\npub fn main() -> i32 {\n  let counts = HashMap<f64, i32>.make(Hash.seed(1))\n  if HashMap<f64, i32>.contains(&counts, 1.5) { return 1 }\n  return 0\n}\n", /error\[SEM0121\] `f64: silk\.collections\.hash\.HashKey` cannot be proved: no implementation of `silk\.collections\.hash\.HashKey` exists for `f64`\n/],
    ["unordered", "import silk.mem.allocator { Allocator, OutOfMemoryError }\nimport silk.core.effect { Effect }\nimport silk.collections.list { List }\n\nstruct P { x: i32, }\n\npub effect fn main() -> () ! OutOfMemoryError {\n  let mut allocator = Allocator.systemAllocatorProvider()\n  let mut l = List<P>.make()\n  run List<P>.sort(&mut l) |> Effect.provideMut<Allocator>(&mut allocator)\n}\n", /error\[SEM0121\] `main\.P: silk\.core\.order\.Order` cannot be proved: no implementation of `silk\.core\.order\.Order` exists for `main\.P`\n/],
    ["resultimport", "import silk.core.effect { Effect }\n\neffect fn parse() -> i32 ! () { return 1 }\n\npub effect fn main() -> i32 {\n  let parsed = run Effect.result(parse())\n  return match move parsed {\n    Result.Success { value } => value\n    _ => 2\n  }\n}\n", /error\[SEM0009\] Unknown name Result; is `import silk\.core\.result \{ Result \}` missing\?\n/],
    ["enumgone", "enum(u16) Status { Ok = 200, Created = 201, }\nenum Light { Red, Green, }\n\npub fn main() -> i32 {\n  let gone = Status.Gone\n  return 0\n}\n", /error\[SEM0153\] Enum Status has no member Gone\n/],
    ["enumrange", "enum(u8) Big { A = 256, }\n\npub fn main() -> i32 { return 0 }\n", /error\[SEM0150\] Discriminant 256 of Big\.A does not fit in u8 \(0 to 255\)\n/],
    ["enumsuccessor", "enum(u8) Edge { A = 255, B, }\n\npub fn main() -> i32 { return 0 }\n", /error\[SEM0151\] Edge\.B follows A = 255, so its implicit discriminant does not fit in u8 \(0 to 255\); give it an explicit discriminant\n/],
    ["enumrepeat", "enum(u8) Dup { A = 1, B = 1, }\n\npub fn main() -> i32 { return 0 }\n", /error\[SEM0149\] Enum Dup gives B the discriminant 1, which A already has\n/],
    ["enumother", "enum(u16) Status { Ok = 200, Created = 201, }\nenum Light { Red, Green, }\n\nfn wants(s: Status) -> i32 { return 0 }\n\npub fn main() -> i32 { return wants(Light.Red) }\n", /error\[SEM0154\] Expected main\.Status but received a member of main\.Light; enums do not convert into each other\n/],
    ["enumequalsint", "enum(u16) Status { Ok = 200, Created = 201, }\nenum Light { Red, Green, }\n\npub fn main() -> i32 {\n  if Status.Ok == 200 { return 1 }\n  return 0\n}\n", /error\[SEM0155\] Status is not an integer, so == only compares it with another Status; compare `Status\.value\(\.\.\.\)` with an integer instead\n/],
    ["enumtoint", "enum(u16) Status { Ok = 200, Created = 201, }\nenum Light { Red, Green, }\n\npub fn main() -> i32 {\n  let n: u16 = Status.Ok\n  return 0\n}\n", /error\[SEM0155\] Expected u16 but received Status; an enum is not an integer, so read its backing value with `Status\.value\(\.\.\.\)`\n/],
    ["enumorder", "enum(u16) Status { Ok = 200, Created = 201, }\nenum Light { Red, Green, }\n\npub fn main() -> i32 {\n  if Status.Ok < Status.Created { return 1 }\n  return 0\n}\n", /error\[SEM0157\] Enum Status has no order, so < does not apply; compare backing values with `Status\.value\(\.\.\.\)` instead\n/],
    ["enumvaluemethod", "enum(u16) Status { Ok = 200, Created = 201, }\nenum Light { Red, Green, }\n\npub fn main() -> i32 {\n  let n = Status.Ok.value()\n  return 0\n}\n", /error\[SEM0010\] Enum members have no `value` method; read the backing value with `Status\.value\(member\)`\n/],
    ["enumintpattern", "enum(u16) Status { Ok = 200, Created = 201, }\nenum Light { Red, Green, }\n\nfn code(s: Status) -> i32 {\n  return match s {\n    200 => 1\n    _ => 0\n  }\n}\n\npub fn main() -> i32 { return code(Status.Ok) }\n", /error\[SEM0162\] Integer pattern 200 cannot match enum Status; match its members, or match on `Status\.value\(\.\.\.\)` instead\n/],
    ["bareblock", "import silk.core.ownership { Drop }\n\nstruct Tracer { id: i32, log: i32, }\n\nimpl Drop for Tracer {\n  fn drop(self: &mut Tracer) -> () {\n    return ()\n  }\n}\n\nfn tracer(id: i32) -> Tracer { return Tracer { id: id, log: 0 } }\n\nfn consume(t: Tracer) -> () { return () }\n\npub fn main() -> i32 {\n  {\n    let c = tracer(3)\n  }\n  return 0\n}\n", /error\[PAR0010\] Silk has no bare blocks; move these statements into a helper function, whose locals end when it returns\n/],
    ["replaceborrow", "import silk.core.ownership { Drop }\n\nstruct Tracer { id: i32, log: i32, }\n\nimpl Drop for Tracer {\n  fn drop(self: &mut Tracer) -> () {\n    return ()\n  }\n}\n\nfn tracer(id: i32) -> Tracer { return Tracer { id: id, log: 0 } }\n\nfn consume(t: Tracer) -> () { return () }\n\npub fn main() -> i32 {\n  let mut slot = tracer(1)\n  let old = Intrinsic.replace(&mut slot, tracer(2))\n  return 0\n}\n", /error\[SEM0036\] `Intrinsic\.replace` takes the place to replace, not a borrow of it; drop the `&mut`, as in `Intrinsic\.replace\(slot, value\)`\n/],
    ["droppartial", "import silk.core.ownership { Drop }\n\nstruct Tracer { id: i32, log: i32, }\n\nimpl Drop for Tracer {\n  fn drop(self: &mut Tracer) -> () {\n    return ()\n  }\n}\n\nfn tracer(id: i32) -> Tracer { return Tracer { id: id, log: 0 } }\n\nfn consume(t: Tracer) -> () { return () }\n\npub fn main() -> i32 {\n  let t = tracer(1)\n  let l = move t.log\n  return 0\n}\n", /error\[OWN0002\] main\.Tracer has a Drop hook, so no part of it can be moved out; move or borrow the whole value, or read a Copy part\n/],
    ["loopmove", "import silk.core.ownership { Drop }\n\nstruct Tracer { id: i32, log: i32, }\n\nimpl Drop for Tracer {\n  fn drop(self: &mut Tracer) -> () {\n    return ()\n  }\n}\n\nfn tracer(id: i32) -> Tracer { return Tracer { id: id, log: 0 } }\n\nfn consume(t: Tracer) -> () { return () }\n\npub fn main() -> i32 {\n  let outer = tracer(1)\n  let mut i = 0\n  while i < 2 {\n    consume(move outer)\n    i = i + 1\n  }\n  return 0\n}\n", /error\[OWN0005\] `outer` is moved inside this loop, so the next iteration would use it after the move; create it inside the loop, or leave the loop right after moving it\n/],
    ["droptwice", "import silk.core.ownership { Drop }\n\nstruct Tracer { id: i32, log: i32, }\n\nimpl Drop for Tracer {\n  fn drop(self: &mut Tracer) -> () {\n    return ()\n  }\n}\n\nfn tracer(id: i32) -> Tracer { return Tracer { id: id, log: 0 } }\n\nfn consume(t: Tracer) -> () { return () }\n\npub fn main() -> i32 {\n  let first = tracer(1)\n  drop first\n  drop first\n  return 0\n}\n", /error\[OWN0001\] first was moved and cannot be used again\n/],
    ["dropcopy", "import silk.core.ownership { Copy, Drop }\n\nstruct Tracer { id: i32, log: i32, }\n\nimpl Copy for Tracer {}\n\nimpl Drop for Tracer {\n  fn drop(self: &mut Tracer) -> () {\n    return ()\n  }\n}\n\nfn tracer(id: i32) -> Tracer { return Tracer { id: id, log: 0 } }\n\nfn consume(t: Tracer) -> () { return () }\n\npub fn main() -> i32 { return 0 }\n", /error\[SEM0083\] Invalid conformance: main\.Tracer has a Drop hook, so it cannot be Copy: every copy would run the hook again\n/],
    ["dropmethod", "import silk.core.ownership { Drop }\n\nstruct Tracer { id: i32, log: i32, }\n\nimpl Drop for Tracer {\n  fn drop(self: &mut Tracer) -> () {\n    return ()\n  }\n}\n\nfn tracer(id: i32) -> Tracer { return Tracer { id: id, log: 0 } }\n\nfn consume(t: Tracer) -> () { return () }\n\npub fn main() -> i32 {\n  let mut c = tracer(1)\n  c.drop()\n  return 0\n}\n", /error\[SEM0010\] `drop` is not a method; write `drop c` to end the value early, which runs its Drop hook, if it has one\n/],
    ["slicelen", "import silk.num.usize\n\npub fn main() -> i32 {\n  let bytes: &[u8] = b\"abc\"\n  return usize.toI32(bytes.len)\n}\n", /error\[SEM0027\] &'static \[u8\] has no field `len`; its element count is `\.length`\n/],
    ["tupleordinal", "tuple Range(i32, i32)\n\npub fn main() -> i32 {\n  let r = Range(3, 10)\n  return r.2\n}\n", /error\[SEM0027\] main\.Range has no element `\.2`; it has 2 elements, `\.0` and `\.1`\n/],
    ["tuplearity", "tuple Range(i32, i32)\n\npub fn main() -> i32 {\n  let r = Range(3)\n  return 0\n}\n", /error\[SEM0172\] main\.Range expects 2 tuple elements but received 1\n/],
    ["shiftoperator", "pub fn main() -> i32 {\n  let x = (-8 >> 1)\n  return x\n}\n", /error\[PAR0010\] Silk has no `<<` or `>>`; shift with the functions of the value's type, as in `i32\.shiftLeft\(value, count\)` or `i32\.shiftRight\(value, count\)`\n/],
    ["ascast", "import silk.num.u8\n\npub fn main() -> i32 {\n  let x = (u8.MAX as i32)\n  return x\n}\n", /error\[PAR0002\] Silk has no `as` cast; convert with a function of the source type/],
    ["tuplefields", "tuple Range(i32, i32)\n\npub fn main() -> i32 {\n  let r = Range { 0: 3, 1: 10 }\n  return 0\n}\n", /error\[PAR0010\] A tuple's elements have no field names; build it by position, as in `Pair\(first, second\)`\n/],
    ["ternary", "pub fn main() -> i32 {\n  let c = true\n  let x = c ? 1 : 2\n  return x\n}\n", /error\[PAR0010\] Silk has no `c \? a : b`; write an `if` with a final `else` as the value, as in `if c \{ a \} else \{ b \}`\n/],
    ["matchthroughborrow", "union Status {\n  Open,\n  Done { day: u32 },\n}\n\nfn mark(status: &Status) -> i32 {\n  return match status.* {\n    Status.Open => 0\n    Status.Done { .. } => 1\n  }\n}\n\npub fn main() -> i32 {\n  let s = Status.Open\n  return mark(&s)\n}\n", /error\[OWN0003\] `match status\.\*` would move `status\.\*` out of a borrow, which cannot give it away; write `match &status\.\*` to look at it\n/],
    ["fieldless", templateUse('StderrWriter.print("{}\\n", &5)'), /error\[SEM0177\] a template with placeholders takes its values as fields, such as `&\.\{name: value\}`, `&\(a, b\)`, or `&\.\(a\)` for one value; these arguments have no fields\n/],
  ]
  for (const [name, source, expected] of [...lendCases, ...patternCases, ...staticCases, ...interopCases, ...templateCases]) {
    yield* fs.makeDirectory(join(directory, `${name}/src`), { recursive: true })
    yield* fs.writeFileString(join(directory, `${name}/silk.toml`), `[package]\nname = "${name}"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n`)
    yield* fs.writeFileString(join(directory, `${name}/src/main.silk`), source)
    const checked = yield* invoke(silk, ['check', '--stdlib', standardLibrary], join(directory, name))
    assert.equal(checked.status, 1, checked.stderr)
    assert.match(checked.stderr, expected)
    assert.equal(checked.stderr.match(/error\[/g)?.length, 1, checked.stderr)
    assert.doesNotMatch(checked.stderr, /stdlib\/silk\/text\/format\.silk/, checked.stderr)
  }
  // Parking checks run at build time: each names what parks and the rule it breaks.
  const parkingCases: Array<[string, string, RegExp]> = [
    ["parkfinalizer", "import silk.core.effect { Effect }\nimport silk.concurrency.fiber { Fiber }\neffect fn finish() -> () {\n  run Fiber<(), ()>.yieldNow()\n  return ()\n}\neffect fn body() -> i32 { return 3 }\npub fn main() -> i32 {\n  return run Effect.ensuringNonParking(body(), finish())\n}\n", /error\[SEM0139\] `finish` must not park, because this call needs an `Intrinsic\.NonParking` value, but running it can park; move work that can suspend, such as `Effect\.sleep`, out of it\n/],
    ["heldaccess", "import silk.mem.allocator { Allocator, OutOfMemoryError }\nimport silk.core.effect { Effect }\nimport silk.concurrency.fiber { Fiber }\nimport silk.mem.shared { Shared }\nstruct Counter { value: i32 }\neffect fn noisy() -> () {\n  run Fiber<(), ()>.yieldNow()\n  return ()\n}\nfn bump(c: &mut Counter) -> i32 {\n  run noisy()\n  c.value = c.value + 1\n  return c.value\n}\neffect fn work() -> i32 ! OutOfMemoryError {\n  let mut allocator = Allocator.systemAllocatorProvider()\n  let shared = run (Shared<Counter>.make(Counter { value: 0 })\n    |> Effect.provideMut<Allocator>(&mut allocator))\n  return Shared<Counter>.withMut<i32>(&shared, bump)\n}\neffect fn recover(error: OutOfMemoryError) -> i32 { return -1 }\npub fn main() -> i32 {\n  return run Effect.catchAll(work(), recover)\n}\n", /error\[OWN0016\] `noisy\(\)` runs an Effect while a local-shared access such as `Shared\.withMut` holds its exclusive borrow; take what you need out of the value, return it, and run the Effect after the access returns\n/],
  ]
  for (const [name, source, expected] of parkingCases) {
    yield* fs.makeDirectory(join(directory, `${name}/src`), { recursive: true })
    yield* fs.writeFileString(join(directory, `${name}/silk.toml`), `[package]\nname = "${name}"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n`)
    yield* fs.writeFileString(join(directory, `${name}/src/main.silk`), source)
    const built = yield* invoke(silk, ['build', '--stdlib', standardLibrary], join(directory, name), { ...process.env, SILK_CLANG: clang })
    assert.equal(built.status, 1, built.stderr)
    assert.match(built.stderr, expected)
  }
  // Silk code may call an `export "C"` function directly, through its C symbol.
  yield* fs.makeDirectory(join(directory, 'callexport/src'), { recursive: true })
  yield* fs.writeFileString(join(directory, 'callexport/silk.toml'), '[package]\nname = "callexport"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n')
  yield* fs.writeFileString(join(directory, 'callexport/src/main.silk'), "export \"C\" fn twice(v: i32) -> i32 {\n  return v * 2\n}\n\npub fn main() -> i32 {\n  return unsafe twice(21)\n}\n")
  const exportCall = yield* invoke(silk, ['run', '--stdlib', standardLibrary], join(directory, 'callexport'), { ...process.env, SILK_CLANG: clang })
  assert.equal(exportCall.status, 42, exportCall.stderr)
  // A shift count out of range is the caller's mistake, so the trap names the caller's line.
  yield* fs.makeDirectory(join(directory, 'shiftcount/src'), { recursive: true })
  yield* fs.writeFileString(join(directory, 'shiftcount/silk.toml'), '[package]\nname = "shiftcount"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n')
  yield* fs.writeFileString(join(directory, 'shiftcount/src/main.silk'), 'import silk.num.u32\n\nfn count(n: u32) -> u32 { return n + 31 }\n\npub fn main() -> i32 {\n  let shifted = u32.shiftLeft(1, count(1))\n  return u32.toI32(shifted)\n}\n')
  const shiftCount = yield* invoke(silk, ['run', '--stdlib', standardLibrary], join(directory, 'shiftcount'), { ...process.env, SILK_CLANG: clang })
  assert.notEqual(shiftCount.status, 0, shiftCount.stderr)
  assert.match(shiftCount.stderr, /^fatal trap: invalid shift count\n {2}at main\.main \(main:6:17\)$/m)
  // A function that only moves in its file is not lowered again, and its trap names the line it
  // moved to.
  const shiftCountSource = yield* fs.readFileString(join(directory, 'shiftcount/src/main.silk'))
  yield* fs.writeFileString(join(directory, 'shiftcount/src/main.silk'), shiftCountSource.replace('\npub fn main', '// moved\n\n\npub fn main'))
  const movedBuild = yield* invoke(silk, ['build', '--stdlib', standardLibrary, '--timings'], join(directory, 'shiftcount'), { ...process.env, SILK_CLANG: clang })
  assert.equal(movedBuild.status, 0, movedBuild.stderr)
  assert.match(movedBuild.stdout + movedBuild.stderr, /codegen\s+0 functions\s/)
  const movedCount = yield* invoke(silk, ['run', '--stdlib', standardLibrary], join(directory, 'shiftcount'), { ...process.env, SILK_CLANG: clang })
  assert.match(movedCount.stderr, /^fatal trap: invalid shift count\n {2}at main\.main \(main:8:17\)$/m)
  // A trap after a fiber resumes names the suspended callers of the resumed frame, which only its
  // frame chain holds: the fiber's driver, not `work`, called `pick`'s step.
  yield* fs.makeDirectory(join(directory, 'resumedtrap/src'), { recursive: true })
  yield* fs.writeFileString(join(directory, 'resumedtrap/silk.toml'), '[package]\nname = "resumedtrap"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n')
  yield* fs.writeFileString(join(directory, 'resumedtrap/src/main.silk'), 'import silk.mem.allocator { OutOfMemoryError }\nimport silk.core.effect { Effect }\nimport silk.concurrency.fiber { Cancelled, Fiber }\nimport silk.concurrency.local_scheduler { LocalScheduler, StalledError }\nimport silk.system.monotonic_clock { MonotonicClock }\nimport silk.system.monotonic_clock_native { OsMonotonicClock }\nimport silk.concurrency.scheduler { Scheduler, TaskIdExhaustedError }\nfn at(values: &[i32], index: usize) -> i32 { return values[index] }\neffect fn pick(values: &[i32], index: usize) -> i32 {\n  run Fiber.yieldNow()\n  return at(values, index)\n}\neffect fn work(index: usize) -> i32 {\n  let values = [1, 2, 3]\n  return run pick(&values, index)\n}\neffect fn root() -> i32 ! OutOfMemoryError | TaskIdExhaustedError | Cancelled ? &mut Scheduler | &mut MonotonicClock {\n  let child = run Fiber<i32, never>.forkChild(work(5))\n  return run child.join()\n}\npub effect fn main() -> i32 ! OutOfMemoryError | TaskIdExhaustedError | Cancelled | StalledError {\n  let mut clock = OsMonotonicClock.make()\n  let mut scheduler = LocalScheduler.make()\n  return run scheduler.execute<i32, OutOfMemoryError | TaskIdExhaustedError | Cancelled>(root())\n    |> Effect.provideMut<MonotonicClock>(&mut clock)\n}\n')
  const resumedTrap = yield* invoke(silk, ['run', '--stdlib', standardLibrary], join(directory, 'resumedtrap'), { ...process.env, SILK_CLANG: clang })
  assert.notEqual(resumedTrap.status, 0, resumedTrap.stderr)
  assert.match(resumedTrap.stderr, /^fatal trap: index out of bounds\n {2}at main\.at \(main:8:53\)\n {2}at main\.pick\n {2}at main\.work\n {2}at main\.main\n/m)
  // A width or precision field can be any integer, so a bare literal needs no `usize` annotation.
  yield* fs.makeDirectory(join(directory, 'widthint/src'), { recursive: true })
  yield* fs.writeFileString(join(directory, 'widthint/silk.toml'), '[package]\nname = "widthint"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n')
  yield* fs.writeFileString(join(directory, 'widthint/src/main.silk'), 'import silk.io.writer_native { StderrWriter }\n\npub fn main() -> i32 {\n  StderrWriter.print("[{name:>w$}] [{v:.p$}]\\n", &.{ name: "Ada", w: 5, v: 7, p: 3 })\n  return 0\n}\n')
  const widthInt = yield* invoke(silk, ['run', '--stdlib', standardLibrary], join(directory, 'widthint'), { ...process.env, SILK_CLANG: clang })
  assert.equal(widthInt.status, 0, widthInt.stderr)
  assert.match(widthInt.stderr, /^\[  Ada\] \[007\]$/m)
  // A line that starts with `-1 =>` is the next arm, not a subtraction from the arm before it.
  yield* fs.makeDirectory(join(directory, 'negarm/src'), { recursive: true })
  yield* fs.writeFileString(join(directory, 'negarm/silk.toml'), '[package]\nname = "negarm"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n')
  yield* fs.writeFileString(join(directory, 'negarm/src/main.silk'), "fn pick(n: i32) -> i32 {\n  return match n {\n    7 => 1\n    -1 => 2\n    i32 other => other\n  }\n}\n\npub fn main() -> i32 {\n  return pick(-1) + pick(7) + pick(5)\n}\n")
  const negative = yield* invoke(silk, ['run', '--stdlib', standardLibrary], join(directory, 'negarm'), { ...process.env, SILK_CLANG: clang })
  assert.equal(negative.status, 8, negative.stderr)
  yield* fs.makeDirectory(join(directory, 'lendok/src'), { recursive: true })
  yield* fs.writeFileString(join(directory, 'lendok/silk.toml'), '[package]\nname = "lendok"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n')
  yield* fs.writeFileString(join(directory, 'lendok/src/main.silk'), "fn callMut(mut f: mut fn(i32) -> i32) -> i32 {\n  return f(1)\n}\n\npub fn main() -> i32 {\n  let mut total = 0\n  let mut acc = |x: i32| -> i32 {\n    total = total + x\n    return total\n  }\n  let a = callMut(acc)\n  let b = callMut(acc)\n  let c = acc(100)\n  return a + b + c\n}\n")
  const lent = yield* invoke(silk, ['run', '--stdlib', standardLibrary], join(directory, 'lendok'), { ...process.env, SILK_CLANG: clang })
  assert.equal(lent.status, 105, lent.stderr)
  // A syntax error the parser recovered from fails the check phase of a build, before codegen.
  yield* fs.makeDirectory(join(directory, 'unclosed/src'), { recursive: true })
  yield* fs.writeFileString(
    join(directory, 'unclosed/silk.toml'),
    '[package]\nname = "unclosed"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n',
  )
  yield* fs.writeFileString(join(directory, 'unclosed/src/main.silk'), 'pub fn main() -> i32 {\n  return 0\n')
  const unclosedEnv: NodeJS.ProcessEnv = { ...process.env, SILK_CLANG: clang, SILK_HOME: join(directory, 'unclosed-home') }
  delete unclosedEnv.SILK_CACHE_DIR
  delete unclosedEnv.SILK_CACHE_MODE
  const unclosed = yield* invoke(
    silk,
    ['build', '--stdlib', standardLibrary, '--progress', 'plain'],
    join(directory, 'unclosed'),
    unclosedEnv,
  )
  assert.equal(unclosed.status, 1, unclosed.stderr)
  // The cache has its own row, before the check, even when it holds nothing yet.
  assert.match(unclosed.stderr, /^ {2}load {6}[^\n]*\n {2}cache {5}nothing to reuse {2,}[0-9.ms ]+s\n {2}check {5}failed: 1 module, 1 error/m)
  assert.match(unclosed.stderr, /^src\/main\.silk:3:1: error\[PAR0001\] Expected `\}`$/m)
  assert.doesNotMatch(unclosed.stderr, /codegen/)
  // A file with a syntax error keeps no import summary, so the next load parses it and reports it again.
  const reopened = yield* invoke(
    silk,
    ['build', '--stdlib', standardLibrary, '--progress', 'plain'],
    join(directory, 'unclosed'),
    unclosedEnv,
  )
  assert.equal(reopened.status, 1, reopened.stderr)
  assert.match(reopened.stderr, /^src\/main\.silk:3:1: error\[PAR0001\] Expected `\}`$/m)
  // Whether a build closes the member sets of erased types is a fact of the sources it loads, not
  // of the answers it reuses. After a check that failed in another module, the next build reuses
  // the checks of the standard library modules that write `any SchemaReader` without parsing
  // them, and still lowers their dispatchers instead of stopping at a provisional gap.
  {
    const project = join(directory, 'erasedreuse')
    yield* fs.makeDirectory(join(project, 'src'), { recursive: true })
    yield* fs.writeFileString(join(project, 'silk.toml'), '[package]\nname = "erasedreuse"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n')
    yield* fs.writeFileString(
      join(project, 'src/main.silk'),
      [
        'import helper { half }',
        'import silk.core.effect { Effect }',
        'import silk.mem.allocator { Allocator, OutOfMemoryError }',
        'import silk.schema.issue { SchemaError }',
        'import silk.schema.json { SchemaJson }',
        'import silk.schema.schema { Schema }',
        '',
        'struct Row {',
        '  pub value: u64,',
        '}',
        '',
        'impl Schema for Row {}',
        '',
        'pub effect fn main() -> i32 ! SchemaError | OutOfMemoryError {',
        '  let mut allocator = Allocator.systemAllocatorProvider()',
        '  let row = run SchemaJson.decode<Row>(b"{\\"value\\":6}") |> Effect.provideMut<Allocator>(&mut allocator)',
        '  if half(row.value) == 3 {',
        '    return 0',
        '  }',
        '  return 1',
        '}',
        '',
      ].join('\n'),
    )
    const helper = (divisor: string) => `pub fn half(value: u64) -> u64 {\n  return value / ${divisor}\n}\n`
    yield* fs.writeFileString(join(project, 'src/helper.silk'), helper('"2"'))
    const refused = yield* invoke(silk, ['build', '--stdlib', standardLibrary], project, { ...process.env, SILK_CLANG: clang })
    settleCaches(project)
    assert.equal(refused.status, 1, refused.stderr)
    assert.match(refused.stderr, /^src\/helper\.silk:2:16: error\[SEM0135\]/m)
    yield* fs.writeFileString(join(project, 'src/helper.silk'), helper('2'))
    const built = yield* invoke(silk, ['run', '--stdlib', standardLibrary], project, { ...process.env, SILK_CLANG: clang })
    settleCaches(project)
    assert.equal(built.status, 0, built.stderr)
    assert.doesNotMatch(built.stderr, /unsupported\[/)
  }
  // A check does not wait for a build's cache write once the file holds a check's escape walks:
  // it reads the file as it stands. While the file holds only a build, the check waits for the
  // write, since the file it leaves is the one the check's own write must carry.
  for (const checkedFirst of [true, false]) {
    const name = checkedFirst ? 'unwaited' : 'waited'
    const project = join(directory, name)
    yield* fs.makeDirectory(join(project, 'src'), { recursive: true })
    yield* fs.writeFileString(join(project, 'silk.toml'), `[package]\nname = "${name}"\nversion = "0.1.0"\nsilk-version = "0.0.0"\n`)
    yield* fs.writeFileString(join(project, 'src/main.silk'), 'fn half(value: i32) -> i32 {\n  return value / 2\n}\n\npub fn main() -> i32 {\n  return half(0)\n}\n')
    const first = checkedFirst ? ['check', '--no-server', '--cache-mode', 'workspace'] : ['build', '--cache-mode', 'workspace']
    const prepared = yield* invoke(silk, [...first, '--stdlib', standardLibrary], project, { ...process.env, SILK_CLANG: clang })
    assert.equal(prepared.status, 0, prepared.stderr)
    const cache = compilerCache(join(project, 'build/cache', name))
    const lock = (yield* fs.readDirectory(cache)).find((entry) => /^semantic-[0-9a-f]{32}\.lock$/.test(entry))
    assert.ok(lock, `${name}: the cache names no lock file`)
    // Stands in for a build's writer: it holds the write lock, and not the one a check's write holds too.
    const holdSeconds = checkedFirst ? 60 : 2
    const holder = spawn('python3', ['-c', 'import fcntl, sys, time\nheld = open(sys.argv[1])\nfcntl.flock(held, fcntl.LOCK_EX)\nprint("held", flush=True)\ntime.sleep(float(sys.argv[2]))', join(cache, lock), String(holdSeconds)], {
      stdio: ['ignore', 'pipe', 'inherit'],
    })
    yield* Effect.promise(() => new Promise<void>((resolved) => holder.stdout.once('data', () => resolved())))
    const heldAt = Date.now()
    const checked = spawnSync(silk, ['check', '--no-server', '--cache-mode', 'workspace', '--stdlib', standardLibrary, '--progress', 'plain'], { cwd: project, encoding: 'utf8', timeout: 50_000 })
    const waited = Date.now() - heldAt
    holder.kill()
    settleCaches(project)
    assert.equal(checked.status, 0, checked.stderr)
    if (checkedFirst) {
      assert.ok(waited < holdSeconds * 1000, `${name}: the check waited ${waited} ms for the build's write`)
      assert.match(checked.stderr, /^ {2}cache {5}[1-9][0-9,]* checks? reused {2,}[0-9.ms ]+s$/m)
    } else {
      assert.ok(waited >= holdSeconds * 1000, `${name}: the check read a file without a check's walks ${waited} ms into the build's write`)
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
