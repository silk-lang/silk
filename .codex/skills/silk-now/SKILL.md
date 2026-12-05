---
name: silk-now
description: Capture one immediate Silk request in Linear, independently triage it, implement the verified issue, and hand it off as a PR ready for review with the issue In Review. Use only when Julia explicitly invokes this skill or asks to track and implement a request immediately.
---

# Deliver an immediate Silk request

Read these files completely before acting:

- `../../silk-manager/WORKFLOW.md`
- `../../silk-manager/LINEAR.md`
- `../../silk-manager/TRIAGE.md`
- `../../silk-manager/REVIEW_BASELINE.md`
- `../../silk-manager/TEST_REVIEW.md`
- `../silk-demand/SKILL.md`
- `../silk-triage/SKILL.md`
- `../silk-work/SKILL.md`

Then read the repository `AGENTS.md` and every specialized skill required by the implementation.
The demand, triage, and work contracts apply in that order. This skill composes them into one run;
it does not weaken or skip a stage. Invocation authorizes the commits, push, and PR that
`silk-work`'s Handoff names, and nothing unrelated. Julia's request is an explicit named work item. Other Linear
issues are read-only context during this run: do not change their priority, status, labels,
estimate, or specification merely to normalize the queue.

## Keep the phases visible

At the start, publish and maintain a task plan covering:

1. demand capture and deduplication;
2. independent investigation and skeptical triage;
3. specification and Linear admission;
4. implementation, early draft PR, focused checks, and independent reviews;
5. exact-head CI guard, PR update, ready for review with CI rerun, and Linear handoff.

Only one phase is in progress at a time. Do not begin repository edits while intake or triage is
unfinished.

## 1. Capture the demand

Run the `silk-demand` procedure. In addition:

- Follow a confirmed Duplicate to its canonical survivor, and do not recreate work that is already
  delivered.
- Do not seize an In Progress or In Review issue owned by another task. Continue it only when the
  current checkout and task already own that implementation; otherwise report the existing owner or
  PR and stop.

The resulting issue or canonical survivor is the sole subject of the remaining flow.

## 2. Triage the selected issue

Run the complete `silk-triage` process on this issue, even when it was already in Backlog or Todo.

Implement only after the final issue reads back as an unblocked Backlog or Todo issue with
`Triage disposition: queue-ready`; this flow may claim it directly without adding it to Julia's
Todo queue. If triage concludes Duplicate, continue only through the canonical survivor after the
survivor itself receives both required independent triage passes, unless current evidence on that
exact issue already records equivalent investigator and skeptic coverage. If the verdict is
Canceled or needs more investigation, stop after recording the truthful Linear outcome. If the
request must split, continue only when one bounded issue clearly delivers the complete immediate
outcome; otherwise finish the planning work and ask Julia which independent slice to implement.

Triage may replace the requested mechanism while preserving Julia's observable outcome. Pause for
Julia before implementation when the evidence instead calls for different user-visible semantics, a
different affected surface, or materially broader scope. Do not reinterpret an ambiguous request
into a behavioral change merely to keep the one-call flow moving.

## 3. Claim and implement

Follow `silk-work`'s Admission and claim, Implementation, and Early draft PR sections. Do not let
the word "immediate" justify skipping design work, characterization, required tests, or the
repository's CI guard.

## 4. Review and hand off

After implementation and focused checks, require an independent reviewer subagent to inspect the
complete diff against the Linear problem, rationale, acceptance criteria, repository policy, test
strength, and accidental scope. The reviewer does not edit. Verify every finding yourself, fix valid
issues, push, and repeat the review. The final review must inspect the exact published PR diff, not
the pre-commit working tree. This reviewer cannot also be `silk-work`'s test-economics reviewer,
and both must approve the exact final committed diff.

Then finish with `silk-work`'s Handoff steps. The run succeeds only when the PR is ready for review
and the issue is confirmed In Review. Follow `silk-work`'s truthful blocked and failure states when
any earlier phase cannot complete; never skip ahead or mark the issue Done.
