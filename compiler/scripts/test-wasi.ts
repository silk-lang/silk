// Real WASI command execution, component validation, and compiler-driver integration.
import { strict as assert } from 'node:assert'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { NodeServices } from '@effect/platform-node'
import * as Console from 'effect/Console'
import * as Effect from 'effect/Effect'
import * as FileSystem from 'effect/FileSystem'
import * as NativeProcess from './NativeProcess.ts'
import * as WasiComponents from './test-wasi-components.ts'

const program = Effect.gen(function* () {
  const [compilerArg, clangArg, toolDirectoryArg] = process.argv.slice(2)
  assert.ok(
    compilerArg && clangArg && toolDirectoryArg,
    'usage: test-wasi.ts <compiler> <clang> <wasi-tools-directory>',
  )
  const compiler = resolve(compilerArg)
  const clang = resolve(clangArg)
  const tools = resolve(toolDirectoryArg)
  const wasmtime = join(tools, 'wasmtime')
  const wasmTools = join(tools, 'wasm-tools')
  const repo = resolve(dirname(fileURLToPath(import.meta.url)), '../..')
  const fs = yield* FileSystem.FileSystem
  const directory = yield* fs.makeTempDirectoryScoped({ prefix: 'silk-wasi-' })
  const guest = join(directory, 'guest')
  yield* fs.makeDirectory(guest)
  const toolLinks = join(directory, 'tools')
  yield* fs.makeDirectory(toolLinks)
  for (const name of ['wasmtime', 'wasm-tools', 'wasi_snapshot_preview1.command.wasm']) {
    yield* fs.symlink(join(tools, name), join(toolLinks, name))
  }
  yield* fs.writeFileString(join(directory, 'outside'), 'must stay outside the guest')
  yield* fs.symlink(join(directory, 'outside'), join(guest, 'escape'))
  const source = yield* fs.readFileString(join(repo, 'compiler/fixtures/wasi/main.silk'))
  yield* fs.writeFileString(
    join(directory, 'silk.toml'),
    '[package]\nname = "wasi-test"\nsilk-version = "0.0.0"\nversion = "0.1.0"\nsource = "."\n',
  )
  const env = {
    ...process.env,
    SILK_CLANG: clang,
    SILK_WASMTIME: join(toolLinks, 'wasmtime'),
    SILK_WASM_TOOLS: join(toolLinks, 'wasm-tools'),
    SILK_WASI_ADAPTER: join(toolLinks, 'wasi_snapshot_preview1.command.wasm'),
  }
  const invoke = Effect.fnUntraced(function* (
    command: string,
    args: ReadonlyArray<string>,
    extra: NativeProcess.ProcessOptions = {},
  ) {
    return yield* NativeProcess.execute(command, args, {
      cwd: directory,
      env,
      timeoutMs: 120_000,
      ...extra,
    })
  })
  const build = Effect.fnUntraced(function* (
    target: string,
    output: string,
    extra: ReadonlyArray<string> = [],
    environment = env,
  ) {
    return yield* invoke(
      compiler,
      [
        'build',
        'main.silk',
        '-o',
        output,
        '--target',
        target,
        '--stdlib',
        join(repo, 'stdlib'),
        ...extra,
      ],
      { env: environment },
    )
  })
  // The direct backend builds the same command without Clang, as a core module or a component,
  // and it runs the same.
  for (const target of ['wasm32-wasip1', 'wasm32-wasip2']) {
    yield* fs.writeFileString(join(directory, 'main.silk'), source)
    const output = join(directory, `direct-${target}.wasm`)
    const built = yield* build(target, output, ['--backend', 'direct'], { ...env, SILK_CLANG: '/nonexistent' })
    assert.equal(built.status, 0, built.stderr.toString())
    assert.match(built.stdout.toString(), new RegExp(`\\(direct, ${target}, `))
    const valid = yield* invoke(wasmTools, ['validate', output])
    assert.equal(valid.status, 0, valid.stderr.toString())
    const ran = yield* invoke(
      wasmtime,
      ['run', '--dir', `${guest}::/`, '--env', 'SILK_WASI_TEST=value', output, 'argument'],
      { input: Buffer.from('input') },
    )
    assert.equal(ran.status, 0, ran.stderr.toString())
    assert.equal(ran.stdout.toString(), 'gather:ab\nwasi services passed\n')
    assert.equal(ran.stderr.toString(), 'wasi stderr\n')
  }
  // Inlining a finalizer must keep the provider that discharges its NonParking obligation.
  yield* fs.copyFile(join(repo, 'corpus/native/erased-dispatch-nonparking-provider/main.silk'), join(directory, 'main.silk'))
  const finalizer = join(directory, 'inlined-finalizer.wasm')
  const finalized = yield* build('wasm32-wasip1', finalizer, ['--backend', 'direct', '--optimization', 'speed'])
  assert.equal(finalized.status, 0, finalized.stderr.toString())
  const cleanup = yield* invoke(wasmtime, ['run', finalizer])
  assert.equal(cleanup.status, 42, cleanup.stderr.toString())
  // `--emit wasm-text` prints the module each backend links, debug names and all, as text that
  // wasm-tools reads back to the same module once custom sections are stripped from both.
  yield* fs.writeFileString(join(directory, 'main.silk'), source)
  for (const backend of ['direct', 'llvm']) {
    const binary = join(directory, `text-${backend}.wasm`)
    const printed = join(directory, `text-${backend}.wat`)
    const options = ['--backend', backend, '--debug', 'true']
    const linked = yield* build('wasm32-wasip1', binary, options)
    assert.equal(linked.status, 0, linked.stderr.toString())
    const environment = backend === 'direct' ? { ...env, SILK_CLANG: '/nonexistent' } : env
    const emitted = yield* build('wasm32-wasip1', printed, [...options, '--emit', 'wasm-text'], environment)
    assert.equal(emitted.status, 0, emitted.stderr.toString())
    const text = yield* fs.readFileString(printed)
    // wasm-ld names the module after its output file.
    assert.match(text, /^\(module( \$\S+)?\n/)
    assert.match(text, /\(func \$main\.\w+ \(;\d+;\) \(type \d+\)/, 'a debug build names its functions after the source')
    const reparsed = join(directory, `text-${backend}.reparsed.wasm`)
    const parsed = yield* invoke(wasmTools, ['parse', printed, '-o', reparsed])
    assert.equal(parsed.status, 0, parsed.stderr.toString())
    const stripped = Effect.fnUntraced(function* (module: string) {
      const bare = `${module}.stripped`
      const strip = yield* invoke(wasmTools, ['strip', '--all', module, '-o', bare])
      assert.equal(strip.status, 0, strip.stderr.toString())
      const shown = yield* invoke(wasmTools, ['print', bare])
      assert.equal(shown.status, 0, shown.stderr.toString())
      return shown.stdout.toString()
    })
    assert.equal(yield* stripped(reparsed), yield* stripped(binary), `the ${backend} module's text reads back to the module`)
  }
  {
    // A wasm32 build uses WebAssembly SIMD by default, and one that selects CPU model `generic`
    // builds the same program without it, for engines that lack SIMD. Both print as text that
    // reads back to the module.
    yield* fs.writeFileString(
      join(directory, 'main.silk'),
      [
        'import silk.text.byte_search',
        'import silk.core.option { Option }',
        '',
        'pub fn main() -> i32 {',
        '  let text = b"GET / HTTP/1.1\\r\\nHost: example.com\\r\\n"',
        '  let end = match byte_search.findSlice(text, b"\\r\\n") {',
        '    Option<usize>.Some { value } => value',
        '    Option<usize>.None => { return 1 }',
        '  }',
        '  if end != 14 || byte_search.count(text, 10) != 2 { return 2 }',
        '  return 7',
        '}',
        '',
      ].join('\n'),
    )
    const direct = { ...env, SILK_CLANG: '/nonexistent' }
    // The module's instructions as text, without its custom sections.
    const printed = Effect.fnUntraced(function* (module: string) {
      const bare = `${module}.stripped`
      const strip = yield* invoke(wasmTools, ['strip', '--all', module, '-o', bare])
      assert.equal(strip.status, 0, strip.stderr.toString())
      const shown = yield* invoke(wasmTools, ['print', bare])
      assert.equal(shown.status, 0, shown.stderr.toString())
      return shown.stdout.toString()
    })
    const vectors = join(directory, 'vectors.wasm')
    const vectorBuild = yield* build('wasm32-wasip1', vectors, ['--backend', 'direct', '--optimization', 'speed'], direct)
    assert.equal(vectorBuild.status, 0, vectorBuild.stderr.toString())
    const vectorRun = yield* invoke(wasmtime, ['run', vectors])
    assert.equal(vectorRun.status, 7, vectorRun.stderr.toString())
    assert.match(yield* printed(vectors), /\bi8x16\.eq\b/, 'the default wasm32 build compares sixteen bytes at once')
    const vectorText = join(directory, 'vectors.wat')
    const vectorEmit = yield* build(
      'wasm32-wasip1',
      vectorText,
      ['--backend', 'direct', '--optimization', 'speed', '--emit', 'wasm-text'],
      direct,
    )
    assert.equal(vectorEmit.status, 0, vectorEmit.stderr.toString())
    const reparsed = join(directory, 'vectors.reparsed.wasm')
    const parsed = yield* invoke(wasmTools, ['parse', vectorText, '-o', reparsed])
    assert.equal(parsed.status, 0, parsed.stderr.toString())
    assert.equal(yield* printed(reparsed), yield* printed(vectors), 'SIMD instructions print as text that reads back to the module')
    const tasks = join(directory, 'tasks.silk')
    yield* fs.writeFileString(
      tasks,
      [
        'import silk.build.graph { BuildError, Compilation, Options }',
        'import silk.build.step { Deferred }',
        'import silk.build.tasks { Standard, StandardError }',
        'import silk.cli.command { Command, CommandLine, Opt }',
        'import silk.cli.task { Task, TaskSet }',
        'import silk.mem.allocator { Allocator }',
        'import silk.system.child_process { ChildProcess }',
        'import silk.system.filesystem { FileSystem }',
        'import silk.system.host_input { HostInput }',
        'import silk.text.string { String }',
        '',
        'union Tasks { Build { pub options: Options, pub out: String } }',
        '',
        'impl CommandLine for Tasks {',
        '  static fn command() -> Command<Tasks> {',
        '    return Command<Tasks>.make("tasks", "Build for engines without SIMD")',
        '      |> Command.variant("Build", "Build the program")',
        '      |> Command.flatten("options")',
        '      |> Command.option("out", Opt.about("Also copy the program to this directory"))',
        '  }',
        '}',
        '',
        'effect fn compilation(options: &Options) -> Compilation',
        '  ! BuildError',
        '  ? &mut Allocator | &mut FileSystem | &mut HostInput {',
        '  let base = run Compilation.fromPackage(options)',
        '  return run base.cpu(run Deferred<String>.value(run String.copy("generic")))',
        '}',
        '',
        'impl TaskSet for Tasks {',
        '  effect fn perform(self: Tasks) -> ()',
        '    ! StandardError',
        '    ? &mut HostInput | &mut Allocator | &mut ChildProcess | &mut FileSystem {',
        '    match move self {',
        '      Tasks.Build { options, out } => run Standard.build(run compilation(&options), out.view())',
        '    }',
        '  }',
        '}',
        '',
        'pub effect fn main() -> i32 ? &mut HostInput { return run Task.main<Tasks>() }',
        '',
      ].join('\n'),
    )
    const generic = yield* invoke(
      compiler,
      ['build', '--target', 'wasm32-wasip1', '--backend', 'direct', '--optimization', 'speed', '--stdlib', join(repo, 'stdlib')],
      { env: direct },
    )
    assert.equal(generic.status, 0, generic.stderr.toString())
    const scalar = join(directory, 'build/wasm32-wasip1/release/wasi-test.wasm')
    const scalarRun = yield* invoke(wasmtime, ['run', scalar])
    assert.equal(scalarRun.status, 7, scalarRun.stderr.toString())
    assert.doesNotMatch(yield* printed(scalar), /v128|i8x16/, 'CPU model generic builds the program without SIMD')
    yield* fs.remove(tasks)
  }
  {
    // A non-wasm target has no module to print.
    const refused = yield* invoke(compiler, ['build', 'main.silk', '-o', join(directory, 'native.wat'), '--emit', 'wasm-text',
      '--stdlib', join(repo, 'stdlib')])
    assert.equal(refused.status, 2, refused.stderr.toString())
    assert.match(refused.stderr.toString(), /--emit wasm-text needs a wasm32 or wasm64 executable/)
  }
  {
    // A project build reuses its emitted fragments, and an edit runs the edited body, not a cached one.
    const project = Effect.fnUntraced(function* (status: number) {
      yield* fs.writeFileString(
        join(directory, 'main.silk'),
        `fn status() -> i32 { return ${status} }\npub fn main() -> i32 { return status() }\n`,
      )
      const rebuilt = yield* invoke(compiler, ['build', '--target', 'wasm32-wasip1', '--backend', 'direct', '--stdlib', join(repo, 'stdlib')], {
        env: { ...env, SILK_CLANG: '/nonexistent' },
      })
      assert.equal(rebuilt.status, 0, rebuilt.stderr.toString())
      const built = join(directory, 'build/wasm32-wasip1/dev/wasi-test.wasm')
      const exited = yield* invoke(wasmtime, ['run', built])
      assert.equal(exited.status, status, exited.stderr.toString())
    })
    yield* project(3)
    yield* project(4)
    // `--backend direct` reaches the wasm build, not the tasks program, which runs on this machine.
    const tasks = join(directory, 'tasks.silk')
    yield* fs.writeFileString(
      tasks,
      [
        'import silk.cli.command { Command, CommandLine }',
        'import silk.cli.task { Task, TaskSet, TaskError }',
        'import silk.mem.allocator { Allocator, OutOfMemoryError }',
        'import silk.system.host_input { HostInput }',
        'union Tasks { Greet }',
        'impl CommandLine for Tasks {',
        '  static fn command() -> Command<Tasks> { return Command<Tasks>.make("tasks", "Tasks") }',
        '}',
        'impl TaskSet for Tasks {',
        '  effect fn perform(self: Self) -> () ! TaskError | OutOfMemoryError ? &mut Allocator { return () }',
        '}',
        'pub effect fn main() -> i32 ? &mut HostInput { return run Task.main<Tasks>() }',
        '',
      ].join('\n'),
    )
    yield* fs.writeFileString(join(directory, 'main.silk'), 'pub fn main() -> i32 { return 5 }\n')
    const withTasks = yield* invoke(compiler, ['build', '--target', 'wasm32-wasip1', '--backend', 'direct', '--stdlib', join(repo, 'stdlib')])
    assert.equal(withTasks.status, 0, withTasks.stderr.toString())
    const exited = yield* invoke(wasmtime, ['run', join(directory, 'build/wasm32-wasip1/dev/wasi-test.wasm')])
    assert.equal(exited.status, 5, exited.stderr.toString())
    yield* fs.remove(tasks)
  }
  for (const target of ['wasm32-wasip1', 'wasm32-wasip2']) {
    yield* fs.writeFileString(join(directory, 'main.silk'), source)
    const output = join(directory, `${target}.wasm`)
    const built = yield* build(target, output)
    assert.equal(built.status, 0, built.stderr.toString())
    const valid = yield* invoke(wasmTools, ['validate', output])
    assert.equal(valid.status, 0, valid.stderr.toString())
    if (target === 'wasm32-wasip2') {
      const wit = yield* invoke(wasmTools, ['component', 'wit', output])
      assert.equal(wit.status, 0, wit.stderr.toString())
      assert.match(wit.stdout.toString(), /export wasi:cli\/run/)
      // The bundled world lists the draft `wasi:logging`, which only a component that logs
      // through it imports.
      assert.doesNotMatch(wit.stdout.toString(), /wasi:logging/)
      yield* fs.writeFileString(
        join(directory, 'logging.silk'),
        [
          'import silk.core.effect { Effect }',
          'import silk.io.logger { Logger }',
          'import silk.concurrency.sync { Arc }',
          'import silk.mem.allocator { Allocator, OutOfMemoryError }',
          'import silk.io.logger_wasi { WasiLogger }',
          'pub effect fn main() -> i32 ! OutOfMemoryError {',
          '  let mut allocator = Allocator.systemAllocatorProvider()',
          '  let logger = run Arc<WasiLogger>.make(WasiLogger.make("startup")) |> Effect.provideMut<Allocator>(&mut allocator)',
          '  run Effect.logInfo("started", &()) |> Effect.provideAmbient<Logger>(&logger)',
          '  return 0',
          '}',
          '',
        ].join('\n'),
      )
      const loggingOutput = join(directory, 'logging.wasm')
      const logging = yield* invoke(
        compiler,
        ['build', 'logging.silk', '-o', loggingOutput, '--target', target, '--stdlib', join(repo, 'stdlib')],
      )
      assert.equal(logging.status, 0, logging.stderr.toString())
      const loggingWit = yield* invoke(wasmTools, ['component', 'wit', loggingOutput])
      assert.equal(loggingWit.status, 0, loggingWit.stderr.toString())
      assert.match(loggingWit.stdout.toString(), /import wasi:logging\/logging@0\.1\.0-draft;/)
    }
    const ran = yield* invoke(
      wasmtime,
      ['run', '--dir', `${guest}::/`, '--env', 'SILK_WASI_TEST=value', output, 'argument'],
      { input: Buffer.from('input') },
    )
    assert.equal(ran.status, 0, ran.stderr.toString())
    assert.equal(ran.stdout.toString(), 'gather:ab\nwasi services passed\n')
    assert.equal(ran.stderr.toString(), 'wasi stderr\n')
    assert.equal(
      yield* fs.exists(join(guest, 'files')),
      false,
      'owned files and temporary directories are cleaned up',
    )
    // Missing capabilities produce an application failure rather than reaching host files.
    const denied = yield* invoke(
      wasmtime,
      ['run', '--env', 'SILK_WASI_TEST=value', output, 'argument'],
      { input: Buffer.from('input') },
    )
    assert.equal(denied.status, 1, denied.stderr.toString())
    const tested = yield* invoke(compiler, [
      'test',
      '--target',
      target,
      '--stdlib',
      join(repo, 'stdlib'),
      '--no-cache',
    ])
    assert.equal(tested.status, 0, tested.stderr.toString())
    assert.match(tested.stdout.toString(), /2 passed, 0 failed/)
    yield* fs.writeFileString(
      join(directory, 'main.silk'),
      'pub fn main() -> () {}\ntest fn timesOut() -> () { while true {} }\ntest fn traps() -> () { Intrinsic.trap("WASI test trap") }\ntest fn zAfterTrap() -> () {}\n',
    )
    const trapped = yield* invoke(compiler, [
      'test',
      '--target',
      target,
      '--stdlib',
      join(repo, 'stdlib'),
      '--no-cache',
      '--timeout',
      '1',
    ])
    assert.equal(trapped.status, 1, trapped.stderr.toString())
    assert.match(trapped.stdout.toString(), /1 passed, 2 failed/)
    assert.match(trapped.stdout.toString(), /fatal trap: WASI test trap\n {6}at main\.traps \(main:3:/)
    // A trap names its callers with their lines from Wasmtime's trace, under the test or after the
    // report, and the module's name section reads as the source does (#2599).
    yield* fs.writeFileString(
      join(directory, 'main.silk'),
      [
        'import silk.testing.testing {AssertionError, Testing}',
        'fn pick(values: &[i32], at: usize) -> i32 { return values[at] }',
        'fn outer(at: usize) -> i32 { let values: [i32; 2] = [1, 2] return pick(&values, at) }',
        'test effect fn trapsDeep() -> () ! AssertionError<\'static> { let value = outer(5) run Testing.expect(value == 1, "never") }',
        'pub fn main() -> i32 { return outer(5) }',
        '',
      ].join('\n'),
    )
    const deep = yield* invoke(compiler, ['test', '--target', target, '--stdlib', join(repo, 'stdlib'), '--no-cache'])
    assert.equal(deep.status, 1, deep.stderr.toString())
    assert.match(
      deep.stdout.toString(),
      /fatal trap: index out of bounds\n {6}at main\.pick \(main:2:52\)\n {6}at main\.outer \(main\.silk:3:67\)\n {6}at main\.trapsDeep \(main\.silk:4:\d+\)\n {4}FAIL/,
    )
    const deepRun = yield* invoke(compiler, ['run', '--target', target, '--stdlib', join(repo, 'stdlib'), '--quiet'])
    assert.notEqual(deepRun.status, 0)
    assert.match(deepRun.stderr.toString(), /fatal trap: index out of bounds\n {2}at main\.pick \(main:2:52\)\n/)
    assert.match(deepRun.stderr.toString(), /- main\.outer\n\s+at .*main\.silk:3:67/)
    // A trap after a fiber resumes names the suspended callers of the resumed frame from its step
    // records, since a wasm module has no unwinder to walk.
    yield* fs.writeFileString(join(directory, 'main.silk'), 'import silk.mem.allocator { OutOfMemoryError }\nimport silk.core.effect { Effect }\nimport silk.concurrency.fiber { Cancelled, Fiber }\nimport silk.concurrency.local_scheduler { LocalScheduler, StalledError }\nimport silk.system.monotonic_clock { MonotonicClock }\nimport silk.system.monotonic_clock_native { OsMonotonicClock }\nimport silk.concurrency.scheduler { Scheduler, TaskIdExhaustedError }\nfn at(values: &[i32], index: usize) -> i32 { return values[index] }\neffect fn pick(values: &[i32], index: usize) -> i32 {\n  run Fiber.yieldNow()\n  return at(values, index)\n}\neffect fn work(index: usize) -> i32 {\n  let values = [1, 2, 3]\n  return run pick(&values, index)\n}\neffect fn root() -> i32 ! OutOfMemoryError | TaskIdExhaustedError | Cancelled ? &mut Scheduler | &mut MonotonicClock {\n  let child = run Fiber<i32, never>.forkChild(work(5))\n  return run child.join()\n}\npub effect fn main() -> i32 ! OutOfMemoryError | TaskIdExhaustedError | Cancelled | StalledError {\n  let mut clock = OsMonotonicClock.make()\n  let mut scheduler = LocalScheduler.make()\n  return run scheduler.execute<i32, OutOfMemoryError | TaskIdExhaustedError | Cancelled>(root())\n    |> Effect.provideMut<MonotonicClock>(&mut clock)\n}\n')
    const resumed = yield* invoke(compiler, ['run', '--target', target, '--stdlib', join(repo, 'stdlib'), '--quiet'])
    assert.notEqual(resumed.status, 0)
    assert.match(resumed.stderr.toString(), /fatal trap: index out of bounds\n {2}at main\.at \(main:8:53\)\n {2}at main\.pick\n {2}at main\.work\n(?! {2}at)/)
    // Wasmtime's trace names the step by its function, keeping the `$step` suffix.
    assert.match(resumed.stderr.toString(), /main\.pick\$step\n/)
    yield* fs.writeFileString(
      join(directory, 'main.silk'),
      [
        'fn pick(values: &[i32], at: usize) -> i32 { return values[at] }',
        'fn outer(at: usize) -> i32 { let values: [i32; 2] = [1, 2] return pick(&values, at) }',
        'pub fn main() -> i32 { return outer(5) }',
        '',
      ].join('\n'),
    )
    // `--coredump` has Wasmtime write a core dump of the trapped module, which is a wasm module.
    if (target === 'wasm32-wasip1') {
      const core = join(directory, 'trap.core')
      const dumped = yield* invoke(compiler, ['run', '--target', target, '--stdlib', join(repo, 'stdlib'), '--quiet', '--coredump', core])
      assert.notEqual(dumped.status, 0)
      const coreBytes = yield* fs.readFile(core)
      assert.deepEqual([...coreBytes.subarray(0, 4)], [0, 0x61, 0x73, 0x6d])
      // Wasmtime splits its `-D` options at commas, so a path holding one is refused.
      const comma = yield* invoke(compiler, ['run', '--target', target, '--stdlib', join(repo, 'stdlib'), '--quiet', '--coredump', 'a,b'])
      assert.equal(comma.status, 2)
      assert.match(comma.stderr.toString(), /the `--coredump` path cannot contain a comma/)
    }
    // `debug` starts the program under Wasmtime's debugger stub, listening on `--port`.
    const recorder = join(directory, 'fake-wasmtime')
    yield* fs.writeFileString(recorder, '#!/bin/sh\nprintf "%s\\n" "$@"\n')
    yield* fs.chmod(recorder, 0o755)
    const debugged = yield* invoke(
      compiler,
      ['debug', '--target', target, '--stdlib', join(repo, 'stdlib'), '--quiet', '--port', '4711', 'first'],
      { env: { ...env, SILK_WASMTIME: recorder } },
    )
    assert.equal(debugged.status, 0, debugged.stderr.toString())
    assert.match(debugged.stdout.toString(), /^run\n--dir\n\.::\/\n-g\n4711\n\S+\nfirst\n$/)
    // An unhandled error reports its name, origin, call path and value, as on native targets.
    yield* fs.writeFileString(
      join(directory, 'main.silk'),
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
        'effect fn configure(code: i32) -> i32 ! ConfigError { return run load(code) }',
        'pub effect fn main() -> () ! ConfigError { let _code = run configure(7) }',
        '',
      ].join('\n'),
    )
    const unhandled = yield* invoke(compiler, ['run', '--target', target, '--stdlib', join(repo, 'stdlib'), '--quiet'])
    assert.equal(unhandled.status, 1, unhandled.stderr.toString())
    assert.match(
      unhandled.stderr.toString(),
      /unhandled error: main\.ConfigError\n {2}at main\.load \(main:9:\d+\)\n {2}at main\.configure \(main:10:\d+\)\n {2}at main\.main \(main:11:\d+\)\nunhandled value: ConfigError \{ code: 7 \}\n/,
    )
    // Empty host snapshots and nonzero command status work for each entry adapter.
    yield* fs.writeFileString(join(directory, 'main.silk'), 'pub fn main() -> i32 { return 42 }\n')
    const statusBuild = yield* build(target, output)
    assert.equal(statusBuild.status, 0, statusBuild.stderr.toString())
    const status = yield* invoke(wasmtime, ['run', output])
    assert.equal(status.status, target === 'wasm32-wasip1' ? 42 : 1, status.stderr.toString())
    yield* fs.writeFileString(join(directory, 'main.silk'), 'pub fn main() -> () {}\n')
    const run = yield* invoke(compiler, [
      'run',
      '--target',
      target,
      '--stdlib',
      join(repo, 'stdlib'),
    ])
    assert.equal(run.status, 0, run.stderr.toString())
    const examples = join(directory, `examples-${target}`)
    const nested = join(examples, 'nested')
    yield* fs.makeDirectory(nested, { recursive: true })
    yield* fs.writeFileString(
      join(examples, 'silk.toml'),
      `[package]\nname = "wasi-examples"\nsilk-version = "0.0.0"\nsource = "."\n`,
    )
    yield* fs.writeFileString(join(examples, 'marker'), 'package directory')
    const example = [
      'import silk.mem.allocator { Allocator, OutOfMemoryError }',
      'import silk.core.effect { Effect }',
      'import silk.system.filesystem { FileSystem, FileError, Path }',
      'import silk.system.filesystem_native { OsFileSystem }',
      'pub effect fn main() -> i32 ! FileError | OutOfMemoryError {',
      '  let mut allocator = Allocator.systemAllocatorProvider()',
      '  let mut fs = run OsFileSystem.make("/") |> Effect.provideMut<Allocator>(&mut allocator)',
      '  let path = run Path.make("/marker") |> Effect.provideMut<Allocator>(&mut allocator)',
      '  let present = run FileSystem.exists(&path) |> Effect.provideMut<FileSystem>(&mut fs)',
      '  if present { return 0 }',
      '  return 1',
      '}',
    ]
    yield* fs.writeFileString(
      join(examples, 'main.silk'),
      [
        '/// ```silk',
        ...example.map((line) => `/// ${line}`),
        '/// ```',
        'pub fn main() -> () {}',
        '',
      ].join('\n'),
    )
    const documented = yield* invoke(compiler, ['doctest', '--target', target, '--stdlib-root', join(repo, 'stdlib')], {
      cwd: nested,
    })
    assert.equal(documented.status, 0, documented.stderr.toString() + documented.stdout.toString())
    assert.match(documented.stdout.toString(), /1 collected, 1 passed, 0 skipped, 0 failed/)
    // Core IR and relocatable objects do not require component tooling.
    const absentTools = {
      ...env,
      SILK_WASM_TOOLS: join(directory, 'missing-tools'),
      SILK_WASI_ADAPTER: join(directory, 'missing-adapter'),
    }
    for (const stage of ['llvm-ir', 'object']) {
      const emitted = yield* build(
        target,
        join(directory, `output.${stage}`),
        ['--emit', stage],
        absentTools,
      )
      assert.equal(emitted.status, 0, emitted.stderr.toString())
    }
    if (target === 'wasm32-wasip2') {
      yield* fs.writeFileString(output, 'previous output')
      const failed = yield* build(target, output, [], {
        ...env,
        SILK_WASI_ADAPTER: join(directory, 'missing-adapter'),
      })
      assert.notEqual(failed.status, 0)
      assert.equal(
        yield* fs.readFileString(output),
        'previous output',
        'failed component construction does not publish a core module',
      )
    }
  }
  // The regex engine's greedy one-unit loops backtrack through frames that pack a start position
  // and an exit pc in one 64-bit word, which a 32-bit usize cannot hold (the playground's
  // manifest check trapped on it). The pattern parser keeps its open groups on the heap, so
  // groups nested to the limit parse within Wasmtime's stack and deeper ones fail with
  // PatternLimit, even in a debug build.
  yield* fs.writeFileString(
    join(directory, 'main.silk'),
    [
      'import silk.core.effect { Effect }',
      'import silk.core.result { Result }',
      'import silk.text.regex { Regex, RegexError, RegexReason }',
      'import silk.text.string { String }',
      'import silk.mem.allocator { Allocator, OutOfMemoryError }',
      '// 0 when groups nested depth deep parse, 1 for PatternLimit, 2 for another error.',
      'effect fn nested(depth: usize) -> i32 ! OutOfMemoryError ? &mut Allocator {',
      '  let mut text = String.make()',
      '  let mut i: usize = 0',
      '  while i < depth { run text.append("(?:") i = i + 1 }',
      '  run text.append("a")',
      '  i = 0',
      '  while i < depth { run text.append(")") i = i + 1 }',
      '  return match move run Effect.result(Regex.validate(text.view())) {',
      '    Result<(), RegexError | OutOfMemoryError>.Success {value: _} => 0',
      '    Result<(), RegexError | OutOfMemoryError>.Failure {error} => match move error {',
      '      RegexError problem => if problem.reason == RegexReason.PatternLimit { 1 } else { 2 }',
      '      OutOfMemoryError exhausted => { fail move exhausted }',
      '    }',
      '  }',
      '}',
      'effect fn checks() -> i32 ! RegexError | OutOfMemoryError ? &mut Allocator {',
      '  if !run Regex.matches("^[a-z][a-z0-9-]*$", "wasi-test") { return 1 }',
      '  if !run Regex.matches("^a*ab$", "aaaab") { return 2 }',
      '  if !run Regex.matches("^x+xy$", "xxxxy") { return 3 }',
      '  if run Regex.matches("^a*ab$", "aaaa") { return 4 }',
      '  if (run nested(255)) != 0 { return 6 }',
      '  if (run nested(300)) != 1 { return 7 }',
      '  return 0',
      '}',
      'pub fn main() -> i32 {',
      '  let mut allocator = Allocator.systemAllocatorProvider()',
      '  return match move run Effect.result(checks()) |> Effect.provideMut<Allocator>(&mut allocator) {',
      '    Result<i32, RegexError | OutOfMemoryError>.Success {value} => value',
      '    Result<i32, RegexError | OutOfMemoryError>.Failure {error} => { drop error 5 }',
      '  }',
      '}',
      '',
    ].join('\n'),
  )
  const regex = yield* invoke(compiler, ['run', '--target', 'wasm32-wasip1', '--stdlib', join(repo, 'stdlib'), '--quiet'])
  assert.equal(regex.status, 0, regex.stderr.toString())
  yield* WasiComponents.verify(compiler, clang, tools, repo, directory)
  yield* Console.log(
    'WASI Preview 1 and Preview 2: services, capability confinement, command entries, components, sockets, DNS, HTTP client/server, WIT composition, run, test, doctest, emission stages, atomic publication, regex backtracking and regex nesting passed',
  )
})
await Effect.runPromise(program.pipe(Effect.scoped, Effect.provide(NodeServices.layer)))
