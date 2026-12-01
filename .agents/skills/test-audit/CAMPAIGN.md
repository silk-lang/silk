# Test and CI audit campaign

Use this mode only for an explicitly requested audit of a whole subsystem's tests or of Selfhost CI
as a whole. [SKILL.md](SKILL.md)'s budgets, authoring gate, proof tiers, offense table, and LOUD
GAPS rules apply throughout. Cover the requested surface; do not expand into unrelated cleanup.
Each step ends with a completion criterion; do not start the next step early.

## 1. Baseline

Record the base SHA and working-tree changes. Measure from CI, not from memory:

- the last five green pull-request runs of `selfhost.yml`: each job's duration and each step's
  duration (`gh api repos/silk-lang/silk/actions/runs/<id>/jobs`), the critical path, and its
  variance;
- the failed runs of the last month: the step that failed, how long the run had been going, and
  whether the cause was a static fact, a flake, a brittle gate, or a real regression;
- for a test subsystem: its roots, case modules, filters, fixtures, corpus cases, and per-test times.

Keep baseline failures in their own list. A failing check is not a deletion candidate because it
fails.

Done when the scope, the measured baseline, and the failure classes are recorded.

## 2. Lanes and inventory

Split the surface into lanes by production owner, not by file prefix: lexer and parser, HIR,
queries and source indexing, resolution and types, static evaluation, target selection, MIR and
backend, linking and platforms, the tool and its flows, the corpus runner, release and bootstrap.
For CI, every workflow step belongs to exactly one lane. Include imported case modules, filtered
tests, corpus and C/ABI fixtures, and every non-Silk script with its callers.

Done when every test, case, step, and script belongs to exactly one lane.

## 3. Read-only ledger

One read-only pass per lane gives each item one evidenced mark:

- `R` retain: name the contract and the regression only it catches.
- `F` fix: keep the contract, repair the proof (a vacuous negative, a message regex, a sleep, a
  serial loop, a disabled cache).
- `C` consolidate: name the owner that absorbs the assertion.
- `M` move: name the cheaper tier, the job off the critical path, or the target that needs it.
- `P` port: a non-Silk script becomes a `ci` task or test; name the module.
- `D` delete: name the remaining proof, or why no contract exists.

Judge items by what they assert, not by their names. Rows with different claims get separate marks.
There is no deletion quota.

Done when every item has a mark, or an explicit not-checked entry with its reason.

## 4. Plan

For each contract that moves, name its keeper and the assertions it absorbs. Choose structured
analysis for semantics, the static evaluator for compile-time execution, the shared corpus for
runtime behavior, structural or C-fixture evidence for lowering and ABI, and `ci` tasks for process
behavior. Compute the time each change saves on its job and on the critical path, and the new
critical path. Have independent reviewers try to refute the plan through three lenses before any
edit: coverage (which regression would now reach main), soundness (Actions semantics, cache keys,
judge independence), and timing (does it actually fit the budget, cold and warm).

Done when every removal has a keeper or an obsolete contract, and the timing model fits the budget.

## 5. Cutover

Edit one owner at a time; serialize changes to shared harnesses, `ci/src/tasks.silk`, and the
workflows through one coordinator. Move retained assertions before deleting old locations; remove
obsolete paths, scripts, and their tests together. Recheck root imports, filters, corpus selection,
count guards, and workflow routing. Run the affected focused checks locally, then on CI.

Done when the accepted edits are applied and checked, with unverified scope explicit.

## 6. Preservation review

Independent reviewers compare deleted proof with its keepers: no contract may lose its only
witness. For each moved contract, make one deliberate mutation of the production owner, confirm the
keeper turns red for the intended reason, then restore the source byte for byte. Check that
negative controls reach the intended phase, that fixtures do not supply the expected result, and
that no unsupported result became silent success.

Done when every gap is resolved with evidence or explicitly retained.

## 7. Product defects

A baseline failure that survives into a keeper is a bug report. Fix it at its owner in a separate
commit, with a control that fails without the fix. Record unrelated discrepancies as follow-ups.

## 8. Reconcile and hand off

Merge `main` rather than rebase a long campaign. When `main` changed a check the campaign deleted,
keep the deletion and port the new assertion to the keeper. Rerun only the touched checks.

Report: the baseline and final critical path and per-job times from CI on the exact head; the
failure classes the campaign removed; lanes, keepers, and retired checks; non-Silk lines removed
and the scripts kept with their reasons; preservation mutations and their results; defects with
their controls; and not-checked scope.
