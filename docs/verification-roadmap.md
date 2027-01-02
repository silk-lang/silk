# Silk prover reliability plan

The goal is to make a wrong proof easier to detect, identify which claims
Silk can verify and show where a proof still relies on assumptions. The
[validation guide](verification-validation.md) explains how to run the
checks. The [handoff](verification-handoff.md) tracks remaining work.

## Deciding whether to rely on a result

For the most evidence available in a single run, use the same target,
configuration and entry point as the build. For a project rooted at
`src` the command is

```sh
silk verify --audit --check-solver --no-cache --timings --root src src/main.silk
```

Check which modules and callers are in scope. A successful audit still
depends on the [program assumptions](verification.md#what-a-proof-takes-for-granted)
and the [parts of the checker that remain trusted](proof-certificates.md).
Silk compares generated clause tokens with the source and checks marker
correspondence through parsing and SSA lowering. Some integer operands
and pattern guards have additional checks. General expression semantics
and name resolution remain open.

| Result | What to do with the claim |
| --- | --- |
| `proved` | Use it for the checked configuration only if the documented assumptions apply. |
| `partial` | Use it only for calls that return. Establish termination separately. |
| `conditional` | Identify and verify the named dependencies before relying on it. |
| `unknown` or `not checked` | Treat the claim as open. A larger budget helps only when work ran out. |
| `failed` | Reproduce the reported input against the implementation and the intended contract. |

An ordinary verification can exit successfully with partial proofs.
Use the audit when termination and caller coverage are required.
If an independent comparison disagrees, keep the example and resolve
the disagreement before using the affected result.

## What would establish soundness?

Fix the target, build options, loaded code and contracts. Assume the
[documented program conditions](verification.md#what-a-proof-takes-for-granted).
The general proof concerns execution of the lowered program before
optimization. For each legal entry state it should rule out the
[specified failures](verification.md#what-is-checked-besides-the-clauses)
and establish every applicable postcondition at return. For a full
proof it must also establish termination under the stated assumptions.
A separate argument must connect the source and its contracts to this
program. Machine code adds the backend and runtime to the trusted parts.

One way to establish the returning case is to take a concrete execution
up to its first failure or incorrect return. Show by induction on its
steps that some valuation of the symbolic state represents this prefix.
Each join must retain the incoming state. Each loop summary must include
the first iteration and be closed under the body. Each call summary
must admit all allowed results and writes. Every fact used to discard
a path must hold for the concrete state on that path.

The first error would then satisfy a recorded violation under the path
and its facts. If every such error contributes a disjunct to the checked
question and a validated refutation rules out the whole disjunction,
there can be no such execution. A reachable example only demonstrates
consistency. It cannot prove the induction step. Termination also needs
a well-founded decrease on every potentially repeating path.

| Part of this argument | Evidence available | Work still needed |
| --- | --- | --- |
| Source to program | Clause tokens, typed markers, selected operands and guards | General binding, computed payload expressions and correspondence of function bodies |
| Execution prefixes | Integer, branch, join and memory comparisons | Completeness of the states, call effects, alias assumptions and loop summaries |
| First error to violation | Clause records and a combined query | Independent coverage of all required checks and the facts they use |
| Refutation | Original-question replay and SAT certificates | Justify the full translation to circuits and their clauses, and account for the checker implementation |
| Termination | Loop measures and conservative results for cycles | Establish that all repeating paths and call targets are covered |

These are open proof obligations for the general verifier. For the
[standalone byte fragment](verification-validation.md#checking-a-byte-function-from-source),
direct evaluation gives a separate argument for each accepted file.
All expressions in that fragment terminate and every legal input is
examined. This conclusion depends on the small evaluator and its stated
semantics. It does not extend to a caller outside the file.

## Regression baseline

The original baseline at `7dee5ff89` had 30 open questions out of 65. After
the local memory improvements at `e1db092bf` there were 28. The updated
suite closes seven more of the original questions and adds five cross-target
checks. A regression for a false proof involving a widened quotient brings
the total to 71. **21 of 71 remain open, with zero regressions.** A question is one row
in the [gap table](../tools/verify/gaps/expected.tsv). It can test several
claims. This count measures the chosen examples, not a probability of correctness.

## 1. Locate the cause of an undecided result

The audit points to the first call whose behavior a proof has to assume.
It names known callees and distinguishes calls through unknown targets.
That diagnostic change preserved all 634 original audit verdicts. A clause
containing a loop now explains its separate evaluation limit. The false
example in `prove_loop_in_clause.silk` still fails.

In 27 proofs the first indirect call was at
[`AllocRef.realloc`](../stdlib/mem/allocator.silk#L141). With a known
allocator copied into an interface, Silk proved its expected result and
refuted its opposite. With an allocator supplied by the caller, Silk had
no basis for choosing a method. The runtime regression checks both known
and unknown dispatch. All 27 sites remain visible. To resolve them, the
caller must supply evidence about the implementation or its behavior.

## 2. Track private state across calls

* Integer atomics on private local storage preserve what is known about
  the value. Shared storage can change, so it retains the conservative model.
* Distinct, live, nonempty local objects have different addresses. Checks
  cover ended lifetimes, empty objects, shared input and one-past addresses.
* A large value passed indirectly has private storage. The pointers inside
  it can still refer to other objects. Repeated borrows require evidence
  that the receiver does not keep the address. The verifier forgets values
  the callee can change. The test that stores the borrow leaves the caller
  conditional. Opaque, nested and guarded borrows remain conservative.
* The repeated-call, slice-loop and result-returning service cases prove for
  Linux x86-64, Windows x86-64 and wasm64. These are target-specific proofs
  run on Linux. They do not exercise native Windows or WebAssembly execution.

## 3. Extend arithmetic and value handling

The [arithmetic checks](verification-arithmetic.md) cover signed intervals,
ordered products, quotient and remainder identities and parity. Eleven more
claims across the three focused fixtures prove. Eight overflow controls
must produce counterexamples. The false `wrongSum` still returns unknown.

A nested payload gets its type facts only when **all** its enclosing tags
select it. Each tag carries its own width. Boolean arrays can use the
remaining space in the 96-leaf description. Tests cover eight, nine and
seventeen elements, a nested option and inactive bytes reused for integers.
All three targets above prove six valid claims and refute three false ones.
Wasm32 addresses, floating-point expressions
and general multiplication from partial products remain separate limitations.

### Budget measurements

These are single Linux runs using `--jobs 1 --no-cache --timings`. Each
cell gives the number proved, process CPU seconds and peak resident memory
in MiB. CPU time and memory come from `wait4`. Other jobs shared the host.
The default is 600,000 units per question. Reproduce with
`--root stdlib stdlib/text/scan.silk` and the indicated target or with
`tools/verify/gaps/slow_small_questions.silk` on Linux.

| Proofs | Default | 5 million | 10 million |
|---|---|---|---|
| Windows scanner before modeling the copy | 24/31 · 1.62 s · 32.8 | 31/31 · 3.52 s · 34.8 | 31/31 · 3.87 s · 34.8 |
| Windows scanner after | 31/31 · 1.20 s · 28.8 | 31/31 · 4.07 s · 28.9 | 31/31 · 4.11 s · 28.7 |
| wasm64 scanner before | 24/31 · 1.90 s · 33.0 | 31/31 · 4.30 s · 35.0 | 31/31 · 4.28 s · 35.0 |
| wasm64 scanner after | 31/31 · 1.24 s · 29.2 | 31/31 · 3.24 s · 29.0 | 31/31 · 3.54 s · 28.9 |
| Small questions after | 2/7 · 0.75 s · 36.7 | 6/7 · 6.47 s · 45.0 | 6/7 · 5.49 s · 44.6 |

Before the copy change, five scanner proofs were unknown and two depended
on them. All 31 now prove at the default on Linux, macOS, Windows and wasm64.
For the small questions a larger budget also proves `lowest`, `quotient`,
`digits` and the caller `uses`. The false claim fails at every budget.
The default remains unchanged.

## 4. Test what the specifications promise

The [review of all 79 original survivors](verification-mutations.md)
separates 30 edits now refuted by a proof, three that now leave obligations
undecided, 12 caught by native tests, 30 judged equivalent in context and
four that need additional platform evidence. A proof that becomes unknown
is a warning. Only a failed proof establishes a counterexample.

### Strict Linux audit

Run `silk verify --audit --jobs 2 --no-cache --timings --stdlib stdlib --root stdlib stdlib/tests.silk`.
Exit status 3 preserves unresolved questions. Counts group verdicts by
proof goal, so repeated diagnostics do not inflate them.

| Scope | Proved | Partial | Conditional | Unknown |
|---|---:|---:|---:|---:|
| Original 110 contracts | 69 | 0 | 4 | 37 |
| Same contracts after | 69 | 0 | 6 | 35 |
| 17 additional contracts | 8 | 0 | 0 | 9 |
| All 127 contracts after | 77 | 0 | 6 | 44 |
| Original 524 callers, before and after | 8 | 6 | 19 | 491 |
| All 525 callers after | 8 | 6 | 20 | 491 |

Comparing the timing rows by printed goal and multiplicity, only the
blocking implementations of `Io.writeStdout` and `Io.writeStderr` changed
from unknown to conditional. Both rely on a helper the audit cannot fully
verify. No previously proved goal disappeared. All 652 audit verdicts agreed between one worker on the bootstrapped
build and two workers on the preceding build. The audit checked 157 SAT
refutations and rejected none. There were 394 first-call notes, 39 with
named callees and 355 for indirect calls. These are separate from verdicts.

## 5. Independently check the proof path

The [finite and translation checks](verification-validation.md#what-independent-evidence-means)
compare native outputs, verifier results, witnesses and complete sets of
violating inputs. A controlled translation error changed the set without
changing the final verdict or invalidating its witness. The new check caught
it. A word-level error produced four incorrect proofs even though the exported
questions were correct. Two more controls cover signed ordering and XOR.
These checks complement the [SAT checker](proof-certificates.md), which
checks evidence after translation.

### Target limits

Outside the release pair, full library runs with the default budget
still exited 3. The entry selects different implementations on each target.
These totals cannot be interpreted as a common set of proofs.

| Target and version | Proved | Partial | Conditional | Unknown | Unchecked |
|---|---:|---:|---:|---:|---:|
| Windows x86-64 before | 65 | 28 | 4 | 11 | 0 |
| Windows x86-64 after | 88 | 21 | 3 | 13 | 0 |
| wasm64 before | 63 | 7 | 2 | 2 | 2 |
| wasm64 after | 78 | 7 | 0 | 0 | 1 |

Four Windows implementations of `Io.readFd` went from partial to unknown.
A caller may now lend the buffer again after a call, so Silk must check
that the implementation does not keep the address. The current analysis
cannot establish that for these implementations. Do not treat the old
partial proofs as evidence of that property. The wasm64 entry lacks a
concrete type for `binarySearchBy`. Neither target lost a full proof.

### Validation results

The release checks used one Linux x86-64 host. They proved 88 library
contracts on both release targets. Another 39 on Linux and 38 on macOS
arm64 were partial, meaning they hold when the function returns. Each
target proved all 38 compiler contracts and three dependencies at a budget
of 30 million. Across both targets, the SAT checker accepted 270
refutations and rejected none. All nine verifier regressions passed.
The native suites passed 16 endian tests and 29 effects tests. The runtime
case checked separate output destinations on Direct and LLVM.

The PR, release, nightly and weekly profiles used seed `171027`. The
pinned bootstrap compiler now accepts the guard reader. Two successive
Direct builds of `78f8c241a` were byte-identical. The profiles on that
binary used 15 seconds per randomized tool, allowing started batches to
finish. The earlier binary built from `73c7500b9` used 60 seconds.
Only declaration order changed between these compiler revisions. The
standalone nightly checks used the same binaries as their respective
weekly checks. Their checkout IDs reflect the subsequent declaration
move and a change to the timeout diagnostic in the Python tools.

* The weekly check on the bootstrapped build compared 2,235 exported
  questions against Z3. There were **zero contradictions**. One or both
  solvers left 254 questions undecided. Silk alone initially ruled out a
  counterexample on 57 of them. Replaying those inputs with cvc5 1.5.0
  and a one-second solver limit confirmed 11 more. The remaining 46 lack
  independent confirmation in this replay. One input exceeded the solver
  time limit during processing and remained open on a separate run with
  a six-second process limit.
* The same run checked 1,174 rewritten terms. Z3 confirmed 1,170 and
  left four open. Across the saved nightly and weekly reports cvc5
  confirmed all nine distinct open rewrite inputs at 15 seconds each.
  These are samples of the implementation. They leave a general proof of
  the word-level rules and source translation open.
* An extended run with seed `812711` tested 23,506 generated contracts and
  compared 840 answers with and without the cache. It reported no
  discrepancies. A separate check at `--budget 6000000` found no
  disagreements in 660 generated arithmetic contracts, with 52 undecided.
* The revised mutation sample caught 189 of 237 edits, leaving 48
  survivors. An early run timed out on one edit while several suites
  were running. Two reruns of the same seed agreed with zero timeouts.
  The sample changed after the `readSize` extraction. The original 79
  edits are accounted for individually in the [review](verification-mutations.md).

GitHub did not list the verifier workflow on the default branch. These
results are local. Run the hosted profiles once the workflow is registered.

## Callback evidence

The callback cases in `tools/verify/gaps/proof_callee_divides_by_zero.silk`
separate five ways a caller could lose the function it supplies. Before
revision 22 all five callers passed even with `--check-solver`. Four now
report division by zero through a slice, constant backing data, a nested
reference and a typed pointer field. The indexed call with nine branches
reports `unknown`. The matching slice cases in `proof_callee_ok.silk` prove
the actual return value. Revision 22 invalidates earlier verdicts.

Revision 23 also retains the type of a returned callback on the function
body. The verifier tests include a non-null function pointer and a slice
returned by a helper whose contract ignores the result. Both calls with a
zero divisor now fail on concrete replay. The call with divisor one proves
a positive result across both possible callbacks. Changing the helper's
body must invalidate its callers' cached proofs.

Revision 24 separates the alternatives of a small indirect call. If a
known callback fails, the caller can show a witness even alongside an
unknown callback. If a reachable alternative lacks a body, the caller
stays unknown. For a local array, Silk has to prove the index picks an
initialized entry before it can rule out the unknown alternative.

Revision 25 checks the callback argument before relying on a helper's
contract. In `maybeMissing`, only one branch supplies a function, and
Silk now identifies the other branch as a failing input. The helper in
`absent` checks for that case and returns 7, which Silk proves. In
`throughTable`, the caller passes an indexed entry from a table of 257
functions. Every entry is non-null, yet the first divides by zero.
Silk reports `unknown` when it cannot identify the selected entry.

These examples exercise how Silk constructs the obligations before the
solver sees them. A successful solver replay alone cannot establish that
every relevant call generated an obligation. Use `--audit` to expose
assumptions about calls with no known body.

## Checking the proof steps

The widened quotient regression showed why a solver can give a correct
answer to the wrong question. A separate termination regression involved
calls without a known implementation. These now remain partial even when
the missing target is reached through another interface. Earlier proof
and report caches are invalidated by revision 21.

The table records Linux x86-64 runs at `0c10fdad3`. Use `silk verify
--check-solver --no-cache --timings --stdlib stdlib --root ROOT --budget N ENTRY`.
The library entry is `stdlib/tests.silk` and the compiler entry is
`compiler/src/main.silk`. Each root is the directory containing the entry.

| Entry | Budget | Proved | Partial | Conditional | Unknown | Solver replays checked / incomplete | Integer comparisons confirmed / unconfirmed |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Library | 4,000,000 | 72 | 20 | 15 | 20 | 860 / 73 | 9,872 / 5,964 |
| Compiler | 30,000,000 | 32 | 0 | 0 | 6 | 138 / 24 | 4,661 / 1,273 |

Both runs returned status 3. The compiler also proved three dependencies.
Neither run reported a disagreement or a rejected SAT refutation. The
integer count groups all comparisons for one goal together. One expensive
comparison can leave a whole group unconfirmed. Of the 20 unknown library
contracts, 18 have incomplete integer checks and six have incomplete
solver replays, with four in both groups. The 15 conditional results
depend on other proofs.

The compiler's remaining six are `foldsDivision32`, `foldsExactly32`,
`foldsSignedHighHalf`, `encodeLogicalImm`, `checkedAlignUp` and
`allocFrameBytes`. A successful ordinary verification of these functions
does not supply the missing evidence. See [proof certificates](proof-certificates.md)
for the exact scope of each check.

The circuit test in `blast.silk` fixes both inputs to every possible pair
at widths one through four. It checks all primitive operations against
term evaluation, then requires a checked refutation for each opposite
output bit. This examines 340 input pairs. Larger widths, the correctness
of the reference semantics and the instructions selected by symbolic
execution require separate evidence.

### Caller coverage under both checks

A separate Linux run using the **default budget** and both checks returned
status 3. This includes uncontracted callers and rejects assumptions about
unknown calls or raw pointers. It is a different scope from the table above.

```sh
"$silk" verify --audit --check-solver --no-cache --timings --stdlib stdlib --root stdlib stdlib/tests.silk
```

| Scope | Proved | Partial | Conditional | Unknown |
| --- | ---: | ---: | ---: | ---: |
| 127 contracts | 51 | 0 | 8 | 68 |
| 525 callers | 5 | 6 | 18 | 496 |

The run checked 2,348 original refutations and left 3,088 replays
incomplete. No solver disagreements or rejected SAT refutations were
reported. Of the goals, 271 had incomplete integer comparisons. More
solver time alone cannot resolve unknown call behavior or establish
the validity of a raw pointer.

### Independent replay of the library questions

For the library run with a budget of four million and no caller audit,
the integer comparison export produced
1,551 questions, including 127 comparisons. Z3 confirmed 966 of the 969
refutations. cvc5 confirmed the other three, in `lowerBoundBy<Wait>`,
`upperBoundBy<u32>` and `checkedAlignUpU64`. Neither solver supplied a
conflicting answer. The run still had 101 questions undecided by Silk,
and 158 satisfiable answers from Silk that Z3 did not independently
confirm in its short time limit. These numbers concern the exported
formulas only. They do not change the verdicts above.

```sh
python3 tools/verify/compare_z3.py "$silk" stdlib/tests.silk --root stdlib --budget 4000000 --check-solver --confirm-unsat -j 2 --z3-ms 1200 --out build/checked-library
```

For `compiler/src/main.silk` with `--root compiler/src --budget 30000000`,
the same comparison produced 245 questions. Of 175 Silk refutations, Z3
confirmed 170 within the short limit and cvc5 confirmed four more.
`--confirm-unsat` returned status 3 for the remaining question, number
seven of `backend.aarch64_encode.encodeLogicalImm`. Running
`z3 -T:60` on that saved query returned `unsat`. Silk left 28 other
questions open, 19 of which Z3 answered and nine of which both solvers
left open. Resolving one refutation does not settle the rest of a contract.

The [translation check](verification-validation.md#checking-source-translation-and-word-level-answers)
also compares complete sets of counterexamples for two ways to update
and read a local array and for an indexed call that writes through a
reference. With the later byte assembly probe and arithmetic this
checks 24 contracts over every byte pair and contains 328 violating rows.

### Evidence for branch joins

With the [join checks](proof-certificates.md#checking-branch-joins) added
after `0fb025db8`, the library at 4,000,000 units retained the verdicts
in the table. Silk confirmed 5,283 branch comparisons and left 2,465
unconfirmed. No comparison reported a disagreement. These are counts of
individual comparisons grouped by goal, including identities.

As a control, a private build selected the opposite guard when two
complementary paths met. For byte `x < 2`, a function returning one at
zero and zero otherwise incorrectly proved `result == x` in that build.
With `--check-solver` the same build returned `unknown`. Silk and Z3 each
found an assignment violating the join equations. The unchanged build
reported the contract failure.

Extending the check to splits, assumptions and shortcuts after
`1e9669885` confirmed 15,164 path and value comparisons and left 8,633
unconfirmed on the same library run. The contract totals stayed the
same. In a second control the claim was `result == 0`. Discarding the
first branch hid the failure at zero, so there was no join to check.
The split check caught the missing input and withheld the proof.

### Rechecking proposed proofs

With the [combined obligation check](proof-certificates.md#checking-every-recorded-obligation-of-a-proposed-proof)
added after `518cc7044`, the same library run confirmed 513 obligations
and left 80 unconfirmed in seven functions. The total was 63 proved,
20 partial, 17 conditional and 27 unknown. Five functions in
`std.text.scan` and two in `std.simd.bytes` ran out of work on the
combined question. This held back seven proofs and affected two callers.
No combined check found a violation. Separate runs at 30,000,000 units
with `--filter std.text.scan.` and `--filter std.simd.bytes.` confirmed
all 74 and 64 obligations respectively. All 17 selected contracts and
one dependency proved with no checks left open.

### Consistency of final assumptions

Checking the [entry and return model](proof-certificates.md#checking-that-a-proposed-proof-has-a-possible-execution)
after `6fe30e4b4` confirmed all 121 proposed models before dependencies
and other evidence were taken into account. The library verdicts at
4,000,000 units were unchanged. As a control, a private build added a
contradictory fact after checking entry. For a byte function returning
its input, this let the ordinary run prove `result == 0`. Both paths
were unconditional. The checked build withheld the proof, and Z3
confirmed that the final facts have no model.

### Independent checks of the combined questions

At the combined obligation checkpoint the library exported 1,798
questions including 1,208 refutations. Z3 confirmed 1,080 within
1.2 seconds per refutation. cvc5 confirmed 120 more. The strict run
returned status 3 for the remaining eight. Retrying just those eight
with alternate Z3 strategies and longer limits confirmed all eight.
Bitwuzla 0.11.1 independently confirmed the same eight. This accounts
for the refutations in that run only. The results do not resolve
incomplete comparisons or unknown contracts.

### Memory selection

After `e2f53f977` the library run at 4,000,000 units confirmed 34,720
memory comparisons and left 35,394 unconfirmed in five goals. The
contract totals stayed at 63 proved, 20 partial, 17 conditional and 27
unknown. The five incomplete groups were in `waitForFd`, `resizeStorage`,
`MockIo.record` and two ways of checking `MockIo.readFd`. These counts
include comparisons discharged by identity or exact cancellation.

In a private build, exchanging the alternatives of a read through a
memory join let an incorrect array contract pass. The checked build
withheld it. Z3 found the disagreement too. The ten `migrateEntries`
instances provide a separate check on the cancellation rule. Direct
circuit comparison ran out of work for eight even at 30,000,000 units.
With cancellation, Silk confirmed all 4,159 memory comparisons at
4,000,000 units. Bitwuzla separately refuted the full unreduced formula
for each of the ten instances. All ten contracts remain partial because
the verifier has no termination proof for the loop.

Before cancellation was added, the library export contained 2,046
questions. Z3 confirmed 927 refutations and Bitwuzla confirmed the
remaining 395. No answers contradicted each other. One or both solvers
left 434 questions undecided. To repeat the comparison with the current
checker and include the original address equalities, use the following
command after installing `z3-solver` and `bitwuzla` for Python.

```sh
python3 tools/verify/compare_z3.py "$silk" stdlib/tests.silk --root stdlib --budget 4000000 --check-solver --confirm-unsat --fallback bitwuzla -j 2 --z3-ms 300 --out build/checked-memory
```

### Reading parts of a stored value

After `495b6021d`, byte assembly and extraction checks confirmed 48,388
memory comparisons at the same library budget. The other 40,886
comparisons were in groups left open. Contract totals stayed the same.
The ten `migrateEntries` instances now have 5,689 memory comparisons,
all confirmed by Silk and separately checked with Bitwuzla.

The byte probe writes to a selected byte and reads a possibly different
byte from the same word. The final value also depends on the order of
both bytes in a 16-bit load. A private build assembling the bytes in
reverse order incorrectly accepted a contract requiring the reversed
word. In a second control, indexing in four-bit steps let the verifier
prove that reading byte one of the number 16 yields one. The correct
result is zero. The reference comparison caught both discrepancies,
and Z3 confirmed them.

### Including library callers

At `3392324d8`, adding `--audit` to the checked library run included 525
callers. At the default budget 40 of 127 contracts and five callers
proved. With 4,000,000 units 59 contracts and eight callers proved.
Neither run reported a disagreement. In both runs 496 callers remained
unknown. Even the larger run left 2,792 original refutations incomplete.
Two callers, `std.cli.assign` and `std.mem.arena.resetRetainLimitImpl`,
lacked a common entry and return model within budget. Both also assumed
unknown call behavior. More time alone cannot justify that assumption.

### Checking where a branch goes

After `3392324d8`, checking the actual saved successors in the library
at 4,000,000 units confirmed 29,925 branch comparisons. Another 15,529
belonged to groups left open. The 127 contracts yielded 63 proved,
20 partial, 17 conditional and 27 unknown. No comparisons disagreed.

Two private builds illustrate why checking branch conditions alone is
insufficient. One sent both arms to the first block. The other lost a
pending arrival from the work queue. Both incorrectly proved that a
function returning one at zero and zero at one always returns one for
inputs below two. The first failed the destination check. The second
left a reachable state pending at frame exit. Both yielded `unknown`
with checking enabled. The weekly run repeats the first control.

### Checking writes and reads through a copy

After `8c13c8590`, the checked library run at 4,000,000 units confirmed
56,689 memory comparisons and left 47,476 in incomplete groups. The
contract totals stayed the same. In two private builds, dropping a
store to a neighboring byte and reading byte zero instead of byte one
of a copy each led to a false proof. The history and offset checks
withheld those proofs. Z3 confirmed both differences.

The translation test now includes short copies with a variable length.
All 27 test contracts agree with the independent native and Python
calculations, including all 343 violating rows. A separate run of
`fuzz_programs.py --kind memory --seed 415 --batches 12 --jobs 2`
with `--check-solver` added to verification tested 2,021 contracts.
Of 1,409 claims contradicted by sampled execution, Silk refuted 1,218
and left 191 unknown. It accepted none. This sampling cannot rule out
other incorrect proofs.

### Checking instruction order and transferred values

After `7e4af846a`, a private build omitted a call that changed a local
byte from zero to one. Another replaced the return value of the identity
function with zero. Both incorrectly proved the result was always zero.
The instruction and result checks withheld the respective proofs.
The default checked audit of 127 contracts and 525 callers confirmed
268,978 branch comparisons, with 1,987,129 in incomplete groups.
The audit verdict totals matched the previous default run.

### Checking postconditions before simplification

After `706e1339f`, a private build that never recorded an `ensures`
obligation falsely proved that both inputs returned one. The new record
of the postcondition at dispatch preserved the violating input. Another
build silently restricted the precondition from `x < 2` to `x == 0`.
The comparison with the original marker caught the missing case.
Both builds returned `unknown` with checking enabled and Z3 confirmed
the differences. The weekly controls distinguish an index check skipped
during discharge from a postcondition dropped before discharge.

At 4,000,000 units, the library run confirmed 744 obligation checks
and left 93 in incomplete groups, counting both the independent
postcondition records and final list entries. Contract totals stayed
at 63 proved, 20 partial, 17 conditional and 27 unknown. This starts
at a dispatched SSA marker. It leaves the correspondence between
source text and those markers to the compiler.

### Checking source clauses before parsing

Two private builds tested the connection between recognized clauses
and generated contract tokens. One copied `x` in place of `result`,
changing `result == x` into `x == x`. Another captured `y` in place
of `x` in `old(x)`. Without the token check both proved a false claim.
With the check both stopped at the changed clause before proof search.
The same check covers the order of old captures, patterns and missing
or duplicate markers. The parser and SSA lowering still need separate
evidence.

The library export at 4,000,000 units included 121 proposed proofs.
Z3 confirmed 100 combined refutations of potential violations and 120
entry and return models. Bitwuzla confirmed the other 21 refutations
and one model. Seven of the 21 were still open in Silk, so Silk left
the corresponding contracts undecided. These results apply only to
the exported questions, which share the compiler's encoding.

The interface weaving regression now expects the retained result
introduced in `77895f089`. An interface method can return a borrowed
address even when its postcondition never mentions the result.

At the same revision, increasing Silk's budget to 30,000,000 units
settled the seven remaining combined checks. This run found 79 proved,
26 partial, eight conditional and 14 unknown contracts. All obligation,
reachability and branch checks finished. The remaining incomplete
groups involved integer comparisons, memory comparisons and replay.

### Checking the caller's preconditions

A private build treated the requirement `x < 2` as an assumption at
an ordinary call. It then falsely proved that the caller returned
less than two for every byte, even though the callee returns its input.
The independent record of the incoming path and required condition
withheld the caller's proof. Z3 confirmed a violation. The callee's
own proof still held for its stated domain.

Adding those checks to `aedf350df` changed 16 obligation formulas and
16 reachability formulas in the 4,000,000-unit library export. Z3
confirmed all 32 updated answers. The other 210 formulas and their
answers matched the prior export. The same 127 contracts retained
their verdict totals.

### Checking clauses after lowering

In a private build, lowering dropped the last side of a conjunction.
The identity function on bytes then proved `result < 3 && result != 2`
under `x < 3`. The input 2 contradicts that claim. Checking the typed
clauses against the resulting SSA diagnosed the missing marker before
verification. The same check caught an omission in a generic function.

Two more private builds kept the original source and either skipped
parsing the postcondition or put its SSA markers on a branch that never
ran. Both changes let the same incorrect proof through the marker count
check alone. Comparing body tokens with typed markers caught the first.
Checking that ordinary clauses precede returns caught the second.
The [clause checks](proof-certificates.md#checking-typed-clauses-after-ssa-lowering)
describe what remains assumed for pattern clauses and effect results.

### Checking argument order

For a function returning `x`, three private builds each proved
`result == y` for all pairs of bytes. Each swapped the arguments in
a different place. One changed the generated contract call, one
changed how an ordinary helper call prepared its arguments, and one
changed how a function received them. With `--check-solver` all three
returned `unknown`. Z3 confirmed the three discrepancies in the
exported branch comparisons.

Checking all register bits initially disagreed with valid calls on
macOS arm64. Exclusive references can receive fresh symbolic addresses,
and padding in the last register of an aggregate can be cleared on
forwarding. After accounting for both, 66 focused results per target
matched the earlier compiler on Linux x86-64, Windows x86-64, macOS
arm64 and wasm64. This compares verifier results for each target.
It does not test the calling conventions on native hardware.

### Checking what a method returns after a fill or copy

Before proof cache revision 26, the analysis of what an interface
method could retain or return lost the value used by a variable-length
fill and the length of both fills and copies. A method reading a byte
after the write could reveal a bit of a borrowed address. Its explicit
numeric postcondition held, but the interface also promises callers
that the address stays private. Even `--check-solver` accepted the
method and its caller because the analysis never reported that
dependency.

The [interface regression](../tools/verify/gaps/prove_dyn_call_twice.silk)
checks the three cases separately. Each now gives `unknown` and the
caller is `conditional`. A fill independent of the address still proves.
The results agree on Linux and Windows x86-64, macOS arm64 and wasm64.
Revision 26 invalidates earlier cached proofs.

### Checking which array element a method selects

An index can determine a result even when every element is a constant.
Before revision 27, the interface analysis joined the contents of a
local array but lost the dependency on its index. It also lost the
choice of where to store a constant before reading a fixed element.
The [same regression](../tools/verify/gaps/prove_dyn_call_twice.silk)
now checks the read through a helper, a write, their caller and a
control indexed by an ordinary number. Both affected methods changed
from `proved` to `unknown`. The caller became `conditional` and the
control still proves. Revision 27 invalidates earlier cached proofs.

### Checking the returned value independently

With `--check-solver`, the verifier checks whether a plain return
register depends on a modeled input address after the interface analysis
accepts the method. See the [argument and limits](proof-certificates.md).
In a private build with the address analyses from `24f3a88d5`, the
ordinary run accepted all eleven affected methods across the fill,
copy and index examples, including variants with shared references.
The extra check withheld all eleven proofs, left each caller conditional
and accepted all three independent controls. Z3 agreed on the eleven
differences in the exported expressions. This experiment tests a second
way to catch mistakes in the analysis. The two checks still share
the compiler's lowering and memory model.

### Tracking comparisons with zero

Revision 27 treated any comparison with zero as a null check in the
interface analysis. A signed comparison can report the high bit of an
address. A comparison for equality can report whether a single byte
was zero after a partial copy, even when the destination holds a whole
word. Both were accepted. The independent return check caught the
examples that returned the comparison. It missed a branch that wrote to
the receiver without returning any data.

Revision 28 tracks both operands of every comparison in the interface
analysis. This can leave a genuine null check unresolved. In the
separate analysis of what ordinary calls can reveal, only equality
and inequality between two offsets of the same argument cancel the
common base. Signed order can change when an offset crosses the sign
boundary. The [two interface cases](../tools/verify/gaps/prove_dyn_call_twice.silk)
now give `unknown` in both verification modes on Linux and Windows
x86-64, macOS arm64 and wasm64. The proof cache revision prevents
reuse of the earlier results.

### Checking which function runs

Even a call with no arguments can reveal how the function was chosen.
An interface method selected between two functions returning different
constants using a bit of a borrowed address. With revision 28, both the
method and its caller proved. The independent result comparison caught
a returned byte but missed a write to the receiver.

Revision 29 tracks the function operand of an indirect call as a
decision, just as it tracks a branch or switch. The return and write
examples are now `unknown`, the caller is `conditional` and selection
by an ordinary numeric input still proves. Both verification modes agree
on all four targets. The [interface regression](../tools/verify/gaps/prove_dyn_call_twice.silk)
retains the write and the numeric control. The cache revision invalidates
proofs that lacked this check.

### Checking decisions independently

The [expression comparison](proof-certificates.md) also covers branch
conditions, switch case tests and indirect call targets in the method
and the helpers it executes. This covers decisions even if no return
register carries a value. It still relies on the executed paths and
does not establish independence of the final memory state.

In a private build using the analyses from `6a20fd10c`, checked mode
withheld the two proofs involving signed comparisons and the two
involving function selection. In another build the interface analysis
ignored branches and switches. Checked mode caught both writes chosen
by a bit or bits of an address. Z3 agreed on all six differences. The
numeric controls and a comparison of a whole non-null reference with
zero still proved in the private builds.

### Checking writes independently

An address can influence a write even when execution follows a single
path and the method returns nothing. The expression comparison now
includes [selected parts of writes](proof-certificates.md). In a private
build the interface analysis ignored dependencies in writes outside
local slots. The ordinary run proved all three affected methods. The
extra check caught the stored value, the position in an array and the
length of a fill separately. Z3 confirmed all three differences. A
control storing the contents of the referenced byte still proved.

### Checking the value passed to a clause

Marker locations can agree even when the flag is wrong. The loader now
checks [the two incoming edges](proof-certificates.md) of each later
side of a conjunction, the flag used by the next side, Boolean literals
and the direction of direct integer comparisons.

In a private build, replacing a false literal by true or supplying true
in place of both flags on the evaluated edge made four false contracts
prove with the previous checker. The updated loader rejected all four
translations. The unchanged lowering reported all four counterexamples.
Five additional examples with Boolean literals, conjunctions and a
pattern clause agreed on Linux and Windows x86-64, macOS arm64 and
wasm64.

### Checking integer comparison widths and signedness

In a private build the compiler translated a signed `result >= 0` as
an unsigned comparison. The earlier check accepted the relation and
the verifier proved it for all 32-bit inputs. The updated check rejected
the translation. The unmodified compiler gave `-2147483648` as a
counterexample. The [comparison rules](proof-certificates.md) also
cover small integer promotions and bit-precise types up to 128 bits.

### Checking forwarded bit-precise arguments

The register for an `i7` has eight bits. Reconstructing its sign bit
when passing the argument can change the register on inputs outside
the declared type. The old comparison reported that difference even
though every valid argument was passed unchanged. The [new check](proof-certificates.md)
independently extends the original input using the declared width.

For 18 widths from 3 to 128 bits, two signedness choices, an identity
contract and its opposite, checked mode agreed with ordinary mode in
all 288 runs across four targets. This removed 192 spurious differences.
Z3 replayed the branch comparisons before and after the change. Four
Windows cases involving 128-bit vectors were unknown then. In a separate
build that swapped two `i7` arguments, checked mode still detected the
incorrect forwarding and withheld the proof.

### Checking literals at comparisons

In a private build the compiler changed a literal 5 to 6 at a
comparison. Three false contracts then proved with the previous
checker. The new check rejected all three translations, covering a
literal on either side and a comparison inside a conjunction.

An initial rule required the operand to be a direct SSA constant.
That rejected valid 7-bit and 63-bit literals because the compiler
uses shifts to fit them into registers. The [revised rule](proof-certificates.md)
checks whether the shifts preserve the value. Across four targets all
152 results agreed with the unmodified compiler and their expected
outcomes, including 48 intentionally false contracts.

For signed literals a separate private build replaced a negated operand
with 6 in comparisons for inequality. Before the check, all six false
examples proved even with solver replay. Both searches saw the same
incorrect comparison. The checker now rejects all six translations
in both modes, including an incorrect precondition and the minimum
values of `i8` and `i64`. Direct source evaluation also detected each
of the three examples inside the standalone byte grammar.

On the unchanged lowering, the previous and updated checkers agreed
with the expected results for 110 signed and 48 mixed-sign comparisons
per target. The targets were Linux x86-64, Windows x86-64, macOS arm64
and wasm64. Z3 agreed with all 910 exported questions on Linux. That
last comparison checks the formulas after translation.

### Requiring evidence from each worker

In a private build a worker received a zero replay budget despite
`--check-solver`. The previous collector accepted four proofs with
zero reachability models. The [updated collector](proof-certificates.md#accepting-a-worker-result)
reported four unknown results and exited with status 3. The unmodified
worker proved all four with four models, including a contract that only
declares a precondition. Ordinary verification was unchanged.

### Checking the operands of a comparison

A private lowering change replaced the right operand of each equality
with its left operand. The previous checker accepted four false
contracts, including `result == y` for a function returning `x`. The
[new binding check](proof-certificates.md#checking-typed-clauses-after-ssa-lowering)
rejected all four translations. The examples also covered a result
on the right, two parameters and a short-circuit conjunction.

On each of four targets the unmodified lowering produced the expected
32 proofs and 88 counterexamples, including comparisons across all
pairs of signed and unsigned 8-, 16-, 32- and 64-bit types. The check
also passed a generic identity, a parameter borrowed by a helper and a
call following a short-circuit precondition.

### Independent source evaluation for byte functions

The [standalone byte checker](verification-validation.md#checking-a-byte-function-from-source)
can confirm individual claims for a limited class of complete source
files. This gives a second path to the conclusion even when the compiler
and solver agree on an incorrect translation. With the earlier checker
and the repeated-operand change above, Silk reported a proof and the
source checker found 65,280 violations in 65,536 input pairs. With the
normal compiler both reported failure. With a missing worker record,
the source checker withheld confirmation.

A separate native comparison evaluated all byte pairs for 13 functions
covering every allowed relation and bit operation. Both the returned
bytes and the truth of the clauses matched on all 851,968 rows at each
of `-O0` and `-O2`. This validates examples of the implementation. The
argument for an individual claim uses the complete domain of that file.

### Checking the success path of fallible calls

A private build tested the payload byte in place of the status byte.
A function returning `x` on success then appeared to satisfy
`result == 0` because every other value skipped the postcondition.
The previous checker accepted three such proofs. The [updated rule](proof-certificates.md#checking-typed-clauses-after-ssa-lowering)
rejected all three, covering single and paired register results and an
indirect return. With ordinary lowering, 56 cases across four targets
preserved their expected answers, including failures, interruptions,
fallible calls with an interruption path and pattern clauses.

### Checking pattern postconditions

In one private build the compiler exchanged the variant labels in
the switch for a pattern. Three false claims about `.Some`, `.None`
and `.Err` passed. A second build read a payload byte as the tag.
Three false claims again passed. The [pattern check](proof-certificates.md#checking-typed-clauses-after-ssa-lowering)
rejected all six. It also checks the exits from a selected arm so
that an extra branch cannot skip the clause on part of that arm.

With unmodified lowering, 44 cases across four targets preserved the
expected outcomes. They include options, results, a three-way tagged
enum, a plain enum, generic code and a fallible function.

### Checking variant names before lowering

A separate private change altered the numeric cases during parsing,
before SSA lowering. The typed case and switch then agreed on the
wrong variant. The previous checker accepted four false claims. Looking
up the name from the generated tokens in the enum declaration rejected
all four, including a plain enum.

The first version also treated `0 => @cast<u8>(0)` inside a normal
match as the start of a pattern postcondition. Only verification markers
now trigger pattern parsing. All 60 cases across four targets agreed
with the expected outcomes, including this ordinary match and signed
and unsigned enums with nonconsecutive labels.

### Counting refutations before replay

Disabling just the replay of original questions in a private build
left a proof of the byte minimum with three checked obligations and
a reachability model. The previous collector accepted it with zero
replays. The independent count identified one missing replay and the
collector returned `unknown`. Four other contracts legitimately needed
zero replays and still proved. Ordinary mode was unchanged.

### Keeping solver mismatches local to a proof

A private build simulated the solver reporting a mismatch while
checking a byte minimum. Previously, this internal count could change
without affecting the final proof. In both ordinary and checked modes
the new build reported the minimum as unknown, its caller as conditional
and a separate identity as proved, all on one worker. A second run
rechecked the minimum and preserved the caller's dependency even
when the caller's own work came from the cache. Revision 30 invalidates
earlier proofs and reports which lacked this check.

### Checking wide enum postconditions

The initial guard check required a single switch to dominate all
normal returns. That rejected valid plain enums with a 128-bit tag.
The checker now recognizes the two forms of [wide guard](proof-certificates.md)
and uses their first comparison to check path coverage. It still
requires a direct load, so a tag assembled from multiple loads lies
outside this check.

Across four targets, 64 true cases proved and 64 false ones failed.
These included negative labels and values differing only in their high
half. The 16 remaining Windows cases stayed unknown because of a vector
return. A separate build changed signed extension to zero extension and
changed a high bit in direct comparisons. The checker before the initial
guard check accepted three false claims in that build. The current
checker detected all three translation errors.

### Matching a pattern binding to its field

For `.Pair(_, b)`, the second field is the first named binding.
The checker uses the source positions to recover the intended field
from the declaration and layout. It then checks the address used in
the selected arm and traces direct integer comparisons through the
binding's slot.

Three private compiler changes demonstrated different ways to lose
this correspondence. Moving the address back one byte produced five
incorrect proofs. Reusing the first slot for both fields produced two.
Giving both the typed case and its lowering the first field's offset
produced two more. The new checks rejected all nine. Ten ordinary
contracts, including skipped and aligned fields, gave eight proofs
and two expected failures on each of four targets.

### Passing arguments to the function under proof

A private change to the wrapper generator passed the second parameter
twice. Ordinary verification proved five incorrect claims. The existing
comparison in `--check-solver` returned unknown for each one. The
[check of the lowered call](proof-certificates.md) now stops all five
in both modes, before execution. They cover Boolean inputs, a hidden
return address, a precondition and a split conjunction. A further
120 integer contracts on each of four targets retained their expected
outcomes, with 32 proofs and 88 failures per target.

### Preserving calls of parameterless constant functions

An ordinary `const fn` returning `3` with a postcondition of
`result == 3` was rejected during clause checking. The compiler
had replaced its call with the answer. During verification the parser
now leaves that call in the wrapper for the prover. The same function
with `result == 4` fails on its postcondition. A matrix of five
contracts on four targets gave the expected 48 proofs and 32 failures
across plain, checked and two cache-enabled runs. Uses that require a
compile-time value still use constant evaluation.

### Checking the high half of unsigned products

The independent integer comparison for `std.num.checkedMulU64` ran
out of work at a budget of 30 million when it used division. Checking
the upper half of the exact product confirmed all 20 integer operations
even at the default budget. The full proof still required more work.
At four million, Silk confirmed both original refutations, all four
obligations and the common entry and return model. Bitwuzla agreed on
the six exported unsatisfiable questions and the reachable case.
This comparison starts at the exported formulas and shares their
translation from the source.

### Accounting for incomplete replays

At revision `e82dcc8f8` the checked library run with a budget of
30 million had 31 incomplete replays. Repeating the affected questions
with per-query diagnostics showed three unfinished searches. Another
28 queries had no remaining allowance to start. They were spread across
`alignUpU64`, `checkedAlignUpU64` and `capacityFor`.

At the default budget the new high-half check and path-first replay
moved three contracts from unknown to proved. They were `checkedMulU64`,
`nextPow2AtLeast` and `delimiterStops`. No other contract changed status.
The export contained 2,158 questions. Its 731 confirmed and 378 incomplete
original replays matched the report. The export reader rejected seven
deliberately altered records covering omissions, duplicates, inconsistent
answers, budgets, work and labels. These checks verify the accounting.
They do not independently establish the truth of every answer.

For the three newly proved contracts, Z3 agreed on all 42 exported
questions, including the 22 original replays. At 30 million units only
`checkedMulU64` changed status compared with `e82dcc8f8`, from unknown
to proved. Of 127 contracts, 80 were proved, 26 partial, eight conditional
and 13 unknown. The same 31 replays remained incomplete.

### Signed byte contracts and reported examples

The standalone source checker covers homogeneous `i8` functions as
well as `u8`. The signed comparison exercised 15 functions over every
pair, including all six relations, negative constants and each bit
operation. The unsigned comparison exercised 13 functions. At both
`-O0` and `-O2` the native results and postcondition values matched all
983,040 signed and 851,968 unsigned evaluations. Report checks included
a contract with two separate failing examples, a zero-argument function
and a precondition admitting only −128. These are examples of the
[finite argument](verification-validation.md#checking-a-byte-function-from-source).
They leave general source translation and execution outside this
fragment open.

### Passing private copies through methods

The [interface fixture](../tools/verify/gaps/prove_dyn_call_twice.silk)
now distinguishes returning a slice length through a helper from
returning its address. The address previously contributed to both
answers on Windows x86-64 and wasm64. The default target row runs
with `--check-solver` and also covers an aggregate with an exclusive
reference on Linux x86-64.

A focused comparison placed an address in each of six fields in turn and
returned each field through a helper. Together with nine slice cases,
33 examples proved and all 12 address-dependent examples remained
unknown on Linux x86-64, macOS arm64, Windows x86-64 and wasm64 in both
modes. Four Windows implementations of `Io.readFd` remain open.

Before the input check, Silk and Z3 both reported a difference for
`InStruct.take` on Linux. The executor had treated its setup of the
incoming reference as an externally visible write. After checking the
stored input against the [entry rule](proof-certificates.md), all 20
comparisons for the method passed and the caller proved. Z3 agreed on
all 395 questions from the focused comparison and the interface fixture.

In a private build that stored the previous input instead of the new
base, the check withheld all four test results. In a separate build
with the static check for a visible borrowed field omitted, the dynamic
comparisons still detected both storing and returning its address.
The independent solver confirmed all six differences.

### Passing a borrowed address to outside code

A method passed a local byte's address to an external function. The
caller then lent the same byte again. The direct sequence was unknown
but both the method and its caller proved through an interface.
The implementation now has to rule out later use of the address by
external code. In [the shared interface fixture](../tools/verify/gaps/prove_dyn_call_twice.silk)
a helper passes the address to a project declaration with the same
name and signature as a system read. The method is unknown and its
caller conditional on Linux, Windows and wasm64.

On Linux x86-64, macOS arm64, Windows x86-64 and wasm64, six variants
passing the receiver, a pointer in a local, a number made from an
address, a pointer through two helpers, a slice element or a pointer
behind another pointer remained unknown. Passing only the byte or
the address of a private copy proved on each target. Z3 agreed on
173 questions from the direct comparison and shared fixture.

The synchronous I/O premise participates in both the report key and
the per-function proof key. Before the report key changed, switching
a project to a target with a library could reuse a partial result from
the default target. Across 27 runs alternating the default target,
a C definition of `read` and a library option, both cache modes agreed
with fresh checked runs. Only the default target retained the partial
I/O result. The other two left the implementation unknown.

With `--check-solver`, the executor also compares actual arguments of
unknown calls independently of the retention summary. In a private
build omitting the new retention test, the comparison caught the
original example on all four targets. The checked outcomes matched
the intact build on all 42 contracts per target. Z3 confirmed six
differences on Linux in the altered build and agreed on all 201
questions in the intact build. The comparison cannot see through
a helper represented only by a contract. On the Linux library at the
default budget, the added observations confirmed 144 more comparisons
with the same outcomes. There were 43 proved, 21 partial, 15 conditional
and 49 unknown.

### Checking interface receivers and default methods

An ambient default takes no receiver and has no method table. Using
table presence to decide whether to check the interface promise let
one default send a borrowed address to external code and another
return it as a number. Both proved even with `--check-solver`. Silk now
checks the promise in both cases. A caller that lent the same byte
twice became conditional. A default writing through the reference
still proved.

The [forwarding check](proof-certificates.md) also compares the
receiver and integer registers across the interface contract. A
private build substituted a zero receiver or a different integer
after dispatch. Ten of eleven cases were changed, leaving a
parameterless default alone. All ten differences were detected on
Linux x86-64, macOS arm64, Windows x86-64 and wasm64. Z3 confirmed
all ten on Linux and agreed on all 254 questions from the intact
build. Across 50 contracts per target in both modes, the only
outcomes that changed were the affected defaults and their callers.
The Linux library gained 70 confirmed comparisons at the default
budget with unchanged outcomes.

### Checking method selection against the typed interface

Two methods had the same signature, returned different constants and
were implemented in reverse order. With a deliberately false clause
on the second method, the intact compiler found the failure. Two
private builds instead read the first slot or placed the first symbol
in the second slot. Before checking the [call and table](proof-certificates.md)
against the typed declarations, each change caused all three contracts
to prove even with solver replay. Both changes now stop verification
before a proof is reported.

This comparison covered ordinary and checked runs on Linux x86-64,
macOS arm64, Windows x86-64 and wasm64. The correct contracts passed
both in one module and with the interface imported from another.
Z3 agreed on all 230 questions in the focused comparison.

### Checking the method named at a call

A separate compiler build selected `low` for a call to `high`, changing
both the table slot and the contract name. The older checks agreed
with each other and proved a false result for the caller, including
with solver replay. The [new comparison](proof-certificates.md)
uses the identifier preserved at parsing and checks both loads from
the interface value. The changed call now stops verification. So do
two other edits that replace the receiver with the table pointer or
omit the announcement.

All three edits were detected in ordinary and checked runs targeting
Linux x86-64, macOS arm64, Windows x86-64 and wasm64. The intact
compiler kept the same outcomes for 62 contracts per target, including
nested calls, qualified names, large results, ambient defaults and an
imported interface. Z3 agreed on all 333 emitted questions. The Linux
library also kept every checked outcome at the default budget.

### Checking the construction of an interface value

Two types implemented the same method, one returning 1 and the other
2. In a private build that swapped the tables during conversion, the
previous verifier proved that the first object returned 2, even with
solver replay. The [conversion check](proof-certificates.md) now
rejects that build before reporting a proof. It also detects a store
of the output slot in place of the object and a copy of just one word
when converting a mutable interface reference to a shared one.

Both modes detected all three edits on Linux x86-64, macOS arm64,
Windows x86-64 and wasm64. The intact builds agreed on 68 contracts
per target, including conversions using imported implementations.
Z3 agreed with Silk on all 363 questions in the focused comparison.

### Distinguishing the fields of different arguments

On Windows and wasm64, combining a slice length with the first word
of another argument could make the slice address appear in the result.
The [analysis](proof-certificates.md) now keeps the two sets of byte
offsets separate. The [shared case](../tools/verify/gaps/prove_dyn_call_twice.silk)
combines the length returned by a helper with a different input.

A comparison placed a reference in each of four words in each of two
inputs. All 16 combinations reading only numbers proved, up from eight.
All 32 variants that used either address stayed unknown. Both modes
agreed on these results for Linux x86-64, macOS arm64, Windows x86-64
and wasm64. Z3 agreed on all 436 questions across the focused examples.
In the ordinary Windows library run `MockIo.readFd` now satisfies the
interface contract on return. Termination remains open. With
`--check-solver` the same case remains unknown at the default budget
because integer and memory comparisons are incomplete. Three more
implementations pass the buffer through the Windows runtime and
remain unknown in both modes.

### Inspecting copied bytes in interface methods

The ordinary analysis already rejected a method copying a borrowed
address into an output buffer. When that analysis was omitted in a
private build, solver replay used to accept both a 16-byte copy
including a whole address and a nine-byte copy including a single
byte of one. With the [source comparison](proof-certificates.md)
both results are now unknown even in the modified build. Z3 confirmed
both differences. Copies of ordinary data, including a variable count
from a bounded local array, still proved.

The results held across the four targets. The checked build accepted
a 128-byte copy and left a 129-byte copy open. All 94 surrounding
contracts kept their outcomes in both modes. Silk and Z3 agreed on
469 questions with the intact build. The strict Linux library run
kept all outcomes at its default budget. Three already open mock I/O
cases now also report missing evidence about copied bytes.

### Checking plain results returned through a slot

With the static retention analysis omitted in private builds, solver
replay accepted a borrowed address in the first or last word of a
32-byte result. It also missed a word in the middle of an ambient
default's result returned through a helper. A 16-byte result exposed
the difference between calling conventions. Replay already detected
the address on Linux x86-64 and macOS arm64, where the result used
registers, and missed it on Windows x86-64 and wasm64.

The [result slot comparison](proof-certificates.md) detected all four
cases on every target. Z3 confirmed all four differences in the
modified Linux build. Both intact builds left all four cases unknown.
The new checked build accepted a 128-byte result and left a 136-byte
result open. All 109 surrounding contracts kept their outcomes in both
modes on every target. Z3 agreed on all 547 questions in the focused
comparison with the intact build.

### Forwarding reference arguments

A separate compiler build exchanged the last two address arguments
in the contract's call of its body. Each body returned the first
input or its contents. The contracts specified the second. Before the
[forwarding check](proof-certificates.md) six incorrect contracts
proved in that build. They covered shared and exclusive references,
raw pointers, interface methods and an ambient default. Both modes
now leave all six unknown, and Z3 confirmed all six differences in
the altered build.

Tests targeted Linux x86-64, macOS arm64, Windows x86-64 and wasm64.
Both modes kept the same outcomes for 128 contracts per target with
intact compilers. These included the six incorrect contracts and
their six correct counterparts. Z3 agreed on all 622 questions in
the intact comparison. All checked Linux library outcomes stayed
the same at the default budget.

### Forwarding structures by value

The same change to a private compiler also exchanged two structures
passed by address. Each contained four words. Four incorrect contracts
proved, one for each word position. For a 17-byte structure the changed
call proved the wrong contract and reported a failure for the right
one. The [byte comparison](proof-certificates.md) now leaves all six
altered calls unknown. Z3 confirmed all six differences.

In both modes all 143 intact cases kept their outcomes on Linux x86-64,
macOS arm64, Windows x86-64 and wasm64. Z3 agreed on all 740 questions
in the focused comparison. The ordinary library results stayed the
same for all four targets, as did the checked Linux results at the
default budget. The comparison includes structures with exclusive
references. On wasm64 these need the local parameter copy even when
the ABI already marks the argument as passed by value.

### Checking the copy on entry to a function

A private build copied the second of two structures in place of the
first when entering a body. The values had still been correct at the
call. On Linux x86-64 and wasm64 this led to five incorrect proofs and
one incorrect failure. Both modes now leave all six cases unknown.
Z3 confirmed all six differences in the altered Linux build. On macOS
arm64 and Windows x86-64 the examples did not use that extra copy and
kept their expected outcomes. Both modes kept all 143 outcomes with
intact builds on the four targets. Z3 agreed on all 740 questions.

The [entry check](proof-certificates.md) requires a fresh slot as well
as equal contents. A separate check in the existing method test rejects
a previously initialized slot even when all its bytes agree.

### Checking integer arguments in ordinary verification

A private build swapped two arguments at three different points.
It changed the generated call in contracts with two 32-bit registers,
the prepared operands of a 16-bit helper call and the values installed
on entry to an 8-bit function. Five examples covered an interface,
an ambient default, a signed 23-bit parameter and the two smaller
widths. Each had one correct and one incorrect postcondition.

Before the change, ordinary verification of the altered build gave
five incorrect proofs and five incorrect failures. Checked verification
already withheld all ten results. Both modes now return `unknown`
for all ten on Linux x86-64, Windows x86-64, macOS arm64 and wasm64.
Z3 independently found every difference in both modes on Linux.
The [argument checks](proof-certificates.md) ignore even an assumed
equality of the two arguments. The existing method test also checks
that exhausting the comparison budget leaves the question open.

With intact builds, all 191 outcomes stayed the same in both modes
on all four targets. Z3 agreed on 1,039 exported questions. This
covers data movement from SSA through call preparation and argument
installation. Establishing that each source expression supplied the
right SSA operand remains a separate obligation.

### Preserving floating-point arguments

A private build exchanged the two floating-point arguments in the
generated call of a contract. The examples returned the bits of one
input as an integer. Before the change, both modes gave four incorrect
proofs and four incorrect failures. Four other method cases already
remained open under the rules for keeping references. Comparing all
bits now catches the difference in all twelve cases in both modes.
Z3 confirmed all twelve differences in each mode.

The examples include 32-bit and 64-bit parameters, direct calls,
methods and ambient defaults. Both modes kept all 203 intact outcomes
on Linux x86-64, Windows x86-64, macOS arm64 and wasm64. Z3 agreed
on 1,096 questions from intact builds.

### Comparing a used contract with the original call

In a private build the executor swapped two inputs when preparing
the second argument list for a contract. The original operands and
the arguments installed from that list each passed the checks at
their respective call sites. This gave three incorrect proofs, two
incorrect failures and one unknown in each mode. A direct call,
a structure result and a method through an interface were affected.

Both modes now leave all six altered calls unknown and still prove
the three callees. Z3 confirmed every difference in each mode.
The method test separately checks that changing only the table of a
packed receiver is detected. All 215 intact outcomes stayed the same
on Linux x86-64, Windows x86-64, macOS arm64 and wasm64 in both modes.
Z3 agreed on 1,169 exported questions from intact builds.

### Checking the values received by the caller

A private build changed one bit when installing a 16-bit call result
and exchanged the positions of two register results. With either
verification mode this gave four incorrect proofs and four incorrect
failures on Linux x86-64 and macOS arm64. Windows x86-64 and wasm64
passed the structure through memory, so only the two scalar examples
and their correct counterparts changed there.

Both modes now withhold every affected result and leave the other
outcomes unchanged. Z3 confirmed all eight differences on Linux in
both modes. The existing method test checks the independent width
conversion against a sign extension. With intact builds all 223
outcomes stayed the same on the four targets in both modes. Z3 agreed
on all 1,217 exported questions.

### Comparing the copy of a contract result

A private build copied the first field over the last after transferring
a result to its caller. The examples included a direct call, a method
call and a 17-byte structure whose last byte formed a group by itself.
With the change in the private build, both modes proved three false
postconditions. Checking the copy now leaves all three open along
with their correct counterparts. Z3 confirmed the six differences in
each mode. The three callees still proved.

On Linux x86-64, macOS arm64, Windows x86-64 and wasm64 both modes
preserved all 235 outcomes for intact programs in the comparison.
The separate boundary examples proved at 128 bytes and stayed open
at 129 bytes. Z3 agreed on 1,309 exported questions. The check still
assumes that fresh contents represent all permitted results and that
the source type has the layout recorded at both calls.

### Checking a complete copy record for large results

For results over 128 bytes the [history check](proof-certificates.md)
restored proofs of callers that received the correct last byte and
found counterexamples for their incorrect counterparts. Tests used
129, 256, 1,025 and 4,096 bytes. A private build wrote the first byte
over the last after the copy. Both verification modes left all eight
altered calls unknown on the four targets. In the existing method
test, changing either prior history, either offset or the expected
size invalidated the record.

All 255 outcomes in intact builds matched the reference before the
result copy work on the four targets in both modes. Z3 agreed on
1,408 questions. Those questions check the formulas emitted by Silk.
The copy record itself is checked in the verifier.

### Remembering arguments before the first copy

A private build wrote the second input into the first before making a
private copy. Comparing the two areas afterward accepted four false
postconditions in both modes on Linux x86-64 and wasm64. Saving the
original histories now leaves those calls and their four correct
counterparts unknown. The existing method test confirms the two final
areas match but the saved history detects the change.

On the same targets the complete copy record also allowed the checker
to handle 129-byte and 4,096-byte arguments at frame entry. For each
size, two correct contracts proved and a false one failed. The macOS
arm64 and Windows x86-64 examples used a separate copy in the wrapper
and still stayed open for these sizes. The 255 intact cases kept their
outcomes on all four targets in both modes. Z3 agreed on 1,444 questions.

### Checking large arguments prepared in the wrapper

The same complete copy rule now covers a large temporary passed by
the wrapper. Both modes on all four targets proved the first and
last byte contracts and rejected the incorrect last byte contract
for 129-byte and 4,096-byte values. A private build exchanged the
arguments in the generated call. All six cases then stayed unknown
on every target. The other 255 cases kept their outcomes and Z3
agreed on 1,444 exported questions.

### Checking the contract's first local copy

A private build copied the second input into the first local slot.
The contract and its body then agreed on the wrong value. On macOS
arm64, Windows x86-64 and wasm64 the previous verifier proved six
false claims per target, including a method, an ambient default and
the last bytes of 129-byte and 4,096-byte inputs. A second experiment
changed just the last byte in the recorded slot history after the
parameter marker. The same two last-byte claims also proved.

Checking the input before the marker and preserving the described
history up to the call leaves all affected cases unknown in both
modes. Linux x86-64 used a different path in these examples and kept
the correct results. All 269 intact cases and the standard library
kept their outcomes on all four targets. Z3 agreed on 1,522 exported
questions. This still depends on matching the correct source parameter
to each marker and on the rules for modeling exclusive fields.

### Tracing Boolean clauses to their source values

A private compiler build compared the left operand with itself in
four Boolean equalities. In four other contracts it passed true in
place of a direct or negated Boolean condition. All eight false claims
proved on Linux and Windows x86-64, macOS arm64 and wasm64. Both modes
now reject all eight during the check of the lowered clauses. The
existing comparison test also substitutes the result for the input
under a negation and checks that the substitution is detected.

The 309 intact cases kept their outcomes on each target in both modes.
Z3 agreed on 1,828 questions from the intact examples. These questions
start after lowering. The separate [binding check](proof-certificates.md)
is what detects the changed operands.

### Checking bit-precise parameter and result conversions

A private build compared the left operand with itself in place of
the other parameter. It proved 23 false contracts over bit-precise
integers. The checker now traces the operands back through the shift
pairs, register extensions and binding stores. Both modes rejected all
23 translations on each of the four targets. The comparison test
also checks the direction and distance of the shifts and the register
width.

The first version of this rule rejected 48 valid translations among
625 pairs of types. When one operand is an ordinary integer and the
other is wider than 32 bits, the common type can itself be bit-precise.
Checking the conversion of both operands to that type restored all
48 cases. The 989 intact examples, including these 625 pairs, kept
their outcomes on each target in both modes. Z3 agreed on 8,179
questions. A separate check covered unsigned widths 1 through 64 and
signed widths 2 through 64. All 127 correct identities proved and all
127 wrong ones failed in both modes on each target.

### Checking which parameter a clause reads

Until now the operands of a clause were traced only in direct
comparisons and Boolean clauses, and mostly only if every parameter was
an integer. Four faults in private compiler builds showed what
this left open. All claims below are false, and the previous verifier
proved each on all four targets in both modes.

| Fault | False proofs |
|---|---|
| A clause reads an earlier parameter of the same type | 20 |
| The type markers of two parameters are exchanged | 1 |
| A clause reads the field at offset 8 from offset 0 | 5 |
| An `old` value is taken from an earlier parameter | 3 |

They include slices, structures, references, methods and effects, as well
as calls, sums, casts, indexing and conditional expressions. Six of the
first group are pattern postconditions. The [checks of homes, places and
names](proof-certificates.md#checking-where-a-clause-reads-its-parameters)
now reject all 29. One unit test covers the order of the incoming words,
the offset of a field and a value read before the call.

A mismatch is an error, so refusing valid code is the main risk. Another
282 valid programs combine 54 parameter types, 13 forms of clauses,
patterns, effects, generics, interfaces and closures. Their output is
the same as before on each target. So are the outcomes of the standard
library, also with `--check-solver` on Linux, and of the compiler's own
contracts on Linux and macOS. The known gaps did not change.
Z3 contradicted none of 2,178 questions, and 5,238 generated contracts gave
no wrong verdict. As before, the strict Linux run leaves 49 library
contracts unknown.

### Checking the facts about parameter types

The marker of a parameter says what its type guarantees, and a proof
assumes that. Private compilers with one wrong entry each were asked for
false contracts. Nine of 13 changes gave a false proof on all four
targets in both modes: a byte described as a Boolean, one variant too
few, twice the size behind a reference or of a slice element, a shared
reference described as exclusive, exchanged field offsets, exchanged
variants, a code pointer described as data and a missing note about a
returned callback. The other four were refuted or stayed unknown. The
[comparison with the declared type](proof-certificates.md#checking-the-facts-attached-to-a-type)
now refuses all 13.

Another 360 valid programs use 90 types as parameters, results, behind
references and in interface methods. They cover nested and empty structs,
bit-precise fields, enums with gaps, optional values in optional values,
long arrays, closures, interfaces and collections. All have the same
output as before on the four targets.

### Comparing constant calls with the running program

A `const fn` call with constant arguments is replaced by its value, also
in an ordinary build. The contract is proved from the compiled body, so
an evaluator that computes another value makes a proved contract false in
the program. A search with contracts on such calls found two cases:

- A bit-field kept the bits beyond its width. With a 3-bit field, a
  function proved to return less than 8 returned 9. Initializers, writes,
  constant globals and the value of an assignment were affected.
- `@abs` of the least signed value gave a positive number. The running
  program gives the least value again, which is also what the proof uses.

A third error did not produce a false proof: conversion of an integer of
more than 128 bits to a floating-point value used its low 64 bits. The
C front end had the same error. All three are corrected. One test makes
constants depend on these values, so a difference stops the compilation.
This compares the known cases, not the evaluator with the executor in
general.

A second search ran generated programs in which each `const fn` is called
with constants and with the same values from a variable. Three more
differences made a proved contract false in the program:

- `@bswap` of a signed value lost its sign when the result was made wider.
- A constant record with a bit-field wider than 64 bits repeated the low
  64 bits in the place of the higher ones.
- A `match` on an enum value that no arm has, which only an `unsafe` cast
  makes, gave zero. Such a call now stays in the program.

Other differences were in values that the verifier does not model:
bit-fields of types wider than 128 bits, `_Float16`, `long double`,
decimal and complex numbers. Where a constant has too few digits for the
exact result, the call stays in the program too. The quotient of the least
`i32` or `i64` and -1 is now an error at compile time, since the program
stops there. For some of the differences the evaluator was right and the
compiled code was wrong: comparing an integer wider than 128 bits with a
floating-point value compared an address, passing one to a narrower
parameter passed an address, and `long double` values out of range did not
give the nearest integer. A decimal value above 64 bits still becomes the
nearest 64-bit integer when converted to a wider one, in both.

The search also showed that a parameter wider than 128 bits made the
[parameter check](proof-certificates.md#checking-where-a-clause-reads-its-parameters)
refuse the whole file. Such contracts are answered again.

### Checking what a clause computes

The names in a clause were checked, but not what the clause does with
them. A private compiler build that translates `x + 1` as `x - 1` inside
clauses proved `ensures { result == x + 1 }` for a function that returns
`x - 1`. Further builds had one mistake each, only inside clauses or the
values of `old`. All claims are false in the source, as running the
functions shows. The previous verifier proved each on all four targets
in both modes.

| Fault | False claims |
|---|---|
| Another operation for `+`, `*`, `&`, `^` and `<<` | 14 |
| The operands of `-` exchanged | 3 |
| The other signedness for `/`, `%` and `>>` | 6 |
| `&&` for <code>&#124;&#124;</code>, `!` left out or `?:` with its arms exchanged | 7 |
| `<=` for `<` | 3 |
| Another extension, or a bit-precise result that is not cut | 5 |
| `-` or `~` left out, or another number for a literal | 7 |
| Another function or method called | 4 |
| Arguments exchanged, also structures and references | 6 |
| An `old` value computed with another operation | 2 |

The [walk through the expression and the
SSA](proof-certificates.md#checking-what-a-clause-computes) now rejects
all 57. This includes two structures passed by address that changed
places, which was a stated limit. One unit test covers the operation, the
order of the operands, the extension and the signedness.

A mismatch is an error, so the translation of valid clauses was compared
more widely than before. The programs combine all pairs of 31 integer
types with 12 forms of clauses, and 1,640 functions pass 40 types of
parameters in all pairs. Another 3,744 functions have random clauses of
nested operators, conversions and calls. All outcomes are the same as
before on each target. The check refused none of 31,939 further random
functions. The first versions did refuse some, such as `@cast<u3>(65535)`,
`-5u8` and an `i128` result on Windows. The outcomes of the standard library, also with
`--check-solver` on Linux, of the compiler's own contracts and of the
examples of the previous section did not change either, nor did the known
gaps. In 21,510 generated contracts there was no wrong verdict.

The search also found three valid forms that the earlier checks refused:
`-2 < x` with a bit-precise `x` wider than 32 bits, a clause that names a
value without any bytes, and an `ensures` of a function that returns
`never`, which has no code. They are accepted now. For the last one the
program must end right behind the call.

### Checking the clauses of loops

Loop clauses were outside all of these checks. Faults in private compiler
builds were tried on 50 small programs, each with a false claim or a call
that never returns. The intact compiler accepts none of the claims.
The outcomes were the same on all four targets in both modes.

| Fault | False postconditions or safety | Endless calls marked `proved` | False clauses accepted |
|---|---|---|---|
| All markers of a loop count as false | 7 | 5 | 10 |
| Only a `decreases` counts as false | 7 | 5 | 10 |
| The condition of a loop is lost, or joined with `or` | 6, `partial` | | |
| A `while let` does not leave its loop | 1, `partial` | | |
| A loop with an exit is taken for one without | 2, `partial` | | |
| An `invariant` is lost | | | 7 |
| An `invariant` reads another variable | | | 3 |
| The second side of an `&&` is lost | | | 1 |
| An `invariant` becomes `true` | | | 7 |
| The operands of a `decreases` are exchanged | | | 1 |

A lost or changed `decreases` gives `partial` or no proof. The [checks of
loop clauses](proof-certificates.md#checking-loop-clauses) reject
all of these except the last two, which change what a clause computes.
Loop clauses now also go through the [walk for other
clauses](proof-certificates.md#checking-what-a-clause-computes), which
rejects these two. It also rejects three false clauses that were proved
with `-` for `+`, the wrong extension or another number for a literal.
With the fault of the exit nothing is rejected, but the two claims
are no longer accepted. One unit test covers the value that a loop goes
on with.

Another 339 valid programs cover all kinds of loops, 38 forms of clauses,
integer types, slices, closures, effects, generics, interfaces and
code that nothing reaches. All have the same output as before on each
target.

### Clauses of loops that never go round again

The intact verifier accepted false contracts when every path through the
body of a loop left it, as in `while (true) invariant { .. } { break }`.
Such code has no loop, but the clauses were still there. With no other
loop in the function they ran as part of the program. Their writes counted
and nobody asked whether the `invariant` held. Inside another loop they were
taken for the clauses of that one. All code before them in its body then
counted as a clause, so the `requires` of calls there went unchecked. Correct
contracts failed for the same reason, as the inner `decreases` was compared
from turn to turn. In a loop of any kind, a clause with a call that never
returns, such as one that exits, ended the path as if the program had.

Of 62 false claims, 42 were `proved` and one was `partial`, on all four
targets, in both modes and with `--audit`. None is accepted now. The
[start of the clauses](proof-certificates.md#checking-loop-clauses) is
marked, and all code from there to the last clause belongs to them. Nine
correct contracts in the same programs are proved, four of which failed or
stayed unknown before. Another 152 valid programs with such loops are all
proved, 34 more than before. With `--check-solver` it is 148, 30 more. The outcomes of the standard library, the
compiler's own contracts and the known gaps did not change. The program of
the outcome test got four functions for this.

### Contracts of instances that only constant calls use

A generic `const fn` has a contract for each choice of its types. A call
with constant arguments is replaced by its value, so an instance with no
other calls was never lowered. Its contract was missing from the report.
With `narrows<i8>(-1)` next to `narrows<u8>(x)`, the false contract of the
first one gave no line, and the run ended with `1 proved` and status 0.

Verification now goes through all instances that a module names and
lowers those with a contract. An ordinary build does the same as before.
Code that only the compiler can run is typed first. If it is wrong in a
program, the contract is `not checked` and the report names the instance.
Any other instance that was named and not lowered is reported in the same
way, so none can be lost without a line.

Two related errors stopped the verification of correct files: an instance
without parameters was replaced by its value inside its own contract, and
a module could not see the contract of a private `const fn` that it
reached through a public one.

Other ways to lose a contract were searched with about 100 small programs,
each with a false contract: methods, interfaces and their default methods,
imports, re-exports, globals, array lengths, enumerators, `static if`,
exported names and declarations without a body. The rest are answered or
refused with an error. As documented, code that the configuration leaves
out, test code, and loop clauses in functions that no contract reaches
have no line.

The [gap program](../tools/verify/gaps/proof_folded_instance.silk) checks
the report. The unit test lowers a file as a build does and cannot see
this.

### Enums whose numbers have gaps

The facts about a parameter gave the tag of an enum only if its variants
count up from zero. For `enum G : u8 { A = 5, B(u32) = 9 }` nothing was
known, so a function that tests all variants and then returns something
else `failed`, with a tag that no value has. What a payload holds, such
as a `bool`, was unknown as well.

The description now has the exact [list of tags](proof-certificates.md#checking-the-facts-attached-to-a-type),
for tags of up to 128 bits, also negative ones. `match` notes the same
list about a tag in memory. `Type.isVariant` did not note any, also for
an enum without gaps, so a chain of such tests on an element of a slice
`failed` in the same way. A clause that uses it on a parameter made the
compiler panic, which is fixed too.

A list with a wrong tag would make false proofs. In a compiler that
writes a wrong list on request, a missing, added or changed tag, another
number of bytes, a list left out, exchanged payloads and two variants
with one number were all refused. With the comparison switched off, most
of them proved a false claim.

A test with 24 enums in 14 places asked for each variant whether it can
come. No impossible claim was proved, and every complete chain of tests
was. An enum with two equal numbers stays opaque, and a chain of tests on
it can still fail for a value it cannot have. A plain enum may hold any
value of its integer type, as documented. The members of a union stay
`unknown`.

With this, `Type.isVariant` in a clause first reached the [check of what a
clause computes](#checking-what-a-clause-computes), which refused it when
its answer was compared or converted. A generator of random clauses now
also uses variants, floats, loop clauses and generic calls. In 57,859
functions on each of four targets the checks refused none.

### Numbers of 128 bits passed on Windows

A contract with a `u128` or `i128` parameter was always `unknown` on
Windows, where the number is passed by address. The copy that the contract
passes on was compared in halves with the original, and these are not
written alike. If they differ, all 16 bytes are compared at once. For an
exact width above 64 bits, such as `u100`, the bytes of the parameter are
first set to those of the number, as the compiler sets the unused bits of
each copy anew. In 12,176 random contracts about such numbers, Windows gave
the answers of the other three targets.

### What the compiler takes for granted about raw memory and floats

Six kinds of false contract were accepted, each about code that the program
as compiled does not run as the proof read it:

- A variable kept its value over a call of `setjmp`. Such a call is now not
  modeled, also when the declaration lacks `[[gnu::returns_twice]]`.
- Two equal sums were one value although `fesetround` ran in between. A
  result that depends on how floats round is now only taken for the same
  until unknown code may have run, also in a loop. So is a comparison, a
  conversion to a wider float, a minimum or a maximum: the same code may
  make the processor take the smallest numbers for zero.
- With `-mfma`, `x * y + z` was proved to round twice. `verify` now lowers
  for the processor that the build is for.
- A `memcpy` whose ranges overlap was read as a `memmove`. The compiler makes
  several copies of one, in an order that spoils the result. Unless the two
  ranges are the same or apart, the bytes are now unknown. Asking for this
  in each proof instead would have cost contracts of `ByteBuf` and of what
  uses it, which say nothing about the bytes.
- Two `restrict` parameters could be the same address. Such a function is
  now not modeled.
- Two reads of a struct through a `*volatile` gave the same value. This was
  a fault of the compiler too: it copied a volatile struct or array like any
  other, so that an optimized build read it once. Both frontends now copy it
  as volatile.

### Closures that return early, and `volatile` that gets lost

Five more kinds of false contract were accepted. Three of them were faults of
the compiler, which an ordinary build had as well:

- A closure without a block whose arms all leave by `return`, such as
  `|n| match n { 1 => { return 2 }, _ => { return 3 } }`, got the type
  `never`. The program crashed after the call, and the proof took the rest
  for unreachable. A value that a `return` gave could also be cut to the
  smaller type of another arm. The type now comes from both.
- `[]volatile T`, and a slice of a volatile array, forgot `volatile`.
- `&volatile T` turned into `&T` without a word: as an argument, as the
  receiver of a method, as `&dyn` or as a slice. That is now an error, and
  a cast that does it needs `unsafe`. Adding `volatile` is still allowed.
- `setjmp` was only noticed when called by its name, not through a constant
  or variable that holds its address.
- `swapcontext`, `__intrinsic_setjmp` and `__intrinsic_setjmpex` also come
  back twice. The prover and both frontends now share one list.

If a caller outside of the proof passes the address of `setjmp` as a function
pointer, nothing tells the proof. The result is `partial`, as for each call
of an unknown function.

### Markers inside a body

Only the markers of clauses, parameters, results and tags were compared
with the source. A proof trusted all others: the width of a number that is
read, the bounds of an index, what a call through an address passes. With
one line changed in the lowering, a contract that is false or reads out of
bounds was proved in 36 of 57 trials. For example, `result < 16` held for
a `u5` once its marker said four bits, and `&s[i]` was in bounds once its
marker was gone.

The lowering now records which instructions an expression became, and
[each marker is compared](proof-certificates.md#checking-the-markers-inside-a-body)
with the type and the operands of its expression. All of these trials are
rejected, on every target and with `--check-solver`.

The comparison of a value with its type refused two correct types: a
struct whose only field is an array of nine addresses, and one that keeps
a value that holds addresses as bytes, such as a `Mutex` of two `Vec`s.
Both are accepted now.

### Results of effects on macOS

On `aarch64-apple-darwin` the contract of an `effect fn` was refused with
"lowered contract markers do not match" if the result and the error together
take 9 to 15 bytes, such as `Option<u32> ! bool`. They come back in two whole
registers there, which are stored in a slot that is cleared before. The check
that finds the failing branch did not know that clearing. It now accepts it,
but only before the result is stored: later it would erase the tag. In a trial
with 243 pairs of a result and an error, 29 were refused before and none is now.

### Elements, floats and `match` in clauses

The walk through a clause accepted all elements, ranges, floats, `match`
and pointers without looking at them. Faults in private compiler builds,
each only inside clauses, proved these claims. All are false when the
functions run. Each was `proved` on all four targets in both modes.

| Fault | False claims |
|---|---|
| Another float operation, comparison or literal | 11 |
| Another conversion to or from a float | 6 |
| Another index, element size or base | 12 |
| Another start, length or element size of a range | 6 |
| `match` with cases, arms or bindings exchanged | 6 |
| `!=` for `==` with `str` or pointers, pointer offsets not scaled | 5 |
| Another field of an element or a call result | 2 |
| Exchanged arguments that are elements, ranges or floats | 4 |

The [walk](proof-certificates.md#checking-what-a-clause-computes) now
rejects all 52. It also rejects 10 more with unordered for ordered
comparisons and similar faults, which the solver did not prove. In
[clauses of loops](proof-certificates.md#checking-loop-clauses), another
variable in a closure, an effect or a `static for`, and one in a large
structure passed in memory on x86-64 Linux, made a false `invariant` pass.
These are rejected too. One unit test got a second clause for this, with
the index, size and base of an element and the comparison of two floats.

The check refused none of 59,377 random functions on each of the four
targets. Their clauses nest elements, ranges, floats, `match`, pointers and
text, and a part of them are in loops inside closures, effects, a
`static for` or an arm. The outcomes of 8,134 more are the same as before.
So are those of the standard library, the compiler's own contracts, the known
gaps and about 2,000 programs of the earlier sections. Another 960 programs
use rarer forms. 15 of them were refused before: the check of names did not
know a condition with the address of a local on one side, as in
`(b ? r : &x).f`. They are accepted now, without that check for the clause.

### Known code that comes back from a `never`

A closure such as `|p| { return match p { 1 => { return 5 }, _ => { return 7 } } }`
was still given the type `never`. The outer `return` had read the type of the
body before the `return`s inside of its value changed it, and then put the
old one back. The program crashed after the call, or returned a wrong
number with LLVM, and `result == 1` was proved. The outer `return` now reads the type
after its value. The same fault cut a value to the smaller type of another arm,
and refused some effects.

This was the second fault that gave a wrong `never`, so the proof no longer
trusts the type where it can look at the code. If a known function returns
although its call has the type `never`, that way has to be shown to be
impossible. With the fault put back into a private compiler, none of its false
contracts is proved. It also rejects a contract that was proved before: one
that relies on a function pointer cast to `*fn(u32) -> never` whose function
returns. Unknown code and contracts are still taken at their word. In a trial
with 18 contracts on `never` in functions, closures, effects, interfaces and
function pointers, no outcome changed on any target.

The search that found this also met valid code that was refused:

- A `move` closure in another one that captures a `bool`, an address or a
  number of an odd width. Its captures were compared as if there were only the
  first. The record of a closure's captures now has their whole type.
- A range with constant bounds of a string literal, `"abcdef"[2..5]`.
- A struct literal in an `unsafe` block that a `match` or an `if` looks at.

`fail 5000000000u64` after `fail 7u8` silently lost its upper bits. A number
with a suffix is now an error of its own type.

### Members of packed structs with LLVM

A contract about a packed struct with a `u128`, `f128` or `long double` was
proved, but the program crashed with LLVM. The code claimed the alignment that
the type of the member asks for, and LLVM chose instructions that need it.
Both frontends now keep the alignment of the place through members, elements,
casts and initializers, and the optimizer no longer builds a result in a
buffer that can be aligned to less than its local.

A reference to such a member [need not be aligned](verification.md) either.
What a Silk program reads or writes through an address that it got from
elsewhere now claims no alignment with LLVM. Only locals, globals and the
buffer for a result keep it. Atomic operations still need an aligned address.
This makes the compiler itself 112 bytes larger. In C, a pointer to
such a member remains the program's own risk, as with other compilers.

### Interface values in code that no path reaches

A `switch` with only a `default` that returns, followed by a conversion to an
interface value or a call through one, made `verify` refuse the whole module:
"interface conversion does not match its source". So did a `return` inside the
converted expression. Lowering drops such code, but the checks of conversions
and method calls still looked for it. They now leave out what lowering dropped.

### Addresses of 32 bits

On wasm32 a contract about a struct with a slice could be proved although it
was wrong:

```silk
struct Part<'a> { s: &'a [u8], flag: u32, more: u32 }
fn low(p: Part) -> bool ensures { result } { return p.flag < 0x80000000 }
```

The description of a parameter was read as if addresses and lengths had 64
bits. "A length is at most half of the address space" then limited `flag`, the
field after the slice. The same width made `verify` crash at contracts of
interface methods.

On such a target a contract is now `unknown` when a parameter or a result has
an address in it, when it makes an interface value, or when the code takes the
address of a function. Random programs of `tools/verify/fuzz_programs.py`,
built for wasm32 and wasm64 and run with Node.js, then agreed with every
answer: 15,858 contracts on wasm32 and 12,403 on wasm64. Other targets are not
affected.

### Constants with two addresses

With LLVM at `-O2` and above, these contracts were proved and false in the
built program:

```silk
// konst.silk
const DUMMY: u32 = 7
[[gnu::noinline]] pub fn get() -> &'static u32 { return &DUMMY }
pub fn is(p: &u32) -> bool { return @cast<*const u32>(p) == @cast<*const u32>(&DUMMY) }
// main.silk
fn same() -> bool ensures { result } { return is(get()) }
```

A function that is copied into another module, so that LLVM can inline it
there, brought a copy of each private constant it names. Lua 5.1 to 5.3, built
beside a Silk file, freed static memory because of it. Such a constant now
stays where it is, and the copies use it under a hidden name. `silk cc` already
did so. The change makes the compiler itself 0.7% smaller when LLVM builds it.

An `inline fn` brought such a copy too, with both backends from `-O2` on, also
of a text. Now only a function that does nothing with a constant but read it is
copied. One that compares, returns or passes on its address stays a call.

## Remaining priorities

1. Check arguments passed through Windows I/O, interface values from outside
   a typed conversion and writes between construction and use.
   Preserve evidence requirements for any address that may escape.
2. Establish how each returned word and byte corresponds to the declared
   source result. Compare the markers in functions that the compiler
   makes for combinators of effects.
3. Check typed expressions against source clauses, what a clause
   computes with builtins, blocks and structures,
   pattern and effect guards, paths that end early,
   selection of memory histories at calls and assumptions that rule
   out aliasing. Track which steps still depend on those assumptions.
4. Cover larger collection states, transfer limits, retry and wakeup
   behavior. Keep unsupported targets and language features separate
   from solver timeouts.

Any incorrect proof takes priority. Keep the smallest example, correct the
underlying rule and check the affected targets before expanding coverage.
