import * as assert from 'node:assert/strict'
import { execFileSync, spawnSync } from 'node:child_process'
import {
  chmodSync,
  copyFileSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'

const bundle = resolve('.scratch/selfhost-verification.mjs')
const temporary = mkdtempSync(join(tmpdir(), 'silk-verification-smoke-'))
try {
  const checkout = join(temporary, 'checkout')
  mkdirSync(checkout)
  const archive = execFileSync(
    'git',
    [
      'archive',
      'HEAD',
      'corpus',
      'stdlib',
      'examples',
    ],
    { maxBuffer: 64 * 1024 * 1024 },
  )
  execFileSync('tar', ['-x', '-C', checkout], { input: archive })
  execFileSync('git', ['init', '-q'], { cwd: checkout })
  execFileSync('git', ['add', '.'], { cwd: checkout })
  const gate = join(
    checkout,
    'build/x86_64-unknown-linux-gnu/release/silk-format-gate',
  )
  mkdirSync(join(gate, '..'), { recursive: true })
  const verifyingGate = '#!/bin/sh\nprintf "FORMAT_SAFETY checked=1\\n"\n'
  writeFileSync(gate, verifyingGate)
  chmodSync(gate, 0o755)
  const downloaded = join(temporary, 'verification.mjs')
  copyFileSync(bundle, downloaded)
  // The verification checks the checkout only: it receives no compiler or bootstrap.
  const invoke = (environment = { SILK_FORMAT_GATE: gate }) =>
    spawnSync(process.execPath, [downloaded], {
      cwd: checkout,
      env: {
        ...process.env,
        SILK_COMPILER: '',
        SILK_BOOTSTRAP: '',
        RUNNER_TEMP: temporary,
        NODE_PATH: '',
        NODE_OPTIONS: '',
        ...environment,
      },
      encoding: 'utf8',
      timeout: 30_000,
    })
  const result = invoke()
  assert.strictEqual(result.status, 0, result.stderr)
  assert.match(
    readFileSync(join(temporary, 'formatter-safety.log'), 'utf8'),
    /FORMAT_SAFETY checked=1/,
  )
  assert.notStrictEqual(invoke({}).status, 0)
  // The gate verifies only: a gate that rewrites a tracked source fails.
  writeFileSync(gate, '#!/bin/sh\nprintf "\\n// formatted witness\\n" >> stdlib/silk/num/i32.silk\n')
  const rewritten = invoke()
  assert.notStrictEqual(rewritten.status, 0)
  assert.match(rewritten.stdout + rewritten.stderr, /changed tracked sources/)
  execFileSync('git', ['checkout', '--', 'stdlib/silk/num/i32.silk'], {
    cwd: checkout,
  })
  process.stdout.write(
    'Standalone formatter verification passed without node_modules and left tracked sources unchanged\n',
  )
} finally {
  rmSync(temporary, { recursive: true, force: true })
}
