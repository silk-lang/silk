---
name: test-audit
description: 'Author, review, and audit Silk tests and CI checks: source-written Silk tests, the shared native corpus, ci/ tasks, the flows walk, and the Selfhost CI workflows. Use when adding or changing a test or CI step, reviewing a PR that does, or sweeping a scope for duplicate proof, wasted CI time, brittle gates, or non-Silk scripts.'
---

# Test and CI audit

**Authoring** checks every new or changed test or CI step in an implementation task. **Audit**
examines a requested scope for low-value proof, wasted CI time, and brittle gates. **Campaign**
covers a whole subsystem or the whole CI; read [CAMPAIGN.md](CAMPAIGN.md) only for that mode.
Ordinary test work does not start a broader audit. Optimize for confidence per CI minute, not for
deletion count or coverage optics.

Read `AGENTS.md`, `.github/CI.md`, `compiler/README.md`, `corpus/README.md`, and the current
`.github/workflows/selfhost.yml` and `release-cross.yml`. The language definition lives in
`reference/`. Apply the green-field policy: replace superseded checks and update callers, fixtures,
docs, and workflows in the same change.

## Budgets

- A pull request's Selfhost run finishes in **under 20 minutes** of wall time, measured from the
  first job's start to `Focused Linux Silk`. Each job after N1 must fit in what is left after the N1
  build. A change that adds time to a job names the job, its new duration, and what it cut to pay
  for it.
- Source-written tests finish **within 1 s on Linux CI**; aim for **under 500 ms**. The `ci` task
  that reads `silk test` logs warns above 1 s and fails at 3 s.
- No new job, matrix leg, or runner to make a check fit: make it cheaper or move it.

## Authoring gate

Before adding or changing a test or CI step, name:

1. Its observable behavior, invariant, or independent contract.
2. A credible regression that makes it fail.
3. Why no existing check catches that regression at a cheaper tier. `.github/CI.md` requires each
   check to be the only one that catches its regression; find the check that would turn red first.
4. Whether it needs an export, flag, wrapper, environment variable, or injection hook with no
   production purpose. Use the owning actor and existing Silk providers instead.
5. Its cost: per-test time, or for a CI step its seconds on the measured runner and which job's
   critical path it lengthens.

A missing answer means the change is not ready. A test that cannot fail for a reason distinct from
its neighbors is not a test; delete it. For a regression, show it fails on pre-fix code for the
intended reason and passes after the repair; report missing control evidence explicitly.

## Cheapest adequate proof

- Parser, resolution, typing, ownership, Effect, target selection, and diagnostics use structured
  source-written assertions: one shared analysis snapshot per source program per test root. Demand
  only the facts the claim needs. Assert diagnostic codes and byte spans, never message text.
- Compile-time execution uses the static evaluator (`StaticExecution`); typing success is not proof
  of execution.
- Target-neutral runtime behavior belongs in the shared native corpus (`corpus/`, run by the `ci`
  corpus task). A rejected program belongs in `corpus/invalid` with its code and span, not in a
  process test that greps stderr.
- Lowering and ABI claims use retained MIR, LLVM IR, objects, symbols, or separately compiled C
  fixtures. Execute Wasm only for intended WebAssembly behavior.
- A process-level claim (a CLI command's exit status and the files it leaves, a server's lifecycle,
  a toolchain layout) belongs in a `ci` task or the flows walk, built by the pinned seed, never in a
  new TypeScript, shell, Python, or PowerShell harness.
- Target-specific claims run on the target only when they depend on it: platform runtime code,
  ABI, stack probes, trap mapping, link stubs. Everything target-neutral runs once, on x86-64 Linux.
- Performance claims belong in opt-in benchmarks. No timing, byte-count, or instruction-count
  assertions in correctness checks.

## Common offenses in this repository

Each was measured in Selfhost CI; look for the pattern before approving anything similar.

| Offense | Measured example | Fix |
| --- | --- | --- |
| Same claim proven on many runners or layers | Full corpus on five targets (Windows 24 min); the flows walk five times; a flows walk on N1 and on the identical x86-64 archive | Prove target-neutral claims once; give targets their sensitive subset |
| Whole-compiler builds to prove a small claim | A request replay compiled the compiler twice (112 s); a CLI test built the whole silk tool | Use the smallest workspace that exercises the claim |
| Fixed sleeps and settle waits | 9 s pauses per check-server leg in the flows walk; a Python lock-settle after every process | Poll the observable condition with a bound |
| Serial loops over independent processes | 470 CLI processes one at a time; 1230 `check --roots` processes; serial cross-built program runs | Run independent work at processor-count concurrency |
| Batch barriers | The step runner started four corpus cases and waited for all four before starting more: 25% of the corpus run | Start the next item as soon as any worker frees |
| A port that drops what the old harness inherited | The Silk corpus harness passed the compiler a fixed environment without `SILK_VERIFY_MIR`, silently ending MIR verification of every corpus build | List the environment a check depends on, pass it, and key cached results on it |
| Caching disabled or thrown away | `--no-cache` everywhere; per-case temp directories deleted; artifacts rebuilt for the glibc 2.28 run | Key cached steps on every input; reuse artifacts between steps |
| Release-only work on pull requests | The wasm playground (575 s) packed on every PR's critical path | Gate on the publishing input, or move it off the path |
| Gate waits for unrelated work | Every target check waited for the whole cross-build matrix | One job per target; depend on what you consume |
| Brittle gates | A hand-maintained replay fanout ledger (25 failed runs, ~34 min each); a wall-clock `update-us` budget; message-text regexes | Assert structure and relative bounds; never wall clock |
| Late failure of a static fact | Missing macOS/Windows link-stub symbols, a missing LLVM bundle pin, a `silk-version` key, a non-executable script, stale `reference/stdlib`: all failed 20–45 min in | Put it in the seed-run preflight, which fails in a minute |
| Judge built by the compiler it judges | A harness compiled by N1 can pass vacuously after N1 miscompiles it | Build judges with the pinned seed; guard counts |
| Silent shrinking | A subset selector or log check that passes with zero cases | Require selected == judged, and a committed floor |
| Tests of disposable tooling | Unit tests of the TypeScript harness that wrapped the Silk compiler | Test the stable actor; delete the wrapper with its tests |
| Non-Silk scripts | ~40,000 lines of TS/JS/sh/ps1/py around a self-hosted compiler | Port to `ci` tasks and tests; keep only what Silk cannot run |
| Unwired or drifting checks | A test-time checker no job ran; a skill documenting a 2 s limit the script set at 3 s | Wire it or delete it; keep docs and code in one change |

## Non-Silk code

A script in TypeScript, JavaScript, shell, Python, or PowerShell stays only when it must:

- it ships to users and runs before Silk exists (`install.sh`, `install.ps1`) or is the JavaScript
  host shipped in `stdlib/host`;
- it bootstraps what Silk needs to run at all (the LLVM installers, the seed's digest check);
- it is an independent oracle whose value is that it is not Silk (the compression fixtures from
  liblzma, Brotli, GNU tar, and Info-ZIP), and its outputs are committed.

Everything else is a `ci` task or test. Workflow `run:` blocks stay one-line invocations of a task;
logic in YAML is an offense of the same kind.

## Caching and LOUD GAPS

- A cached step's key names every input: the compiler-under-test digest, the sources and every file
  they splice or import, the standard-library digest, the Clang digest, the target and profile, and
  the harness source. Never restore by prefix a result that judges correctness.
- Every deferral stays a structured `Unsupported` or not-checked result with its reason. Never turn
  a deferred demand into success, an assertion-free return, an unreported skip, or a boolean that
  looks like proof. An unsupported case is never a pass; keep pinned track cases required.
- Record unexamined scope as not checked in the handoff.

## Evidence before edits

Keep discovery read-only. Measure before cutting: job and step durations come from
`gh api repos/silk-lang/silk/actions/runs/<id>/jobs`, per-case timings from the corpus task's
output, per-test timings from `silk test`. For each deletion or consolidation, record the exact
check, the failure it detects, its production callers, the stronger remaining proof and its tier
(or why the contract is obsolete), the time saved, the risk, and the focused check you ran.
Suspicious patterns are candidates, not verdicts.

Retain independent semantics, lifecycle and provider replacement, diagnostics, query reuse and
invalidation, sealed `Intrinsic` boundaries, service/interface separation, ABI and target contracts.
A baseline failure may be a product defect: do not delete a valid assertion to hide it.

## Verification

Use a native compiler (an installed `silk`, or N1 as `selfhost.yml` builds it) and the pinned seed
for `ci` tasks. From the repository root:

```sh
silk test compiler/src/semantic/SemanticStaticCases.silk -o /tmp/selfhost-tests --stdlib stdlib --no-cache > /tmp/selfhost-tests.log
"$SILK_SEED" task --manifest-path ci/silk.toml --stdlib stdlib test-times /tmp/selfhost-tests.log [more logs]
```

Check the test command's exit status before reading the timing result. Local timings are
diagnostic; Linux CI is the budget authority. For corpus work, run the `ci` corpus task with
`SILK_COMPILER` naming the compiler under test and a case selection. Do not rebuild compilers or
rerun the CI-covered suite as handoff ceremony.

## Hand off

Follow the repository workflow: reuse the task's PR, finish edits before the final push, and use CI
on that exact head as the completion guard. Report retained proof owners, removed duplication,
seconds saved per job and on the critical path, controls and checks actually run, structured gaps
and not-checked scope, and the PR and CI state.
