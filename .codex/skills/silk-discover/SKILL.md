---
name: silk-discover
description: Verify current remote main, run a deep parallel Silk maintenance sweep, and file every qualifying discovery lead in Linear. Use only when Julia explicitly invokes this skill or asks for a Silk maintenance sweep.
---

# Discover Silk maintenance work

Read these project-local references completely before acting:

- `../../silk-manager/WORKFLOW.md`
- `../../silk-manager/LINEAR.md`
- `../../silk-manager/DISCOVERY.md`
- `../../silk-manager/REVIEW_BASELINE.md`

This is an inspection and intake skill: it writes only Linear issues. Do not run the full test suite
or CI tasks unless Julia asks for broader validation; a focused test or minimal reproducer is allowed
only to give one lead a concrete breadcrumb.

Follow `DISCOVERY.md`. Respect a user-supplied scope or limit. Without one, do not cap the result or
stop after the first strong finding.

## Procedure

1. Pass `DISCOVERY.md`'s remote-main freshness gate before anything else. Never update the checkout
   to make it pass.
2. Resolve the canonical project under `LINEAR.md`, stopping before any write if it fails, and read
   all its issues in every status for deduplication.
3. Record the verified remote-main SHA and dirty paths. Review recent commits, active agent tasks or
   worktrees visible in the current environment, and open PRs so work underway is not rediscovered.
4. Execute the parallel assignments in `DISCOVERY.md`.
5. Wait for all scouts, then re-run the freshness gate; stop without Linear writes if remote `main`
   moved. Build the coverage ledger, remove exact duplicates and clearly owned work, and spot-check
   lead provenance. Run the second pass when the first yields fewer than five novel investigable
   leads or any material coverage area remains weak or unchecked.
6. Re-run the freshness gate immediately before the first Linear write and stop if it moved. File
   every distinct lead that passes `WORKFLOW.md`'s Triage intake bar, low-confidence leads with a
   specific starting point included, into the native Triage inbox with its honest confidence,
   `## Why this matters`, triage questions, `Triage disposition: intake`, and no priority or
   estimate. Record the verified SHA as both Source baseline and the `discovery intake` Review
   baseline with `Context: remote main`. Use `Bug` only for directly demonstrated defects;
   otherwise use `Improvement` or no broad label. Set Area under `LINEAR.md`.
7. For an existing issue, add only genuinely new evidence as a dated comment. Do not reopen,
   reprioritize, rewrite a triaged issue, or advance its Review baseline during discovery. A
   mechanical legacy migration from its Source baseline is allowed.
8. Read every changed issue back. Report new issues, enriched issues, and intake exclusions limited
   to exact duplicates, clearly owned active work, or observations too vague to investigate. Also
   report scout completion, the full coverage ledger, commands run, and material gaps.

One excellent issue does not show a thorough sweep; completed scout assignments, the coverage
ledger, and the second-pass rule do.
