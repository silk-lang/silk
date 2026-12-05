# Thorough discovery procedure

## Remote-main freshness gate

Before reading Linear, inspecting sources, or spawning a subagent, require local
`git rev-parse HEAD` to equal the single full SHA returned by
`git ls-remote --exit-code origin refs/heads/main`. If the query fails, is ambiguous, or differs,
stop and report both SHAs when known: discovery needs a checkout at the latest remote `main`.

## Required fan-out

After capturing the baseline and the Linear exclusion set, spawn scouts A, B, and C in parallel and
give each the verified SHA; the coordinator is the fourth scout. If they cannot start, report
discovery incomplete and stop before filing. A solo sweep does not count.

### Scout A — compiler and runtime stability

Inspect the compiler pipeline, ownership and cleanup planning, LLVM-native and LLVM-to-Wasm paths,
standard library runtime contracts, and acceptance tests. Look for reachable correctness gaps,
target disagreement, untested failure or cleanup paths, diagnostic mismatches, nondeterminism, and
brittle boundary handling.

### Scout B — documentation and public surfaces

Compare the prescriptive reference in `reference/`,
package READMEs, generated standard-library and diagnostic docs, public barrels, package exports,
examples, CLI help, editor behavior, and implemented APIs. Look for false claims, omissions, broken
links, stale examples, export asymmetry, and undocumented public behavior.

### Scout C — simplification, dead code, and debt

Inspect isolated and low-use symbols, high-complexity or high-fan-out areas, duplicate concepts,
obsolete parallel paths, unused exports and fixtures, compatibility remnants, suppressions, disabled
tests, unsafe pointer reinterpretation (`Intrinsic.pointerReinterpret`) and other `unsafe` code,
TODO/FIXME markers, generated artifacts, scripts, and configuration. Verify dynamic entry points
and package exports before calling anything dead.

### Coordinator — integration and project health

Inspect build, test, release, CI, package boundaries, recent
churn, issue/PR duplication, and repository-wide gaps between packages. Inspect validation
configuration and existing test coverage without running the full validation suite. Own fan-in,
gap analysis, candidate clustering, and Linear writes.

## Scout return contract

Each scout returns:

```text
coverage:
  - areas and representative files/symbols actually inspected
candidates:
  - title
    theme
    area_label: Docs | Standard library | Compiler | LSP | none
    scope
    confidence: high | medium | low
    observation
    why_it_might_matter:
      affected_workflow_or_property
      causal_chain
      consequence_if_ignored
      uncertainty
    evidence
    current_snippet_if_useful:
      path_and_symbol
      exact_excerpt
      observed_behavior
    provisional_desired_snippet_if_useful:
      concrete_example
      intended_observable_difference
    draft_acceptance_if_obvious
    triage_questions
    possible_overlap
intake_exclusions:
  - exact duplicate, clearly owned work, or vague observation and the evidence for exclusion
not_checked:
  - area and reason
```

## Fan-in and second pass

Spot-checking a lead means confirming that its cited subject exists, its evidence is real, and its
`Why this matters` states a causal hypothesis rather than repeating the observation.

Build a coverage ledger for these areas:

- compiler frontend, analysis, HIR, MIR, ownership, compile-time evaluation, and diagnostics;
- LLVM-native and LLVM-to-Wasm lowering, finalization, and runtime support;
- standard library and runtime services;
- CLI, formatter, and documentation generation;
- reference docs, READMEs, and examples;
- tests, scripts, CI, and release validation.

In the second pass, run focused read-only commands or a narrow candidate-specific test when it can
give a vague suspicion a concrete starting point. Continue until every material ledger area has a
meaningful check or an explicit unavailable-source reason.

## Linear write phase

Write sequentially. Give each new issue both baselines at the verified SHA, the Review baseline with
`Stage: discovery intake`, `Outcome: intake only`, `Context: remote main`. Read every write back and
confirm that the `## Why this matters` section, `Triage disposition: intake`, both baselines, and
any fenced snippets survived rendering. The final report also names the source baseline and how
dirty paths were treated.
