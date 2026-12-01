import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { fileURLToPath, pathToFileURL } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const repoRoot = path.resolve(__dirname, "../..");
const stdlibDir = path.join(repoRoot, "stdlib");
const bindgenScript = path.join(stdlibDir, "host/wasm-bindgen.mjs");

function resolveSilkBin() {
  if (process.env.SILK_BIN) return process.env.SILK_BIN;
  const arch = process.arch === "arm64" ? "aarch64" : process.arch === "x64" ? "x86_64" : process.arch;
  const os = process.platform === "darwin" ? "apple-darwin" : process.platform === "win32" ? "pc-windows-msvc" : "unknown-linux-gnu";
  const candidate = path.join(repoRoot, `build/${arch}-${os}/dev/silk-compiler`);
  if (fs.existsSync(candidate)) return candidate;
  const buildDir = path.join(repoRoot, "build");
  if (fs.existsSync(buildDir)) {
    for (const entry of fs.readdirSync(buildDir)) {
      const p = path.join(buildDir, entry, "dev", "silk-compiler");
      if (fs.existsSync(p)) return p;
    }
  }
  return "silk";
}

const silkBin = resolveSilkBin();

// Resolve Effect 4.x from repo node_modules (or NODE_PATH).
const { Effect, Exit, Fiber, Layer, Option, Schema, Stream, Tracer } = await import("effect");

const baseEnv = { ...process.env };
if (process.platform === "darwin" && !baseEnv.SDKROOT) {
  baseEnv.SDKROOT = execFileSync("xcrun", ["--show-sdk-path"], { encoding: "utf8" }).trim();
}

function runSilk(args, cwd = __dirname) {
  return execFileSync(silkBin, args, {
    cwd,
    env: baseEnv,
    encoding: "utf8",
    stdio: ["ignore", "pipe", "pipe"],
  });
}

let passed = 0;
async function test(name, fn) {
  try {
    await fn();
    passed++;
    console.log(`  PASS  ${name}`);
  } catch (err) {
    console.error(`  FAIL  ${name}`);
    console.error(err);
    process.exitCode = 1;
  }
}

console.log("Milestone 1: End-to-End WASM Bindgen Verification Suite");

// 1. Ensure generated-both exists and test TS-only option change skips .wasm compilation
const genBothDir = path.join(__dirname, "generated-both");
const genResultDir = path.join(__dirname, "generated-result");
const wasmPath = path.join(genBothDir, "wasm-bindgen-fixture.wasm");

await test("1. Build bindings (mode=both, errorStyle=throw) and verify TSDoc output", async () => {
  runSilk([
    "task",
    "--stdlib",
    stdlibDir,
    "bindgen",
    "--debug",
    "false",
    "--out",
    "generated-both",
    "--mode",
    "both",
    "--error-style",
    "throw",
  ]);
  for (const f of ["_core.ts", "index.ts", "effect.ts", "wasm-bindgen-fixture.wasm"]) {
    assert.ok(fs.existsSync(path.join(genBothDir, f)), `missing ${f}`);
  }
  const indexSrc = fs.readFileSync(path.join(genBothDir, "index.ts"), "utf8");
  assert.ok(indexSrc.includes("Adds two signed 64-bit integers"), "missing TSDoc on add64");
  assert.ok(indexSrc.includes("@throws"), "missing @throws on ErrorStyle.Throw");
  const effectSrc = fs.readFileSync(path.join(genBothDir, "effect.ts"), "utf8");
  assert.ok(effectSrc.includes("**Errors**"), "missing Errors remarks in Effect TSDoc");
  assert.ok(effectSrc.includes('"@silk/wasm-bindgen-fixture/ApiService"'), "missing serviceId");
});

await test("2. Changing TS-only ErrorStyle skips Phase 3 .wasm compilation", async () => {
  const out = runSilk([
    "task",
    "--stdlib",
    stdlibDir,
    "bindgen",
    "--debug",
    "false",
    "--out",
    "generated-result",
    "--mode",
    "ts",
    "--error-style",
    "result",
  ]);
  assert.ok(fs.existsSync(path.join(genResultDir, "_core.ts")));
  assert.ok(fs.existsSync(path.join(genResultDir, "index.ts")));
  assert.ok(!fs.existsSync(path.join(genResultDir, "effect.ts")));
  // Confirm the .wasm bytes are identical and no LLVM codegen ran for wasm-bindgen-fixture.
  const b1 = fs.readFileSync(wasmPath);
  const b2 = fs.readFileSync(path.join(genResultDir, "wasm-bindgen-fixture.wasm"));
  assert.equal(Buffer.compare(b1, b2), 0, "wasm binary should be cached and byte-identical");
  assert.ok(!out.includes("codegen"), "expected cached WASM build without codegen");
});

const wasmBytes = fs.readFileSync(wasmPath);
const wasmModule = new WebAssembly.Module(wasmBytes);

const plainThrow = await import(pathToFileURL(path.join(genBothDir, "index.ts")).href);
const plainResult = await import(pathToFileURL(path.join(genResultDir, "index.ts")).href);
const effectFacade = await import(pathToFileURL(path.join(genBothDir, "effect.ts")).href);

function makeHostImports(hooks = {}) {
  return {
    host: {
      cb: (tag) => (hooks.cb ? hooks.cb(tag) : tag * 10),
      on_drop: (id) => {
        if (hooks.on_drop) hooks.on_drop(id);
      },
    },
  };
}

await test("3. Scalars, bigint, String, Bytes, fixed arrays [f32; N], and rich binary Record round-trip", async () => {
  const dropped = [];
  const mod = await plainThrow.instantiate(wasmModule, {
    extraImports: makeHostImports({ on_drop: (id) => dropped.push(id) }),
  });
  try {
    assert.equal(mod.add64(40n, 2n), 42n);
    assert.equal(mod.add64(-9007199254740993n, 1n), -9007199254740992n);
    assert.equal(mod.echoString("Hello Silk 🦀 日本語"), "Hello Silk 🦀 日本語");
    assert.deepEqual(mod.transformBytes(new Uint8Array([10, 20, 30])), new Uint8Array([11, 20, 30]));

    const recIn = {
      id: 7n,
      count: 3n,
      weight: 1.5,
      weights: [1.0, 2.5, -3.25, 4.0],
      offset: -42,
      note: undefined,
      shapes: [
        { _tag: "Circle", radius: 3.25 },
        { _tag: "Rect", width: 4.5, height: 2.0, label: "box" },
        { _tag: "Rect", width: 1.0, height: 1.0 },
      ],
      meta: { alpha: 1, beta: -99 },
      blob: new Uint8Array([0, 1, 2, 255]),
      color: "Green",
      axis: "Y",
    };
    const recOut = mod.echoRecord(recIn);
    assert.equal(typeof recOut.id, "bigint");
    assert.equal(typeof recOut.count, "bigint");
    assert.equal(recOut.id, 7n);
    assert.equal(recOut.count, 3n);
    assert.equal(recOut.weight, 1.5);
    assert.deepEqual(recOut.weights, [1.0, 2.5, -3.25, 4.0]);
    assert.equal(recOut.offset, -42);
    assert.equal(recOut.note, undefined);
    assert.deepEqual(recOut.shapes[0], { _tag: "Circle", radius: 3.25 });
    assert.deepEqual(recOut.shapes[1], { _tag: "Rect", width: 4.5, height: 2.0, label: "box" });
    assert.deepEqual(recOut.shapes[2], { _tag: "Rect", width: 1.0, height: 1.0 });
    assert.deepEqual(recOut.meta, { alpha: 1, beta: -99 });
    assert.deepEqual(recOut.blob, new Uint8Array([0, 1, 2, 255]));
    assert.equal(recOut.color, "Green");
    assert.equal(recOut.axis, "Y");

    // Fixed-size [f32; 16] array param & return + length mismatch defect guard
    const matIn = Array.from({ length: 16 }, (_, i) => i + 1);
    const matOut = mod.scaleMat4(matIn, 2.5);
    assert.equal(matOut.length, 16);
    assert.deepEqual(
      matOut,
      matIn.map((v) => v * 2.5),
    );
    assert.throws(() => mod.scaleMat4([1, 2, 3], 1.0), plainThrow.SilkDefectError);

    // Large 64-bit values & present Option<String>
    const recBig = mod.echoRecord({
      ...recIn,
      id: -0x7000000000000001n,
      count: 0xfedcba9876543210n,
      note: "present",
    });
    assert.equal(recBig.id, -0x7000000000000001n);
    assert.equal(recBig.count, 0xfedcba9876543210n);
    assert.equal(recBig.note, "present");

    // Auto-provided SystemClock, Random, read-only MonotonicClock
    const probed = mod.probeHostServices();
    assert.equal(typeof probed, "bigint");
    assert.ok(probed > 1_700_000_000n, `expected epoch seconds in probeHostServices, got ${probed}`);
  } finally {
    mod.dispose();
  }
  assert.deepEqual(dropped, []);
});

await test("4. Typed errors: ErrorStyle.Throw, ErrorStyle.Result, and payload-free UnitError", async () => {
  const mThrow = await plainThrow.instantiate(wasmModule, { extraImports: makeHostImports() });
  try {
    assert.equal(mThrow.checkedDivide(10, 2), 5);
    assert.throws(
      () => mThrow.checkedDivide(10, 0),
      (err) =>
        err instanceof plainThrow.DomainErrorError &&
        err._tag === "DomainError" &&
        err.data.code === 400 &&
        err.data.message === "division by zero",
    );
    assert.throws(
      () => mThrow.checkedDivide(10, -1),
      (err) => err instanceof plainThrow.UnitErrorError && err._tag === "UnitError",
    );
    assert.equal(mThrow.isPoisoned, false);
  } finally {
    mThrow.dispose();
  }

  const mRes = await plainResult.instantiate(wasmModule, { extraImports: makeHostImports() });
  try {
    assert.deepEqual(mRes.checkedDivide(20, 4), { ok: true, value: 5 });
    const dErr = mRes.checkedDivide(20, 0);
    assert.equal(dErr.ok, false);
    assert.ok(dErr.error instanceof plainResult.DomainErrorError);
    assert.equal(dErr.error.data.code, 400);
    const uErr = mRes.checkedDivide(20, -3);
    assert.equal(uErr.ok, false);
    assert.ok(uErr.error instanceof plainResult.UnitErrorError);
  } finally {
    mRes.dispose();
  }
});

await test("5. WasmResource handle lifecycle: &Self, &mut Self, Self move, Drop, using", async () => {
  const dropped = [];
  const mod = await plainThrow.instantiate(wasmModule, {
    extraImports: makeHostImports({ on_drop: (id) => dropped.push(id) }),
  });
  try {
    const c1 = mod.Counter.make(101, 10);
    const c2 = mod.Counter.make(102, 5);
    assert.equal(c1.get(), 10);
    assert.equal(c1.add(7), 17);
    assert.equal(c1.addFrom(c2), 22);

    // Consuming move runs Drop exactly once and invalidates handle cleanly without poisoning.
    assert.equal(c1.consume(), 22);
    assert.deepEqual(dropped, [101]);
    assert.throws(() => c1.get(), plainThrow.DisposedHandleError);
    assert.equal(mod.isPoisoned, false);
    // Double dispose is silent no-op.
    c1.dispose();
    assert.deepEqual(dropped, [101]);

    // Explicit Symbol.dispose runs Drop once.
    c2[Symbol.dispose]();
    assert.deepEqual(dropped, [101, 102]);
    assert.throws(() => c2.get(), plainThrow.DisposedHandleError);
    assert.equal(mod.isPoisoned, false);
  } finally {
    mod.dispose();
  }
  assert.deepEqual(dropped, [101, 102]);
});

await test("6. Effect 4.x facade: Context.Service, Layer, Scope, Data.TaggedError & convenience Schema", async () => {
  const dropped = [];
  const layer = effectFacade.ApiService.layer(wasmModule, {
    extraImports: makeHostImports({ on_drop: (id) => dropped.push(id) }),
  });

  const program = Effect.gen(function* () {
    const api = yield* effectFacade.ApiService;
    const sum = yield* api.add64(100n, 23n);
    assert.equal(sum, 123n);

    // Data.TaggedError in E channel (`instanceof Error` + `Effect.catchTag`)
    const caughtDomain = yield* api
      .checkedDivide(10, 0)
      .pipe(
        Effect.catchTag("DomainError", (e) => {
          assert.ok(e instanceof Error);
          assert.ok(e instanceof effectFacade.DomainError);
          return Effect.succeed(e.code + ":" + e.message);
        }),
      );
    assert.equal(caughtDomain, "400:division by zero");

    const caughtUnit = yield* api
      .checkedDivide(10, -2)
      .pipe(
        Effect.catchTag("UnitError", (e) => {
          assert.ok(e instanceof Error);
          assert.ok(e instanceof effectFacade.UnitError);
          return Effect.succeed("unit-hit");
        }),
      );
    assert.equal(caughtUnit, "unit-hit");

    // Scoped resource handle releases cleanly on inner scope exit
    const finalVal = yield* Effect.scoped(
      Effect.gen(function* () {
        const h = yield* api.Counter.make(201, 50);
        const after = yield* h.add(25);
        assert.equal(after, 75);
        return yield* h.get();
      }),
    );
    assert.equal(finalVal, 75);
    assert.deepEqual(dropped, [201]);

    // Verify convenience Effect Schema exports decode generated shapes from external data
    const decodedColor = Schema.decodeUnknownSync(effectFacade.ColorSchema)("Blue");
    assert.equal(decodedColor, "Blue");
    const decodedRec = Schema.decodeUnknownSync(effectFacade.RecordSchema)({
      id: 7n,
      count: 3n,
      weight: 1.5,
      weights: [1, 2, 3, 4],
      offset: -1,
      shapes: [{ _tag: "Circle", radius: 2.0 }],
      meta: { ok: 1 },
      blob: new Uint8Array([1, 2]),
      color: "Red",
      axis: "X",
    });
    assert.equal(decodedRec.id, 7n);
    assert.deepEqual(decodedRec.weights, [1, 2, 3, 4]);
  });

  await Effect.runPromise(program.pipe(Effect.provide(layer)));
  assert.deepEqual(dropped, [201]);
});

await test("7. Safety: ABI hash mismatch rejected on instantiation", async () => {
  // Minimal WASM module exporting `memory` and wrong `silk_wb_abi_hash` (returns 0xdeadbeefn).
  // Built via WebAssembly binary bytes:
  // (module (memory (export "memory") 1) (func (export "silk_wb_abi_hash") (result i64) i64.const 12345))
  const fakeWasm = new Uint8Array([
    0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00,
    0x01, 0x05, 0x01, 0x60, 0x00, 0x01, 0x7e, // type 0: () -> i64
    0x03, 0x02, 0x01, 0x00, // func 0: type 0
    0x05, 0x03, 0x01, 0x00, 0x01, // memory min 1
    0x07, 0x1d, 0x02,
    0x06, 0x6d, 0x65, 0x6d, 0x6f, 0x72, 0x79, 0x02, 0x00, // export "memory"
    0x10, ...Buffer.from("silk_wb_abi_hash"), 0x00, 0x00, // export "silk_wb_abi_hash"
    0x0a, 0x06, 0x01, 0x04, 0x00, 0x42, 0x2a, 0x0b, // body: i64.const 42
  ]);
  await assert.rejects(
    () => plainThrow.instantiate(fakeWasm),
    (err) => err instanceof plainThrow.SilkAbiMismatchError && err.actual === 42n,
  );
});

await test("8. Safety: memory.grow mid-call refreshes linear-memory views cleanly", async () => {
  const mod = await plainThrow.instantiate(wasmModule, { extraImports: makeHostImports() });
  try {
    const big = mod.allocateLarge(262144, 0xab); // 256 KiB forces >= 4 pages growth
    assert.equal(big.byteLength, 262144);
    assert.equal(big[0], 0xab);
    assert.equal(big[131072], 0xab);
    assert.equal(big[262143], 0xab);
    // Subsequent call still works cleanly after growth
    assert.equal(mod.echoString("after grow"), "after grow");
  } finally {
    mod.dispose();
  }
});

await test("9. Safety: same-type table growth during active &Self borrow + re-entrancy traps", async () => {
  // 9a: Table growth during active &Self borrow keeps Box<Counter> address valid!
  const dropped = [];
  let mod;
  const createdInCb = [];
  mod = await plainThrow.instantiate(wasmModule, {
    extraImports: makeHostImports({
      on_drop: (id) => dropped.push(id),
      cb: (tag) => {
        if (tag === 1) {
          for (let i = 0; i < 64; i++) {
            createdInCb.push(mod.Counter.make(1000 + i, i));
          }
          return 7;
        }
        return 0;
      },
    }),
  });
  try {
    const c = mod.Counter.make(1, 35);
    assert.equal(c.withCallbackShared(1), 42);
    assert.equal(createdInCb.length, 64);
    assert.equal(createdInCb[63].get(), 63);
    c.dispose();
    for (const h of createdInCb) h.dispose();
  } finally {
    mod.dispose();
  }
  assert.equal(dropped.length, 65);

  // 9b: Re-entrant &mut Self during active &Self borrow traps & poisons!
  let targetHandle;
  const modMutTrap = await plainThrow.instantiate(wasmModule, {
    extraImports: makeHostImports({
      cb: () => targetHandle.add(1),
    }),
  });
  targetHandle = modMutTrap.Counter.make(2, 10);
  assert.throws(() => targetHandle.withCallbackShared(0), plainThrow.SilkTrapError);
  assert.equal(modMutTrap.isPoisoned, true);
  targetHandle.dispose(); // silent no-op on poisoned instance!
  modMutTrap.dispose();

  // 9c: Re-entrant drop during active &Self borrow traps & poisons!
  let dropTarget;
  const modDropTrap = await plainThrow.instantiate(wasmModule, {
    extraImports: makeHostImports({
      cb: () => {
        dropTarget.dispose();
        return 0;
      },
    }),
  });
  dropTarget = modDropTrap.Counter.make(3, 10);
  assert.throws(() => dropTarget.withCallbackShared(0), plainThrow.SilkTrapError);
  assert.equal(modDropTrap.isPoisoned, true);
  modDropTrap.dispose();

  // 9d: Re-entrant &Self during active &mut Self borrow traps & poisons!
  let mutTarget;
  const modSharedTrap = await plainThrow.instantiate(wasmModule, {
    extraImports: makeHostImports({
      cb: () => mutTarget.get(),
    }),
  });
  mutTarget = modSharedTrap.Counter.make(4, 10);
  assert.throws(() => mutTarget.withCallbackMut(0), plainThrow.SilkTrapError);
  assert.equal(modSharedTrap.isPoisoned, true);
  modSharedTrap.dispose();
});

await test("10. Safety: re-entrant instance.dispose() inside callback defers shutdown until depth=0 (or skips on poison)", async () => {
  // 10a: Clean re-entrant dispose
  const dropped = [];
  let mod;
  let c1;
  let c2;
  let newCallRejected = false;
  let dropCountInsideCb = -1;
  mod = await plainThrow.instantiate(wasmModule, {
    extraImports: makeHostImports({
      on_drop: (id) => dropped.push(id),
      cb: () => {
        mod.dispose();
        assert.equal(mod.isDisposed, true);
        // Shutdown MUST NOT have run yet while outer borrow is still active!
        dropCountInsideCb = dropped.length;
        // New calls must be rejected immediately.
        try {
          mod.add64(1n, 2n);
        } catch (err) {
          if (err instanceof plainThrow.SilkDisposedInstanceError) newCallRejected = true;
        }
        // Handle .dispose() during closing MUST be a silent no-op!
        c2.dispose();
        return 5;
      },
    }),
  });
  c1 = mod.Counter.make(301, 10);
  c2 = mod.Counter.make(302, 20);
  const result = c1.withCallbackShared(0);
  assert.equal(result, 15, "outer call finishes cleanly before deferred shutdown");
  assert.equal(dropCountInsideCb, 0, "shutdown must not drop entries while depth > 0");
  assert.equal(newCallRejected, true, "new calls must fail during closing");
  // After returning to depth=0, silk_wb_shutdown dropped both live handles!
  assert.deepEqual(dropped.sort(), [301, 302]);
  // Unwinding c1.dispose() afterward is a silent no-op!
  c1.dispose();

  // 10b: Re-entrant dispose followed by throwing callback -> poisons & skips shutdown!
  const droppedPoison = [];
  let modP;
  modP = await plainThrow.instantiate(wasmModule, {
    extraImports: makeHostImports({
      on_drop: (id) => droppedPoison.push(id),
      cb: () => {
        modP.dispose();
        throw new Error("boom after dispose");
      },
    }),
  });
  const cP = modP.Counter.make(401, 1);
  assert.throws(() => cP.withCallbackShared(0), plainThrow.SilkTrapError);
  assert.equal(modP.isPoisoned, true);
  assert.deepEqual(droppedPoison, [], "poisoned unwind must skip silk_wb_shutdown");
});

await test("11. Safety: foreign-instance handle throws ForeignHandleError without poisoning", async () => {
  const modA = await plainThrow.instantiate(wasmModule, { extraImports: makeHostImports() });
  const modB = await plainThrow.instantiate(wasmModule, { extraImports: makeHostImports() });
  try {
    const a = modA.Counter.make(1, 10);
    const b = modB.Counter.make(2, 20);
    assert.throws(() => a.addFrom(b), plainThrow.ForeignHandleError);
    assert.equal(modA.isPoisoned, false);
    assert.equal(modB.isPoisoned, false);
    assert.equal(a.get(), 10);
    assert.equal(b.get(), 20);
  } finally {
    modA.dispose();
    modB.dispose();
  }
});

await test("12. Safety: WASM trap (with silk_report) AND throwing JS callback both poison instance", async () => {
  // 12a: WASM trap populates silk_report text
  const droppedTrap = [];
  const modTrap = await plainThrow.instantiate(wasmModule, {
    extraImports: makeHostImports({ on_drop: (id) => droppedTrap.push(id) }),
  });
  const live = modTrap.Counter.make(501, 1);
  assert.throws(
    () => modTrap.triggerTrap(),
    (err) => err instanceof plainThrow.SilkTrapError && err.report.includes("boom from silk"),
  );
  assert.equal(modTrap.isPoisoned, true);
  assert.throws(() => modTrap.add64(1n, 2n), plainThrow.SilkTrapError);
  live.dispose(); // silent no-op
  modTrap.dispose(); // skips shutdown!
  assert.deepEqual(droppedTrap, []);

  // 12b: NonWaitingClock traps on waitFor
  const modWait = await plainThrow.instantiate(wasmModule, { extraImports: makeHostImports() });
  assert.throws(
    () => modWait.trySyncWait(),
    (err) => err instanceof plainThrow.SilkTrapError && err.report.includes("MonotonicClock.waitFor"),
  );
  assert.equal(modWait.isPoisoned, true);

  // 12c: Throwing extraImports JS callback poisons instance
  const droppedCb = [];
  const modCb = await plainThrow.instantiate(wasmModule, {
    extraImports: makeHostImports({
      on_drop: (id) => droppedCb.push(id),
      cb: () => {
        throw new Error("js host callback boom");
      },
    }),
  });
  modCb.Counter.make(502, 1);
  assert.throws(
    () => modCb.invokeHostCallback(9),
    (err) => err instanceof plainThrow.SilkTrapError && err.message.includes("js host callback boom"),
  );
  assert.equal(modCb.isPoisoned, true);
  assert.throws(() => modCb.add64(1n, 2n), plainThrow.SilkTrapError);
  modCb.dispose();
  assert.deepEqual(droppedCb, []);
});

await test("13. Caching & plan: silk plan does zero WASM builds; doc-only edit keeps ABI_HASH & glue identical", async () => {
  const planOut = runSilk(["task", "--stdlib", stdlibDir, "plan"]);
  assert.ok(!planOut.includes("wasm32-unknown-unknown"), "silk plan must not compile wasm32");

  // Emit interface.json, run glue gen, mutate a doc comment in a copy of api.silk, verify byte-identical glue + ABI_HASH!
  const tmpDir = path.join(__dirname, "build/doc-edit-check");
  fs.rmSync(tmpDir, { recursive: true, force: true });
  fs.mkdirSync(tmpDir, { recursive: true });

  const apiPath = path.join(__dirname, "src/api.silk");
  const origApi = fs.readFileSync(apiPath, "utf8");
  const iface1 = path.join(tmpDir, "iface1.json");
  const iface2 = path.join(tmpDir, "iface2.json");
  const abi1 = path.join(tmpDir, "abi1.json");
  const abi2 = path.join(tmpDir, "abi2.json");
  const glue1 = path.join(tmpDir, "glue1.silk");
  const glue2 = path.join(tmpDir, "glue2.silk");
  const ts1Dir = path.join(tmpDir, "ts1");
  const ts2Dir = path.join(tmpDir, "ts2");

  runSilk(["build", apiPath, "--emit", "interface", "--target", "wasm32-unknown-unknown", "--stdlib", stdlibDir, "-o", iface1]);
  execFileSync("node", [bindgenScript, "glue", "--interface", iface1, "--export-module", "api", "--tracing", "off", "--abi-out", abi1, "--glue-out", glue1]);
  execFileSync("node", [bindgenScript, "ts", "--interface", iface1, "--export-module", "api", "--mode", "ts", "--error-style", "throw", "--tracing", "off", "--service-id", "", "--emit-docs", "true", "--include-silk-examples", "false", "--core-out", path.join(ts1Dir, "_core.ts"), "--index-out", path.join(ts1Dir, "index.ts")]);

  const editedApi = path.join(tmpDir, "api.silk");
  fs.writeFileSync(
    editedApi,
    origApi.replace("Adds two signed 64-bit integers directly in WASM registers.", "UPDATED DOC COMMENT FOR CACHE TEST."),
  );
  runSilk(["build", editedApi, "--emit", "interface", "--target", "wasm32-unknown-unknown", "--stdlib", stdlibDir, "-o", iface2]);
  execFileSync("node", [bindgenScript, "glue", "--interface", iface2, "--export-module", "api", "--tracing", "off", "--abi-out", abi2, "--glue-out", glue2]);
  execFileSync("node", [bindgenScript, "ts", "--interface", iface2, "--export-module", "api", "--mode", "ts", "--error-style", "throw", "--tracing", "off", "--service-id", "", "--emit-docs", "true", "--include-silk-examples", "false", "--core-out", path.join(ts2Dir, "_core.ts"), "--index-out", path.join(ts2Dir, "index.ts")]);

  assert.equal(fs.readFileSync(abi1, "utf8"), fs.readFileSync(abi2, "utf8"), "doc-only edit must keep abi.json & ABI_HASH identical");
  assert.equal(fs.readFileSync(glue1, "utf8"), fs.readFileSync(glue2, "utf8"), "doc-only edit must keep __silk_wasm_glue.silk byte-identical");
  assert.ok(fs.readFileSync(path.join(ts2Dir, "index.ts"), "utf8").includes("UPDATED DOC COMMENT FOR CACHE TEST."));
  fs.rmSync(tmpDir, { recursive: true, force: true });
});

await test("14. Diagnostics: recursive non-public field rejection & NonParking rejection", async () => {
  const tmpDir = path.join(__dirname, "build/diag-check");
  fs.rmSync(tmpDir, { recursive: true, force: true });
  fs.mkdirSync(tmpDir, { recursive: true });

  // 14a: Nested struct with a private field on a non-WasmResource struct is rejected recursively!
  const badValueFile = path.join(tmpDir, "bad_value.silk");
  fs.writeFileSync(
    badValueFile,
    `pub struct Inner { secret: i32 }
pub struct Outer { pub inner: Inner }
pub fn echoOuter(o: Outer) -> Outer { return move o }
`,
  );
  const badIface = path.join(tmpDir, "bad_value.interface.json");
  runSilk(["build", badValueFile, "--emit", "interface", "--target", "wasm32-unknown-unknown", "--stdlib", stdlibDir, "-o", badIface]);
  let rejectedMsg = "";
  try {
    execFileSync(
      "node",
      [bindgenScript, "glue", "--interface", badIface, "--export-module", "bad_value", "--tracing", "off", "--abi-out", path.join(tmpDir, "a.json"), "--glue-out", path.join(tmpDir, "g.silk")],
      { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] },
    );
  } catch (err) {
    rejectedMsg = String(err.stderr ?? err.message);
  }
  assert.ok(
    rejectedMsg.includes("has non-public field 'secret'") && rejectedMsg.includes("WasmResource"),
    `expected non-public field diagnostic, got: ${rejectedMsg}`,
  );

  // 14b: Synchronous function that parks (Channel.receive) is rejected by Intrinsic.NonParking!
  const parkFile = path.join(tmpDir, "park.silk");
  fs.writeFileSync(
    parkFile,
    `import silk.concurrency.channel { Channel, Receiver }
import silk.core.effect { Effect }
import silk.core.option { Option }
import silk.mem.allocator { Allocator, OutOfMemoryError }
import silk.wasm.bridge { BridgeRuntime }

effect fn parkNow() -> i32 ! OutOfMemoryError ? &mut Allocator {
  let pair = run Channel<i32>.bounded(1)
  let got = run Receiver<i32>.receive(&pair.receiver)
  drop pair.sender
  return match got {
    Option<i32>.Some { value } => value
    Option<i32>.None => 0
  }
}

export "C" fn silk_wb_test_park() -> i32 {
  return BridgeRuntime.observeSync(
    effect {
      let mut alloc = Allocator.systemAllocatorProvider()
      let _ = run Effect.result(parkNow()) |> Effect.provideMut<Allocator>(&mut alloc)
      return 0
    },
  )
}
pub fn main() -> i32 { return 0 }
`,
  );
  let parkErr = "";
  try {
    runSilk(["build", parkFile, "--target", "wasm32-unknown-unknown", "--stdlib", stdlibDir, "-o", path.join(tmpDir, "park.wasm")]);
  } catch (err) {
    parkErr = String(err.stderr ?? err.stdout ?? err.message);
  }
  assert.ok(
    parkErr.includes("NonParking") || parkErr.includes("park") || parkErr.includes("SEM"),
    `expected NonParking rejection, got: ${parkErr}`,
  );
  fs.rmSync(tmpDir, { recursive: true, force: true });
});

console.log("\nMilestone 2: Async Deferred, Cooperative Cancellation & Backpressured Streams");

const sleepMs = (ms) => new Promise((r) => setTimeout(r, ms));

await test("15. Async immediate settlement (step(1) fast path) + ErrorStyle.Result async", async () => {
  const mod = await plainThrow.instantiate(wasmModule, { extraImports: makeHostImports() });
  try {
    assert.equal(await mod.quickAsync(23), 123);
  } finally {
    mod.dispose();
  }

  const modRes = await plainResult.instantiate(wasmModule, { extraImports: makeHostImports() });
  try {
    assert.equal(await modRes.quickAsync(7), 107);
    assert.deepEqual(await modRes.delayedDouble(15, 0n), { ok: true, value: 30 });
    const failed = await modRes.delayedDouble(-2, 0n);
    assert.equal(failed.ok, false);
    assert.ok(failed.error instanceof plainResult.DomainErrorError);
    assert.equal(failed.error.data.code, 400);
  } finally {
    modRes.dispose();
  }
});

await test("16. Delayed async timer pump, typed async errors, and WasmDeferred resource method", async () => {
  const mod = await plainThrow.instantiate(wasmModule, { extraImports: makeHostImports() });
  try {
    const t0 = performance.now();
    const res = await mod.delayedDouble(21, 20_000_000n);
    const dt = performance.now() - t0;
    assert.equal(res, 42);
    assert.ok(dt >= 10, `expected timer delay, got ${dt.toFixed(1)}ms`);

    await assert.rejects(
      () => mod.delayedDouble(-5, 10_000_000n),
      (err) =>
        err instanceof plainThrow.DomainErrorError &&
        err.data.code === 400 &&
        err.data.message === "negative input",
    );

    // WasmDeferred method on WasmResource (&Self borrowed only during factory call)
    const cOk = mod.Counter.make(601, 77);
    const cNeg = mod.Counter.make(602, -3);
    const p1 = cOk.delayedValue(15_000_000n);
    // Resource can even be mutated/read while deferred is pending because it captured value!
    assert.equal(cOk.add(1), 78);
    assert.equal(await p1, 77);
    await assert.rejects(
      () => cNeg.delayedValue(10_000_000n),
      (err) =>
        err instanceof plainThrow.DomainErrorError &&
        err.data.code === 422 &&
        err.data.message === "negative counter",
    );
    cOk.dispose();
    cNeg.dispose();
  } finally {
    mod.dispose();
  }
});

await test("17. Cooperative cancellation (AbortSignal & Effect.interrupt) + slot reuse late-wake safety", async () => {
  const cbTags = [];
  const mod = await plainThrow.instantiate(wasmModule, {
    extraImports: makeHostImports({
      cb: (tag) => {
        cbTags.push(tag);
        return 0;
      },
    }),
  });
  try {
    // Pre-aborted signal rejects before entering WASM!
    const preAc = new AbortController();
    preAc.abort(new Error("already aborted"));
    await assert.rejects(() => mod.delayedDouble(55, 5_000_000n, { signal: preAc.signal }), /already aborted/);

    // In-flight abort cancels Silk fiber before timer fires!
    const ac = new AbortController();
    const pending = mod.delayedDouble(77, 120_000_000n, { signal: ac.signal });
    await sleepMs(15);
    ac.abort();
    await assert.rejects(() => pending);

    // Reuse the freed op slot immediately with a different generation & value!
    const reused = await mod.delayedDouble(88, 15_000_000n);
    assert.equal(reused, 176);

    // Wait past the cancelled task's original deadline: cancelled task MUST NOT have run!
    await sleepMs(130);
    assert.ok(!cbTags.includes(77), `cancelled task 77 must not execute, saw cbTags=${JSON.stringify(cbTags)}`);
    assert.ok(cbTags.includes(88), `reused task 88 must execute, saw cbTags=${JSON.stringify(cbTags)}`);
  } finally {
    mod.dispose();
  }

  // Effect fiber interruption cancels Silk fiber cleanly!
  const effectCbTags = [];
  const layer = effectFacade.ApiService.layer(wasmModule, {
    extraImports: makeHostImports({
      cb: (tag) => {
        effectCbTags.push(tag);
        return 0;
      },
    }),
  });
  await Effect.runPromise(
    Effect.gen(function* () {
      const api = yield* effectFacade.ApiService;
      const fib = yield* Effect.forkChild(api.delayedDouble(99, 120_000_000n));
      yield* Effect.promise(() => sleepMs(15));
      yield* Fiber.interrupt(fib);
      const ok = yield* api.delayedDouble(12, 10_000_000n);
      assert.equal(ok, 24);
      yield* Effect.promise(() => sleepMs(130));
    }).pipe(Effect.provide(layer)),
  );
  assert.ok(!effectCbTags.includes(99), `interrupted Effect task 99 must not run, saw ${JSON.stringify(effectCbTags)}`);
  assert.ok(effectCbTags.includes(12), `subsequent Effect task 12 must run`);
});

await test("18. Backpressured WasmStream (capacity 2) parks producer + early break cancels producer", async () => {
  const produced = [];
  const mod = await plainThrow.instantiate(wasmModule, {
    extraImports: makeHostImports({
      cb: (tag) => {
        if (tag >= 1000 && tag < 2000) produced.push(tag - 1000);
        return 0;
      },
    }),
  });
  try {
    // 18a: Direct pull(1) on zero-delay capacity-2 stream proves producer parks under backpressure!
    const coreMod = await import(pathToFileURL(path.join(genBothDir, "_core.ts")).href);
    const rt = await coreMod.WasmRuntime.instantiate(wasmModule, {
      extraImports: makeHostImports({
        cb: (tag) => {
          if (tag >= 1000 && tag < 2000) produced.push(tag - 1000);
          return 0;
        },
      }),
    });
    try {
      const opened = rt.open_countStream(10, -1, 0n);
      assert.equal(opened.ok, true);
      const { slot, gen } = opened.value;
      // Wait before ANY pull: producer can fill at most channel capacity (2) and MUST park!
      await sleepMs(15);
      assert.ok(
        produced.length <= 2,
        `zero-delay producer must park at channel capacity 2 before first pull (produced=${produced.length})`,
      );
      // Pull 1 item: producer unblocks by 1 slot (total produced <= 3) and parks again!
      const p1 = await rt.pull_countStream(slot, gen, 1);
      assert.deepEqual(p1, { kind: "items", items: [0] });
      await sleepMs(15);
      assert.ok(
        produced.length <= 3,
        `after 1 pull, producer must stay parked at <= 3 items (produced=${produced.length})`,
      );
      // Pull 2 more items:
      const p2 = await rt.pull_countStream(slot, gen, 2);
      assert.deepEqual(p2, { kind: "items", items: [10, 20] });
      await sleepMs(15);
      assert.ok(
        produced.length <= 5,
        `after 3 pulled items, producer must stay parked at <= 5 (produced=${produced.length})`,
      );
      rt.dropStream(slot, gen);
    } finally {
      rt.dispose();
    }

    // 18b: Full AsyncIterable iteration collects all 8 items in order.
    produced.length = 0;
    const got = [];
    for await (const x of mod.countStream(8, -1, 0n)) {
      got.push(x);
    }
    assert.deepEqual(got, [0, 10, 20, 30, 40, 50, 60, 70]);

    // 18c: Early break on delayed stream drops stream & cancels producer cleanly.
    produced.length = 0;
    const early = [];
    for await (const x of mod.countStream(20, -1, 15_000_000n)) {
      early.push(x);
      if (early.length === 2) break;
    }
    assert.deepEqual(early, [0, 10]);
    const producedAtBreak = produced.length;
    await sleepMs(90);
    assert.equal(
      produced.length,
      producedAtBreak,
      `early break must cancel producer (was ${producedAtBreak}, grew to ${produced.length})`,
    );
    assert.ok(produced.length < 10, `producer must not run all 20 items after break (produced=${produced.length})`);
  } finally {
    mod.dispose();
  }
});

await test("19. Stream in-order items BEFORE terminal DomainError + Effect Stream.scoped (zero Scope in R)", async () => {
  // 19a: Plain TS receives [0, 10, 20] BEFORE DomainErrorError!
  const mod = await plainThrow.instantiate(wasmModule, { extraImports: makeHostImports() });
  try {
    const received = [];
    let caught = null;
    try {
      for await (const v of mod.countStream(5, 3, 5_000_000n)) {
        received.push(v);
      }
    } catch (err) {
      caught = err;
    }
    assert.deepEqual(received, [0, 10, 20], "must deliver all buffered items before terminal error");
    assert.ok(caught instanceof plainThrow.DomainErrorError);
    assert.equal(caught.data.code, 500);
    assert.equal(caught.data.message, "stream failed");
  } finally {
    mod.dispose();
  }

  // 19b: Effect 4.1.7 Stream.scoped (zero Scope in R!) + Stream.take + items-before-error!
  const produced = [];
  const layer = effectFacade.ApiService.layer(wasmModule, {
    extraImports: makeHostImports({
      cb: (tag) => {
        if (tag >= 1000 && tag < 2000) produced.push(tag - 1000);
        return 0;
      },
    }),
  });
  await Effect.runPromise(
    Effect.gen(function* () {
      const api = yield* effectFacade.ApiService;

      // Clean stream collected without Effect.scoped!
      const all = yield* Stream.runCollect(api.countStream(4, -1, 5_000_000n));
      assert.deepEqual([...all], [0, 10, 20, 30]);

      // Stream.take(2) stops before error at index 4 AND cancels producer!
      produced.length = 0;
      const taken = yield* Stream.runCollect(Stream.take(api.countStream(10, 4, 15_000_000n), 2));
      assert.deepEqual([...taken], [0, 10]);
      const atTake = produced.length;
      yield* Effect.promise(() => sleepMs(80));
      assert.equal(produced.length, atTake, "Stream.take(2) must close stream scope and cancel producer");

      // Stream failing at index 2 delivers [0, 10] in order BEFORE failing with DomainError in E!
      const beforeErr = [];
      const exit = yield* Effect.exit(
        Stream.runForEach(api.countStream(5, 2, 5_000_000n), (x) =>
          Effect.sync(() => {
            beforeErr.push(x);
          }),
        ),
      );
      assert.deepEqual(beforeErr, [0, 10]);
      assert.ok(Exit.isFailure(exit));
      const errHandled = yield* Effect.catchTag(
        Stream.runDrain(api.countStream(5, 2, 0n)),
        "DomainError",
        (e) => Effect.succeed(`${e.code}:${e.message}`),
      );
      assert.equal(errHandled, "500:stream failed");
    }).pipe(Effect.provide(layer)),
  );
});

await test("20. Instance dispose() cancels pending deferreds & streams cleanly", async () => {
  const cbTags = [];
  const mod = await plainThrow.instantiate(wasmModule, {
    extraImports: makeHostImports({
      cb: (tag) => {
        cbTags.push(tag);
        return 0;
      },
    }),
  });
  const pendingDef = mod.delayedDouble(123, 150_000_000n);
  const iter = mod.countStream(10, -1, 50_000_000n)[Symbol.asyncIterator]();
  const pendingPull = iter.next();
  await sleepMs(15);
  mod.dispose();
  await assert.rejects(() => pendingDef, plainThrow.SilkDisposedInstanceError);
  await assert.rejects(() => pendingPull, plainThrow.SilkDisposedInstanceError);
  await sleepMs(160);
  assert.ok(!cbTags.includes(123), "disposed instance must cancel pending delayed task 123");
});

console.log("\nMilestone 3: Bidirectional Live OpenTelemetry Tracing");

const genLiveDir = path.join(__dirname, "generated-live");

function resolveTscBin() {
  if (process.env.TSC_BIN) return process.env.TSC_BIN;
  const localTsc = path.join(repoRoot, "node_modules/.bin/tsc");
  if (fs.existsSync(localTsc)) return localTsc;
  try {
    return execFileSync("which", ["tsc"], { encoding: "utf8" }).trim() || null;
  } catch {
    return null;
  }
}

const tscBin = resolveTscBin();
const effectNodePath = process.env.NODE_PATH || path.join(repoRoot, "node_modules");

await test("21. TracingMode.Off elides tracing completely (zero silk_trace#* WASM imports)", async () => {
  const imports = WebAssembly.Module.imports(wasmModule);
  const traceImports = imports.filter((i) => i.module === "silk_trace");
  assert.deepEqual(traceImports, [], `expected zero silk_trace imports under TracingMode.Off, got ${JSON.stringify(traceImports)}`);
});

let liveWasmModule;
let liveEffectFacade;
let livePlainFacade;

await test("22. TracingMode.Live builds, imports silk_trace#*, and passes tsc --noEmit --strict", async () => {
  runSilk([
    "task",
    "--stdlib",
    stdlibDir,
    "bindgen",
    "--debug",
    "false",
    "--out",
    "generated-live",
    "--mode",
    "both",
    "--error-style",
    "throw",
    "--tracing",
    "live",
  ]);
  const liveWasmPath = path.join(genLiveDir, "wasm-bindgen-fixture.wasm");
  assert.ok(fs.existsSync(liveWasmPath), "missing generated-live wasm");
  liveWasmModule = new WebAssembly.Module(fs.readFileSync(liveWasmPath));
  const traceImports = WebAssembly.Module.imports(liveWasmModule).filter((i) => i.module === "silk_trace");
  assert.ok(traceImports.length > 0, "expected silk_trace imports under TracingMode.Live");

  // Strict TypeScript check on generated-both, generated-result, AND generated-live.
  assert.ok(tscBin, "the strict TypeScript check needs tsc: run pnpm install, or set TSC_BIN");
  {
    for (const files of [
      [path.join(genBothDir, "_core.ts"), path.join(genBothDir, "index.ts"), path.join(genBothDir, "effect.ts")],
      [path.join(genResultDir, "_core.ts"), path.join(genResultDir, "index.ts")],
      [path.join(genLiveDir, "_core.ts"), path.join(genLiveDir, "index.ts"), path.join(genLiveDir, "effect.ts")],
    ]) {
      execFileSync(
        tscBin,
        [
          "--noEmit",
          "--strict",
          "--exactOptionalPropertyTypes",
          "--noUncheckedIndexedAccess",
          "--target",
          "ES2022",
          "--module",
          "ESNext",
          "--moduleResolution",
          "Bundler",
          "--allowImportingTsExtensions",
          "--skipLibCheck",
          "--lib",
          "ES2022,ESNext.Disposable,DOM",
          ...files,
        ],
        { env: { ...process.env, NODE_PATH: effectNodePath }, stdio: ["ignore", "pipe", "pipe"] },
      );
    }
  }

  liveEffectFacade = await import(pathToFileURL(path.join(genLiveDir, "effect.ts")).href);
  livePlainFacade = await import(pathToFileURL(path.join(genLiveDir, "index.ts")).href);
});

function makeRecordingTracer(useNonHexIds = false) {
  const spans = [];
  let seq = 1;
  const tracer = Tracer.make({
    span(options) {
      const { name, parent, annotations, links, startTime, kind, sampled } = options;
      const parentSpan = Option.isSome(parent) ? parent.value : undefined;
      const n = seq++;
      const traceId = parentSpan
        ? parentSpan.traceId
        : useNonHexIds
          ? `custom-trace-${n}`
          : n.toString(16).padStart(32, "0");
      const spanId = useNonHexIds ? `custom-span-${n}` : n.toString(16).padStart(16, "0");
      const record = {
        _tag: "Span",
        name,
        parent,
        annotations,
        links: [...links],
        startTime,
        kind,
        sampled: sampled ?? true,
        traceId,
        spanId,
        attributes: new Map(),
        events: [],
        endCount: 0,
        status: { _tag: "Started", startTime },
        attribute(k, v) {
          record.attributes.set(k, v);
        },
        event(evName, evTime, evAttrs) {
          record.events.push({ name: evName, time: evTime, attributes: evAttrs ?? {} });
        },
        addLinks(newLinks) {
          record.links.push(...newLinks);
        },
        end(endTime, exit) {
          record.endCount++;
          record.status = { _tag: "Ended", startTime, endTime, exit };
        },
      };
      spans.push(record);
      return record;
    },
  });
  return { tracer, spans };
}

await test("23. Bidirectional live Effect <-> Silk tracing (hex & non-hex IDs, externalSpan callbacks, failed+exit)", async () => {
  for (const useNonHex of [false, true]) {
    const { tracer, spans } = makeRecordingTracer(useNonHex);
    let activeApi = null;
    let cbObservedExternalSpan = null;

    const layer = liveEffectFacade.ApiService.layer(liveWasmModule, {
      extraImports: makeHostImports({
        cb: (tag) => {
          if (tag === 7007 && activeApi) {
            const ext = activeApi.getCurrentExternalSpan();
            cbObservedExternalSpan = ext;
            // Create a child host span parented to Silk's active span via Tracer.externalSpan!
            const childSpan = tracer.span({
              name: "host-callback-child",
              parent: ext ? Option.some(ext) : Option.none(),
              annotations: undefined,
              links: [],
              startTime: 1n,
              kind: "internal",
              root: false,
              sampled: true,
            });
            childSpan.end(2n, Exit.void);
            return 100;
          }
          return 0;
        },
      }),
    });

    const program = Effect.gen(function* () {
      const api = yield* liveEffectFacade.ApiService;
      activeApi = api;

      // 23a: Success path with Effect parent -> Silk @trace -> Trace.span -> host callback!
      const res = yield* api.tracedCompute(7, false).pipe(Effect.withSpan("effect-root"));
      assert.equal(res, 107);

      // 23b: Failure path tests failed() + exit() ordering without double-end!
      const errTag = yield* api
        .tracedCompute(9, true)
        .pipe(
          Effect.withSpan("effect-fail-root"),
          Effect.catchTag("DomainError", (e) => Effect.succeed(`${e.code}:${e.message}`)),
        );
      assert.equal(errTag, "418:traced failure");
    }).pipe(Effect.provide(layer), Effect.provideService(Tracer.Tracer, tracer));

    await Effect.runPromise(program);

    // Verify exact span tree & ID propagation!
    const rootSpan = spans.find((s) => s.name === "effect-root");
    const computeSpan = spans.find((s) => s.name.includes("tracedCompute") && s.parent && Option.isSome(s.parent) && s.parent.value.spanId === rootSpan.spanId);
    const innerSpan = spans.find((s) => s.name === "silk-inner" && Option.isSome(s.parent) && s.parent.value.spanId === computeSpan.spanId);
    const cbSpan = spans.find((s) => s.name === "host-callback-child");

    assert.ok(rootSpan, `missing effect-root (nonHex=${useNonHex})`);
    assert.ok(computeSpan, `missing tracedCompute child span (nonHex=${useNonHex}), spans=${spans.map((s) => s.name).join(",")}`);
    assert.ok(innerSpan, `missing silk-inner child span (nonHex=${useNonHex})`);
    assert.ok(cbSpan, `missing host-callback-child span (nonHex=${useNonHex})`);
    assert.ok(cbObservedExternalSpan, "getCurrentExternalSpan must return active Silk span inside callback");

    // Same traceId across the ENTIRE bidirectional chain!
    assert.equal(computeSpan.traceId, rootSpan.traceId);
    assert.equal(innerSpan.traceId, rootSpan.traceId);
    assert.equal(cbSpan.traceId, rootSpan.traceId);
    assert.equal(cbObservedExternalSpan.traceId, rootSpan.traceId);
    assert.equal(cbObservedExternalSpan.spanId, innerSpan.spanId);

    // Exact parent-child chain!
    assert.equal(Option.getOrThrow(cbSpan.parent).spanId, innerSpan.spanId);

    // Attributes & events on silk-inner!
    assert.equal(innerSpan.attributes.get("step"), 7);
    assert.ok(innerSpan.events.some((e) => e.name === "checkpoint"), "missing checkpoint event on silk-inner");
    assert.equal(computeSpan.endCount, 1);
    assert.equal(innerSpan.endCount, 1);
    assert.ok(Exit.isSuccess(computeSpan.status.exit), "success tracedCompute span must end with Exit.isSuccess");

    // Failure path: failed() marked failure and exit() ended span ONCE with Exit.isFailure!
    const failRoot = spans.find((s) => s.name === "effect-fail-root");
    const failCompute = spans.find((s) => s.name.includes("tracedCompute") && Option.isSome(s.parent) && s.parent.value.spanId === failRoot.spanId);
    assert.ok(failCompute, "missing failing tracedCompute span");
    assert.equal(failCompute.traceId, failRoot.traceId);
    assert.equal(failCompute.endCount, 1, "failed() must NOT double-end span; only exit() ends it");
    assert.ok(Exit.isFailure(failCompute.status.exit), "failing tracedCompute span must end with Exit.isFailure");
  }
});

await test("24. Live tracing propagates parent context across async timer suspension", async () => {
  const { tracer, spans } = makeRecordingTracer(false);
  const layer = liveEffectFacade.ApiService.layer(liveWasmModule, {
    extraImports: makeHostImports(),
  });

  const result = await Effect.runPromise(
    Effect.gen(function* () {
      const api = yield* liveEffectFacade.ApiService;
      return yield* api.tracedAsync(5, 15_000_000n).pipe(Effect.withSpan("async-root"));
    }).pipe(Effect.provide(layer), Effect.provideService(Tracer.Tracer, tracer)),
  );
  assert.equal(result, 6);

  const asyncRoot = spans.find((s) => s.name === "async-root");
  const asyncFnSpan = spans.find((s) => s.name.includes("tracedAsync"));
  const asyncWorkSpan = spans.find((s) => s.name === "async-work");
  assert.ok(asyncRoot, "missing async-root");
  assert.ok(asyncFnSpan, "missing tracedAsync span");
  assert.ok(asyncWorkSpan, "missing async-work span");
  assert.equal(asyncFnSpan.traceId, asyncRoot.traceId);
  assert.equal(asyncWorkSpan.traceId, asyncRoot.traceId);
  assert.equal(Option.getOrThrow(asyncFnSpan.parent).spanId, asyncRoot.spanId);
  assert.equal(Option.getOrThrow(asyncWorkSpan.parent).spanId, asyncFnSpan.spanId);
  assert.equal(asyncWorkSpan.attributes.get("x"), 5);
  assert.ok(asyncWorkSpan.events.some((e) => e.name === "after-timer"));
  assert.equal(asyncFnSpan.endCount, 1);
  assert.equal(asyncWorkSpan.endCount, 1);
});

await test("25. WasmResource stream method (Counter.streamSteps) + parameter named `slot`", async () => {
  const mod = await plainThrow.instantiate(wasmModule, { extraImports: makeHostImports() });
  try {
    const c = mod.Counter.make(701, 5);
    assert.equal(c.tagSlot(11), 16);
    const seen = [];
    for await (const item of c.streamSteps(3)) {
      seen.push(item);
    }
    assert.deepEqual(seen, [0, 10, 20]);
    c.dispose();
  } finally {
    mod.dispose();
  }

  const layer = effectFacade.ApiService.layer(wasmModule, { extraImports: makeHostImports() });
  await Effect.runPromise(
    Effect.scoped(
      Effect.gen(function* () {
        const api = yield* effectFacade.ApiService;
        const h = yield* api.Counter.make(702, 5);
        assert.equal(yield* h.tagSlot(9), 14);
        const collected = yield* Stream.runCollect(h.streamSteps(3));
        assert.deepEqual([...collected], [0, 10, 20]);
      }),
    ).pipe(Effect.provide(layer)),
  );
});

await test("26. onInstantiate hook, instance/memory/exports access, zero-copy slabView, and typed Service.make errors", async () => {
  let hookInstance = null;
  const mod = await plainThrow.instantiate(wasmModule, {
    extraImports: makeHostImports(),
    onInstantiate: (inst) => {
      hookInstance = inst;
    },
  });
  try {
    assert.ok(hookInstance instanceof WebAssembly.Instance, "onInstantiate must receive WebAssembly.Instance");
    assert.equal(mod.instance, hookInstance);
    assert.equal(mod.exports, hookInstance.exports);
    assert.equal(mod.memory, hookInstance.exports.memory);

    const view = mod.slabView(4);
    assert.equal(view.buffer, mod.memory.buffer, "slabView must alias WASM linear memory directly");
    view.set([10, 20, 30, 40]);
    const out = mod.transformBytes(view);
    assert.deepEqual(out, new Uint8Array([11, 20, 30, 40]));

    // Smaller subsequent slabView stays at cached base pointer!
    const view2 = mod.slabView(2);
    assert.equal(view2.byteOffset, view.byteOffset);
  } finally {
    mod.dispose();
  }

  // ABI mismatch surfaces in ApiService.make E channel (not only defect)
  const fakeWasm = new Uint8Array([
    0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00,
    0x01, 0x05, 0x01, 0x60, 0x00, 0x01, 0x7e,
    0x03, 0x02, 0x01, 0x00,
    0x05, 0x03, 0x01, 0x00, 0x01,
    0x07, 0x1d, 0x02,
    0x06, 0x6d, 0x65, 0x6d, 0x6f, 0x72, 0x79, 0x02, 0x00,
    0x10, ...Buffer.from("silk_wb_abi_hash"), 0x00, 0x00,
    0x0a, 0x06, 0x01, 0x04, 0x00, 0x42, 0x2a, 0x0b,
  ]);
  const badExit = await Effect.runPromise(
    Effect.exit(Effect.scoped(effectFacade.ApiService.make(fakeWasm))),
  );
  assert.ok(Exit.isFailure(badExit), "ApiService.make failure should be in E channel");
});

await test("27. Inline ResultHeader scalars (bool, i32, f32, f64, i64, u64) & optional error fields", async () => {
  const mod = await plainThrow.instantiate(wasmModule, { extraImports: makeHostImports() });
  try {
    assert.equal(mod.checkedBool(true), true);
    assert.throws(() => mod.checkedBool(false), plainThrow.UnitErrorError);

    assert.ok(Math.abs(mod.checkedF32(2.0) - 3.25) < 1e-6);
    assert.throws(
      () => mod.checkedF32(-1.0),
      (err) => err instanceof plainThrow.DomainErrorError && err.data.detail === "x < 0",
    );

    assert.equal(mod.checkedF64(4.0), -10.125);
    assert.throws(
      () => mod.checkedF64(0.0),
      (err) => err instanceof plainThrow.DomainErrorError && err.data.detail === undefined,
    );

    assert.equal(mod.checkedI64(0x100000001n), -0x300000003n + 7n);
    assert.equal(mod.checkedI64(-10n), 37n);
    assert.equal(mod.checkedU64(0xfedcba9800000005n), 0xfedcba9900000005n);
    assert.throws(() => mod.checkedU64(0n), plainThrow.UnitErrorError);
  } finally {
    mod.dispose();
  }
});

await test("28. Live tracing fast-path does not leak prior custom Tracer into untraced calls + PascalCase naming", async () => {
  const { tracer, spans } = makeRecordingTracer(false);
  const layer = liveEffectFacade.ApiService.layer(liveWasmModule, {
    extraImports: makeHostImports(),
  });
  await Effect.runPromise(
    Effect.gen(function* () {
      const api = yield* liveEffectFacade.ApiService;
      const traced = yield* api.tracedCompute(1, false).pipe(
        Effect.withSpan("isolated-root"),
        Effect.provideService(Tracer.Tracer, tracer),
      );
      assert.equal(traced, 70011);
      const countAfterTraced = spans.length;
      assert.ok(countAfterTraced >= 3);

      // Subsequent untraced call without Tracer.Tracer MUST NOT emit into the previous custom tracer!
      const untraced = yield* api.tracedCompute(2, false);
      assert.equal(untraced, 70022);
      assert.equal(spans.length, countAfterTraced, "untraced call must not leak spans to prior tracer");
    }).pipe(Effect.provide(layer)),
  );

  // Verify snake_case exportModule names generate PascalCase TypeScript classes without emitting WASM.
  const ifacePath = path.join(__dirname, "build/snake-case-iface.json");
  const outSnake = path.join(__dirname, "build/snake-case-ts");
  fs.rmSync(outSnake, { recursive: true, force: true });
  fs.mkdirSync(path.dirname(ifacePath), { recursive: true });
  runSilk(["build", path.join(__dirname, "src/api.silk"), "--emit", "interface", "--target", "wasm32-unknown-unknown", "--stdlib", stdlibDir, "-o", ifacePath]);
  const ifaceObj = JSON.parse(fs.readFileSync(ifacePath, "utf8"));
  const foundTarget = ifaceObj.modules.find((m) => m.path === ifaceObj.rootModule || m.path.endsWith("api.silk"));
  assert.ok(foundTarget, `expected target api.silk module in interface manifest, root=${ifaceObj.rootModule}`);
  foundTarget.path = "src/scene_api.silk";
  ifaceObj.rootModule = "src/scene_api.silk";
  fs.writeFileSync(ifacePath, JSON.stringify(ifaceObj));
  execFileSync("node", [bindgenScript, "ts", "--interface", ifacePath, "--export-module", "scene_api", "--mode", "both", "--error-style", "throw", "--tracing", "off", "--service-id", "", "--emit-docs", "false", "--include-silk-examples", "false", "--core-out", path.join(outSnake, "_core.ts"), "--index-out", path.join(outSnake, "index.ts"), "--effect-out", path.join(outSnake, "effect.ts")]);
  assert.ok(fs.readFileSync(path.join(outSnake, "index.ts"), "utf8").includes("export class SceneApiModule"));
  assert.ok(fs.readFileSync(path.join(outSnake, "effect.ts"), "utf8").includes("export class SceneApiService"));
  fs.rmSync(ifacePath, { force: true });
  fs.rmSync(outSnake, { recursive: true, force: true });
});

console.log(`\nSummary: ${passed}/28 tests passed.`);
if (process.exitCode && process.exitCode !== 0) {
  process.exit(process.exitCode);
}
