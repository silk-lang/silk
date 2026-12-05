---
name: silk-sync
description: Reconcile Silk Linear issues with repository, branch, and GitHub PR reality, applying only unambiguous status corrections and reporting uncertain drift. Use only when Julia explicitly invokes this skill or asks to sync the Silk queue.
---

# Sync the Silk queue

Read `../../silk-manager/WORKFLOW.md`, `../../silk-manager/LINEAR.md`, and
`../../silk-manager/REVIEW_BASELINE.md` completely before acting.

This skill performs periodic reconciliation. It may update existing Linear issues. It must not edit
repository source, switch branches, delete worktrees, clean files, push, merge, close PRs, or create
new maintenance issues.

## Procedure

1. Resolve the canonical project under `LINEAR.md`, stopping before any write if it fails, and read
   its nonterminal issues.
2. Inspect the current checkout, the local and remote branch information already available, and
   GitHub PRs for `silk-lang/silk`. Do not fetch unless Julia asks. For each issue selected for
   technical reconciliation, review the delta since its Review baseline under
   `REVIEW_BASELINE.md`.
3. Match issues to branches or PRs by explicit Linear link, Linear-generated branch identifier, or
   an unambiguous issue identifier, never by title alone when more than one issue is plausible.
4. Apply high-confidence corrections directly:

   - legacy Backlog intake with missing, `intake`, or `needs-more-investigation` Triage disposition
     -> Triage, preserving its baseline;
   - `Triage disposition: queue-ready` left in Triage -> Backlog unless Julia already curated it
     into Todo;
   - merged PR or otherwise proven delivery -> Done;
   - open PR whose handoff is complete under `WORKFLOW.md`'s Pull request quality bar -> In Review;
     otherwise it stays In Progress while its task is active;
   - unambiguously abandoned In Progress work with no live task, branch, or PR owner -> its
     pre-claim Todo or Backlog tier from issue history, defaulting to Backlog when unknown;
   - closed unmerged PR with unfinished work -> its pre-claim Todo or Backlog tier, with a comment;
   - issue proven owned by another issue -> Duplicate with a native relation;
   - resolved `## Gate` -> remove `Blocked` without changing its Backlog or Todo tier;
   - Backlog or Todo claim already implemented on the recorded baseline -> Done when delivery is
     proven, otherwise Canceled with evidence.

5. Preserve priority, estimate, relations, and specification unless the observed transition
   requires a focused note. When reconciliation fully revalidates an issue, advance its Review
   baseline under `REVIEW_BASELINE.md` with `Stage: sync` and `Outcome: delivered` or
   `Outcome: terminal` for final states, otherwise the accurate nonterminal Outcome.
6. Report but do not automatically reset ambiguous stale In Progress work, In Review issues without
   a PR, possible overlaps, unresolved gates, dirty worktrees, or branches that may belong to a live
   agent task. Give the evidence and the smallest next decision.
7. Report applied transitions, unresolved drift, previous-to-current review commits, queue head,
   and coverage.
