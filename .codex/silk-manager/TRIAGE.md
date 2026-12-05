# Parallel triage procedure

## Required subagent workflow

If no subagent can be started, report triage as incomplete and stop before changing issues. Solo
triage does not satisfy this skill.

Use up to three parallel investigators in waves, one issue at a time when possible. For larger
batches, give completed agents follow-up assignments rather than letting one agent shallowly
process many unrelated issues.

Brief each investigator with the issue's full description, links, suspected overlaps, relevant
paths, and both review SHAs with the changed-path delta; the skeptic tries to refute the verdict
and looks for an existing owner or simpler framing.

For an unresolved issue that stays in Triage, the coordinator may skip the skeptic pass only when
the investigator names the exact missing evidence and proposes no verdict.

## Investigator return

```text
issue: JUL-N
review_delta:
  previous_review_commit
  current_review_commit
  changed_relevant_paths
  effect_on_currentness_and_scope
verdicts:
  real: {result: true|false|uncertain, evidence}
  current: {result: true|false|uncertain, evidence}
  in_scope: {result: true|false|uncertain, evidence}
  worthwhile: {result: true|false|uncertain, evidence}
  bounded: {result: true|false|uncertain, evidence}
overlaps:
  - issue or PR and relationship
recommended_shape:
  title
  pitch
  area_label: Docs | Standard library | Compiler | LSP | none
  triage_disposition: queue-ready
  why_it_matters:
    current_cost_or_risk
    affected_workflow_or_property
    causal_chain
    consequence_if_ignored
  evidence
  current_state_snippet_if_useful:
    path_and_symbol
    exact_excerpt
    observed_behavior
  desired_behavior_snippet_if_useful:
    concrete_example
    intended_observable_difference
  acceptance
  gate
  priority
  estimate
decision: backlog | duplicate | canceled | needs-more-investigation
out_of_scope:
  - concrete observation deliberately excluded
```

## Skeptic return

```text
issue: JUL-N
challenges:
  - claim challenged, counter-evidence, and consequence
grouping_review:
  - merge, split, keep separate, or no concern
area_label_review:
  - correct, replace with one named Area, or clear because none has primary ownership
triage_disposition_review:
  - queue-ready only when all five claims hold; otherwise needs-more-investigation or terminal
acceptance_gaps:
  - condition that is vague, solution-prescriptive, or cannot falsify completion
snippet_gaps:
  - missing, stale, inaccurate, oversized, or unnecessarily implementation-prescriptive example
justification_gaps:
  - missing evidence, broken causal link, generic rationale, or consequence not established
recommended_verdict: backlog | duplicate | canceled | needs-more-investigation
```

Zero challenges is valid. Do not manufacture objections.

## Fan-in

Write `Triage disposition: queue-ready` before admitting to Backlog, and `terminal` for Duplicate
or Canceled.

If the condition is real but no concrete consequence can be established, it is not yet worthwhile:
leave it in Triage for named evidence, or cancel it when further investigation is not justified.

Write sequentially, and only after the batch's verdicts and relative priority are coherent. An
issue deliberately kept in Triage after a completed technical review also gets `Stage: triage` and
its Outcome in Review baseline.
