---
name: silk-work
description: Claim and implement one triaged Silk Linear issue, follow repository rules, verify the change, and hand it off as a pull request ready for review. Use only when Julia explicitly invokes this skill, names an issue to implement, or asks to work the next queued Silk issue.
---

# Work a Silk issue

Read `../../silk-manager/WORKFLOW.md`, `../../silk-manager/LINEAR.md`,
`../../silk-manager/REVIEW_BASELINE.md`, and `../../silk-manager/TEST_REVIEW.md` completely before
acting. Then read the repository `AGENTS.md` and every specialized skill required by the issue.

Input is an explicit Linear issue or the automatic selection in `LINEAR.md`.

## Admission and claim

If the selected issue lacks recorded triage research, independent skeptical review, and
`Triage disposition: queue-ready`, run `silk-triage` on it before claiming. Existing recorded
research may be reused and its marker normalized after verification. Never create a research-only
ticket to satisfy this gate.

Before automatic selection, show existing In Progress issues and In Review issues that currently
need Julia. Do not automatically start a third attention-bearing item. A named issue is an explicit
override of this soft cap.

Record whether the selected issue came from Todo or Backlog before claiming it; that pre-claim tier
is where interrupted or blocked work returns.

Re-read the selected issue, resolve the exact verified work-base commit, and review the delta since
its Review baseline under `REVIEW_BASELINE.md`. If the work is already delivered or invalid, apply
the truthful Linear state and, for Canceled or Duplicate, `Triage disposition: terminal`; then
update Review baseline at the work-base commit with the corresponding Outcome, and select the next
issue only when selection was automatic. If the delta since the Review baseline cannot be reviewed,
or a legacy unresolved or unknown baseline has not had `REVIEW_BASELINE.md`'s full current-state
recovery review, do not claim the issue; report the gap instead. Otherwise correct the specification, snippets, and Area
label as the delta requires, set Review baseline to `Stage: work admission` and
`Outcome: implementation ready`, then move the issue to In Progress and read it back before
editing.

## Implementation

- Work in the current agent task checkout. Preserve the current task's branch or create a
  `julia/`-prefixed feature branch. Do not switch to or commit on `main`.
- Preserve unrelated and uncommitted changes. Stop if they overlap in a way that cannot be handled
  safely.
- Meet the Linear acceptance criteria literally. If investigation changes the correct solution,
  update the issue specification before implementing the new scope.

## Early draft PR

Open the draft as soon as there is a coherent issue-scoped commit, without waiting for reviews:

1. Resolve the intended PR base, verify its current remote commit, and compute the branch's
   merge-base with it rather than trusting a local `main`.
2. Stage only this issue's patch and audit the staged diff, working-tree residue, and complete
   three-dot branch diff. If the branch holds unrelated work, isolate the issue on a clean `julia/`
   branch or stop; never publish unrelated commits.
3. Push and create the draft, or reuse an existing PR only when its branch and complete scope
   belong to this issue. Never repurpose an unrelated PR or turn a ready PR back into a draft.
4. Mark remaining work, checks, and reviews as pending in the body, and link the PR from Linear.

After a review or CI fix, run the affected focused checks, audit, commit, and push the replacement
head.

## Verification and review

Use the cheapest focused tests that falsify each claim. Run a broader local command only for
change-specific evidence CI lacks, to diagnose a CI failure, or when Julia asks. Do not say work is
complete while required CI is pending or failed.

Do not add tests merely because production code changed; every new or expanded test must pass
`TEST_REVIEW.md`.

Self-review every diff through three lenses: does it solve the acceptance criteria, is it simpler
than the code it replaces, and would the tests fail if the behavior regressed? Use an independent
reviewer subagent when it materially improves confidence, especially for medium, large,
cross-package, or high-risk changes. Independently verify its findings.

Once focused checks stabilize, the test-economics reviewer required by `WORKFLOW.md` must measure
the affected test execution and return `approve` on the exact final committed diff. Fix valid
findings and repeat the review until it does.

## Handoff

A `silk-work` run is not finished until the PR is ready for review, required CI is green on its
exact final head, and the required reviews are complete:

1. Confirm every implementation task is complete and committed and pushed on the non-`main` branch.
2. Get the test-economics reviewer's approval of the exact committed diff. If hooks, generated
   artifacts, or review fixes alter it, push the update and repeat.
3. Wait for every required CI job to pass on that exact pushed head. A failure starts a new
   fix-and-push cycle; a pass requires no repository change.
4. Update the PR body under `WORKFLOW.md`'s Pull request quality bar, including the Linear link,
   acceptance evidence, focused checks, exact-head CI result, test-review verdict and timing delta,
   and risks or deferred checks.
5. Mark the PR ready for review (`gh pr ready`). This reruns the required check on the same head
   with the cross-target archives a draft skips; wait for it to pass again. A failure starts a new
   fix-and-push cycle.
6. Read the PR back and confirm its URL, base, head branch, ready state, head SHA, post-ready
   required CI result, and issue-scoped three-dot diff match the verified committed change.
7. Add the PR link and the same verification evidence to Linear. Update Review baseline to the
   exact PR-head SHA with `Context: PR <number> head`, `Stage: implementation handoff`, and
   `Outcome: implementation complete`; then move the issue to In Review and read it back.

Invoking `silk-work` or `silk-now` authorizes the issue-scoped commits, branch push, and PR creation
and updates these steps require, and nothing unrelated. Creating the PR is a required step, not one
that needs a separate prompt.

If committing, pushing, or creating or confirming the PR fails, do not claim completion and do not
move the issue to In Review. Preserve the work and report the exact blocker.

If blocked before handoff, do not hide partial work. Add or update `## Gate`, apply `Blocked`, return
the issue to its pre-claim queue tier, and comment with what completed and exactly what unblocks it.
Use Backlog when the prior tier cannot be established; never fill Todo by inference. If
implementation fails without a real external gate, leave it In Progress only while this task
remains the active owner and will continue the same implementation. If the run is ending or
abandoned with no live owner, restore the pre-claim tier, do not apply `Blocked`, and comment with
the completed work and unresolved failure.
