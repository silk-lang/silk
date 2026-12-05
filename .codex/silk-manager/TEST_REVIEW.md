# Test relevance and runtime review

The reviewer edits no project files; it inspects the issue, its acceptance criteria, the
issue-scoped diff, affected production paths, changed and nearby tests, and focused timings.

## Four required justifications

Every new or materially expanded test must earn its place on all four axes:

1. **Reason to exist** — the exact claim it protects and the distinct failure its neighbors miss.
2. **Complexity** — why its tier, setup, data size, case count, backend set, process count, and
   assertion shape are the cheapest that falsify that claim.
3. **Optimization evidence** — inspect and eliminate repeated parsing, analysis, compilation,
   evaluation, fixture construction, subprocess startup, backend execution, and equivalent cases.
   Examine loop and input-size scaling. Approval requires concrete evidence that no simpler shared,
   cached, table-driven, narrower, or lower-tier design preserves the same signal.
4. **Runtime cost** — the measured focused cost and, when an existing file or suite grows, the
   delta against the PR base, with why the protected risk deserves it.

“Fast enough,” “more coverage,” and “important behavior” are not justifications. A test can be
individually quick and still be wasteful through repetition across hundreds of cases.

## Review procedure

1. Inventory every added, removed, or materially changed test from the verified PR-base merge-base.
   Map each surviving test to one acceptance or regression claim.
2. Trace what each test actually executes: setup, source realization, generators, compilers,
   backends, native processes, browser or editor setup, retries, loops, parameter matrices, and
   teardown. Count repeated expensive boundaries rather than judging only the test body.
3. Challenge the execution shape:

   - share one immutable analysis or compiled result when isolation does not require rebuilding it;
   - collapse equivalent examples into one representative or a small table with distinct failures.

4. Inspect asymptotic behavior. Reject default-suite tests whose nested loops, growing fixtures,
   ordinal sweeps, retries, or cross-products scale beyond the minimum boundary points needed for
   the claim. A stress property belongs in an opt-in target unless repository policy explicitly
   makes it a default-suite invariant.
5. Measure using the repository test runner's focused file or test selection. Use the same machine,
   command, worker settings, and warm/cold conditions for base and branch comparisons. One
   representative measurement is enough for clearly small stable costs; use repeated runs and a
   median only when noise could change the decision. Never switch or modify the implementation
   checkout to obtain a base measurement; have the coordinator provide an isolated temporary
   worktree or another equivalent clean baseline.
6. If the PR adds no test runtime, confirm that existing tests or other verification adequately
   protect the change and report an incremental default-suite cost of zero.

## Reviewer return

```text
test_inventory:
  - test file and added, expanded, consolidated, or deleted cases
justifications:
  - test or group
    reason_to_exist
    distinct_failure
    complexity_justification
    optimization_evidence
    measured_cost
    benefit_vs_cost
findings:
  - severity, path, evidence, and required simplification or deletion
timing:
  base_command_and_result
  branch_command_and_result
  incremental_default_suite_cost
verdict: approve | revise | reject
```

`approve` requires all four justifications for every added or expanded test and no unresolved
material finding. `revise` means the evidence can become worthwhile after a named optimization,
consolidation, measurement, or explanation. `reject` means the test's value does not justify its
complexity or runtime and it should not ship.
