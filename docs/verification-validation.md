# How to check the prover

A false proof is the most urgent finding. Save the source, revision, target
and flags. Reproduce it with a fresh cache and add the smallest failing case
to the verifier regressions or [gap table](../tools/verify/gaps/expected.tsv).
Keep undecided results visible. Assuming a disputed fact can turn a limitation
into a false proof.

## How much confidence does a proof deserve?

1. **Read the claim.** Write down an example of a wrong result. Check that
   the postcondition rules it out. A function can satisfy `ensures { true }`
   and return the wrong number for every input.
2. **Check the scope.** Run [`silk verify --audit --timings`](verification.md#audit-callers-and-coverage)
   with the real entry, target and build options. Inspect the listed files,
   callers and assumptions. A partial proof covers calls that return.
3. **Check the evidence.** A checked [SAT refutation](proof-certificates.md)
   rules out a solution to the clauses that reached SAT. A translation
   error can change those clauses. Compare against execution and independent
   specifications, especially when a rule or a target changes.
4. **Track regressions.** Compare the same inputs and seed across revisions.
   Investigate any new disagreement, drop in coverage or change from
   `proved` to `partial`. Keep a small example for each confirmed problem.

For example, comparing a folded product to the compiler's own multiplier
once missed an incorrect shift in that multiplier. Independent checks of
the [32-bit components and carries](verification-arithmetic.md) caught both
sampled changes to the multiplier. General 64-bit pairs remain a separate
proof obligation.

## Run locally

From the repository root on Linux x86-64, use Python 3.12+ and a compiler
built from this revision. The [build instructions](../compiler/README.md)
cover host dependencies. An existing build such as `build/direct/silk` works too.

```sh
tools/build-stage0.sh
mkdir -p build/stage1
tools/build-stage1.sh build/stage0/bin/silk build/stage1/silk
silk=build/stage1/silk
python3 tools/verify/campaign.py "$silk" --profile pr
python3 tools/verify/campaign.py "$silk" --profile release
```

The scheduled profiles also need Z3. Weekly includes the nightly work.

```sh
python3 -m venv build/checks
build/checks/bin/python -m pip install z3-solver==5.5.0.0
build/checks/bin/python tools/verify/campaign.py "$silk" --profile weekly --seed 512
```

Each run prints the path to a fresh directory under `build/`. To choose a
location, pass `--out DIR` with a new or empty directory. Read `summary.md`
first. It identifies the checkout at the start of the run and the SHA-256
of the compiler binary. A `-dirty` suffix means the compiler, library or
verification tool directories contained uncommitted changes. Keep the
checkout and executable unchanged during a run. Rebuild before comparing
revisions. The digest identifies an executable but cannot establish which
sources built it. The JSON report also records individual results, elapsed
times and commands for external checks. A run is green only when both `complete` and `passed`
are true. The driver keeps collecting evidence after a check fails. Missing
measurements, timeouts and nonzero tool exits fail the campaign.

## What runs when

| Profile | Trigger and work | What to review |
|---|---|---|
| `pr` | Changes to verifier sources, contract handling, verifier tools or the check setup run the finite probe and existing `lang.verify` regression tests. | Unexpected verdicts, skipped tests or wrong witnesses. |
| `release` | Before publication, the Linux release binary runs the probe and verifies `stdlib/tests.silk` and `compiler/src/main.silk` for Linux x86-64 and macOS arm64. | Unresolved proofs, missing timing rows or rejected SAT refutations fail. Partial proofs are counted separately and cover returning executions only. The macOS check cross-targets the proofs. Native execution takes place on Linux. |
| `nightly` | Monday through Saturday at 03:23 UTC, the probe plus complete counterexample sets, generated Silk programs, cache edits, independent formulas for Z3 and rewrite rules checked by Z3. | Wrong proofs, invalid witnesses, stale results, rewrite mismatches and open questions. |
| `weekly` | Sunday at 03:23 UTC, nightly checks plus five injected verifier faults, exported SMT questions, verifier gaps, source coverage and contract mutation. | Any missed injected fault, contradiction, previously correct gap that regressed or mutation timeout fails. Review survivors and open gaps even on a green run. |

The [workflow](../.github/workflows/verification.yml) uses one Linux compiler
per run and cancels superseded PR runs. PRs skip Z3 and the long campaigns.
The [release job](../.github/workflows/release.yml) reuses the binary built
for publication. The focused PR filter leaves unrelated compiler and library
changes to the scheduled and release checks. CI retains reports and logs for
14 days. Download and preserve failures before these expire.

## What independent evidence means

[The finite probe](../tools/verify/finite.py) generates one program with four
pairs of equivalent implementations. It exercises bit operations, signed
ordering, truncating addition and array indexing. Each spelling has a true
law and a deliberately false one. Python computes the result and truth value
for every pair of bytes using independent integer operations. Native Silk
must produce exactly those bytes for all 16 contracts at `-O0` and `-O2`.
The verifier must prove all eight true contracts and refute the rest, with
a witness indexing a false row in the checked table. The two runs use one
and four verifier workers. This exhausts these particular domains and
provides 2,097,152 comparisons across the two builds.

The weekly finite probe changes XOR to OR, then signed less-than to unsigned
less-than, in separate builds from private copies of the compiler sources.
Each must produce a specified false proof that the same oracle detects.
A stale injection location, build failure or unknown answer fails the control.
The original sources stay intact. Inspect `finite.silk`, `finite-O*.log`
and `fault-*.log` for the clean and faulty results.

### Checking a byte function from source

To check your own small functions, save a standalone file such as
`minimum.silk` and run the [byte checker](../tools/verify/check_bytes.py).

```silk
fn minimum(x: u8, y: u8) -> u8
  ensures { result <= x && result <= y }
{ return x < y ? x : y }
```

```sh
python3 tools/verify/check_bytes.py "$silk" minimum.silk
```

For this example, the checker considers all 65,536 pairs. The claim is
only that the result is a lower bound. Always returning zero also meets
this specification. A proof covers exactly the written comparisons.

The tool takes one snapshot and writes it as an isolated `main.silk`.
Silk runs with `--audit --check-solver --no-cache --timings`. Separately,
Python reads the snapshot without using Silk's tokens, typed tree, SSA,
solver questions or witnesses. It accepts the following grammar. Brackets
denote optional syntax and a star denotes repetition.

```text
file       = function function*
function   = [const] fn name ( [name : byte [, name : byte]] ) -> byte
             [requires { predicate }] ensures { predicate } { return expression }
byte       = u8 | i8
predicate  = comparison (&& comparison)*
comparison = atom relation atom
relation   = == | != | < | <= | > | >=
expression = atom | atom bitop atom | comparison ? atom : atom
bitop      = "&" | "^" | "|"
atom       = parameter | decimal byte | result (only in ensures)
```

Use ASCII identifiers beginning with a letter and distinct parameter
names. Choose one type for all parameters and the result of each function.
A file may contain both signed and unsigned functions. Decimal literals
must fit this type, 0 through 255 for `u8` and −128 through 127 for `i8`.
Only negative literals have a sign. Leading zeros and `-0` are excluded.
Whitespace is space, tab, CR or LF. The checker consumes the entire file. Comments,
imports, attributes, calls, loops, casts and extra statements are outside
this grammar. Silk must also accept the file. A `const fn` has the
same input and result semantics in this fragment. The check covers
its body, with no calls in the file to evaluate at compile time.

**Why exhaustive evaluation suffices here.** A parameter denotes the
byte at its declared position. A decimal byte denotes its integer value.
Relations compare these integers in ordinary order, so `-1 < 0` for
signed bytes. A conditional selects exactly one byte. Each bit operation
preserves the declared range. For unsigned bytes the bits above bit 7
remain zero. For signed bytes, sign extension copies bit 7 into every
higher bit. Applying the same operation at each position leaves those
higher bits equal to the new bit 7. Python integers and promoted Silk
operands therefore give the same byte value.
These are all the expression cases, so every body is total and yields
the byte computed by the evaluator. Each predicate is a conjunction of
the stated comparisons. The Cartesian product visits every assignment
exactly once, including one empty assignment for zero parameters. For
each assignment satisfying the precondition the checker binds `result`
to the body value and evaluates the postcondition. Zero violations
therefore establishes the source claim under these semantics.

Exit zero requires at least one legal input per function, no violation,
one fresh full proof per function and a successful Silk run. Keep the
printed source digest with the results. For both successful and mixed
files the checker requires complete comparison and replay summaries,
one reachability model per proof and at least as many confirmed obligations
as proofs. These are aggregate checks. Direct enumeration checks the
individual source claims.

Exit 1 means both found a false claim. The checker computes the first
violating row independently. It also checks that each example Silk prints
for a failed contract uses the declared parameters in order, lies in the
domain, satisfies the precondition and violates the whole postcondition.
It does not check the location of the particular failed conjunct. Exit 2
signals a disagreement, including an invalid example. Exit 3 means
unconfirmed, including unsupported syntax or missing evidence.

This argument assumes the stated fragment matches Silk, the checker
implements it correctly, and Python, the file snapshot and execution
environment work as specified. It does not certify the generated machine
code, the verifier on other programs, or the adequacy of the specification.

### Checking source translation and word-level answers

The nightly [translation check](../tools/verify/check_translation.py) compares
**every counterexample** to the corresponding solver question. It runs
12 arithmetic contracts, six array contracts, three byte contracts,
three copy contracts and three callback contracts over all 65,536 byte
pairs. Subtraction, a weighted sum, integer
division and remainder each have a true bound and two tighter, false bounds.
Native Silk executes the body when its precondition holds. Python checks
the result and predicate for each row, including the decision to skip
out-of-domain inputs. There are 301 violations across the eight false arithmetic claims.

Z3 searches for a pair accepted by exactly one of the exported violation
formula and the table of failing rows. It also checks the preconditions
against independent predicates and checks that the division trap is
unreachable. Silk's query answer, contract verdict and any reported witness
must agree with the table. The ordinary arithmetic run requires zero SAT refutations,
so these examples exercise reasoning before SAT can establish a proof.
An undecided equivalence, missing question or changed query layout fails
the check. Inspect `translation/clean.log` and the corresponding SMT files
under `translation/clean/`.

A second run uses `--check-solver --budget 8000000` on the same input.
It requires at least one confirmed integer comparison and one checked
solver refutation, no unresolved comparisons or replays, the same
verdicts and valid witnesses. Z3 must confirm the exported integer
equivalence for each contract. See `translation/clean-replay.log`
and the marked queries under `translation/integers/`.

For each proposed proof in these examples Z3 must also refute the
[combined question about its obligations](proof-certificates.md#checking-every-recorded-obligation-of-a-proposed-proof)
and confirm that the entry and return predicates can both hold under
the recorded facts.

The weekly run also builds five controlled variants in private source trees.

* Doubling the required gap in a word-level inequality must falsely prove
  `gap1`. The translated questions must still describe every failing input.
  Replay must turn every false proof into `unknown`, even after a normal
  verification has cached the wrong verdict for `gap1`.
* Forcing the subtrahend to be odd during translation must change the set
  for `gap2` while preserving all verdicts and valid reported witnesses.
  For example, `217 - 8` is 209 and violates the strict bound of 209.
  The changed translation computes `217 - 9`, which hides that violation.
  The reference integer comparison must detect disagreement in all three
  subtraction contracts, including the true bound, and return status 3.
  Z3 must find that each exported difference can hold.
* Skipping a recorded bounds check falsely proves that `indexed` can
  return the only array element for indices zero and one. Its postcondition
  holds whenever the index is valid. The list of recorded obligations must
  catch the missed bounds check. See `translation/omissions/skipped-replay.log`.
* Dropping the postcondition of `choose` leaves no entry in that list.
  Its original SSA marker must still cause the checker to withhold the
  proof. See `translation/omissions/dropped-replay.log`. Z3 must confirm
  that each of the two omitted conditions can fail.
* Sending both arms of a branch to the first block preserves the
  partition of the inputs. It falsely proves that `choose` always
  returns one, even though it returns zero at `x = 1`. The destination
  check must withhold the proof and Z3 must confirm that the exported
  comparison reports a difference. See `translation/omissions/misrouted-replay.log`.

Run all five controls locally with the same Z3 installation as the scheduled jobs.

```sh
build/checks/bin/python tools/verify/check_translation.py "$silk" --faults --out build/translation-check
```

The array probe exercises a store to different elements in the two arms
of a branch and a store followed by a read whose indices can coincide.
It uses a separate reference value for each of four legal index choices.
The four false array contracts have 16 violating rows.

The byte probe overwrites one byte of a 16-bit word and then reads a
byte selected by another bit of the input. It combines that read with
the two bytes of the resulting word. For each of the four legal index
choices the reference uses one arithmetic expression. Both possible
write locations and both possible read locations are covered.

The copy probe copies two or three bytes at offset one between two
five-byte arrays and overwrites a source byte afterward. It reads both
a fixed byte and one of four selected bytes from the destination. The
third byte must keep its initial value for the shorter copy and take
the source value for the longer copy. The eight possible choices of
length and index have separate reference expressions. The two false
bounds have 15 violating rows in total.

The callback probe uses an input byte to select a function from a local
array. Each callback writes through a mutable reference and returns a
different number. The caller adds the two values. Python computes those
sums directly. The two false bounds have eight violating rows in total.
Z3 checks that all five intervening safety queries are unsatisfiable.
This includes proving the fallback case unreachable when the index is
neither zero nor one. Its 64-bit address stays unconstrained in Z3, so
the answer must agree with the table for every value of that address.

The checked run must match the full input sets and supply valid witnesses
for the false bounds. Z3 also checks the [branch comparisons](proof-certificates.md#checking-branch-joins)
for all 27 contracts. It checks the
[memory selection](proof-certificates.md#checking-memory-selection)
queries for all 15 array, byte, copy and callback contracts. Missing
comparisons or incomplete checks fail the run. The scripts are in `translation/arrays/questions/`.
The checks associate exported byte variables with the two arguments in
declaration order. They cover particular two- and five-element arrays and leave
other memory layouts, lifetimes, calls and general control flow open.

### Other campaigns

[The other tools](../tools/verify/README.md) explore different failure modes.
Generated formulas check the solver independently of Silk's SMT export.
Exported questions cover real programs but already include Silk's rewrites.
Look in `compare_z3.log` and `check_rules.log` for undecided questions.
The corresponding `compare_z3/open/` and `check_rules/open/` directories
contain standalone SMT-LIB files when questions remain open. The opening
comments identify either the contract and verdicts or the rewrite and bounds.
Run `z3 -T:30 FILE.smt2` to give one of them 30 seconds. For a rewrite,
`unsat` confirms the rule on that expression and `sat` indicates a disagreement.
For exported questions compare with the Silk answer in the file. A timeout
adds no independent confirmation. When only Z3 can decide a generated
source contract, `solver-open.tsv` records it. A source coverage count
only measures how many functions carry contracts. A surviving edit in
`mutate.log` may preserve behavior or expose a missing requirement.
Inspect its location and specify the required behavior before strengthening
a contract. The weekly sample rotates up to two edits per function using the
campaign seed. Run `tools/verify/mutate.py "$silk" --all --list` to try the
larger fixed selection. `gaps.log` tracks changes relative to known answers. Run the full
`tools/verify/gaps.py` with Valgrind separately for borrow-checker cases.

## Replay a finding

Use the revision in `report.json`. Select the same profile and seed
in **Verifier reliability** or run the individual command in the report,
substituting local paths. The default CI seed is the GitHub run ID.
`--jobs` limits parallel work in the external tools. `--seconds` sets the
work window for each randomized tool, by default 60 seconds. A batch already
started can finish later. Very short windows may miss a measurement and fail.
Machine speed and scheduling affect how many batches run. Use the particular
seed, kind and batch in each finding and the saved Silk or SMT input for
exact replay.

No number of green runs certifies the whole prover. The suite samples
programs and relies on the native execution environment and independent
references. See [the verification guide](verification.md) for the meaning
of a proof and [the handoff](verification-handoff.md) for known limitations.
