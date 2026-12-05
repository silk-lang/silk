---
name: silk-triage
description: Validate, deduplicate, specify, size, and prioritize Silk maintenance issues from Linear's native Triage inbox. Use only when Julia explicitly invokes this skill or asks to triage Silk issues.
---

# Triage Silk issues

Read `../../silk-manager/WORKFLOW.md`, `../../silk-manager/LINEAR.md`,
`../../silk-manager/REVIEW_BASELINE.md`, and `../../silk-manager/TRIAGE.md` completely before
acting.

Input may be explicit Linear issue identifiers or a batch size. Default to the five strongest
Triage issues, selected by likely impact and evidence rather than identifier order. Unless Julia
says otherwise, choose stabilization leads before feature leads for the default batch.

## Procedure

1. Resolve the canonical project under `LINEAR.md`, stopping before any write if it fails. Read
   every Triage issue, the full triaged Backlog (context for relative priority), the Todo queue
   (read-only), and plausible duplicates in every state. Resolve the exact current triage commit
   and, for each selected issue, the changed relevant paths since its Review baseline.
2. Launch the investigation waves from `TRIAGE.md`. Every selected issue must receive a subagent
   investigation. Every proposed Backlog, Duplicate, or Canceled verdict must receive an
   independent skeptical pass from a different subagent. The coordinator adjudicates and writes;
   it does not substitute for either pass. Give both passes the previous and current SHAs plus the
   relevant changed-path delta.
3. Consolidate fragments that describe one coherent change. Preserve the best issue, add missing
   evidence there, and mark the others Duplicate with a native relation. Split an overly broad lead
   when independent changes have separate value. Leave uncertain groupings separate.
4. For each selected issue, verify the five triage claims in `WORKFLOW.md` against the current
   baseline, relevant docs, tests, package exports, and GitHub PRs. Treat the issue's proposed
   solution as a hypothesis. Explicitly decide whether the issue is still wanted, already
   delivered, outdated, newly owned elsewhere, or in need of revised acceptance because of changes
   since its Review baseline.
   When the issue concerns a language, compiler, runtime, ABI, ownership, or standard-library
   feature for which established implementations are informative, investigate and cite relevant
   reference implementations. Include direct repository links and, when possible, links to the
   exact source paths or revisions that support the comparison. Treat
   [Zig](https://codeberg.org/ziglang/zig) as a major standard-library reference and
   [Rust](https://github.com/rust-lang/rust) as a major ownership reference; also consult
   [GCC](https://github.com/gcc-mirror/gcc), [LLVM/Clang](https://github.com/llvm/llvm-project), or
   other relevant compiler repositories when their design bears on the feature. Choose references
   by relevance rather than citing every implementation mechanically, and record the behavior,
   tradeoff, or precedent the referenced code establishes.
5. Resolve investigator and skeptic disagreements against repository evidence. When evidence is
   still insufficient, leave normal intake in Triage, set
   `Triage disposition: needs-more-investigation`, and add a focused comment stating what remains to
   investigate. Preserve an explicitly selected Backlog or Todo issue's prior disposition and tier
   when the blocker is only unavailable new evidence.
6. If a claim fails, cancel the issue under `LINEAR.md`, or mark it Duplicate if another issue owns
   the work. Write `Triage disposition: terminal` before updating Review baseline to
   `Stage: triage`, `Outcome: terminal`.
7. If all claims hold, rewrite the description into `WORKFLOW.md`'s queue-ready shape, keeping the
   verified rationale or replacing it with a stronger one and verifying or replacing intake
   snippets against the triage commit. Keep the applicable reference-implementation findings and
   links in the issue, not only in investigator notes. Assign priority, estimate, and a broad
   label; verify, replace, or clear Area under `LINEAR.md`. Set `Triage disposition: queue-ready`
   and move normal Triage intake to Backlog; an explicitly selected issue already in Backlog or
   Todo keeps its tier. Then update Review baseline to the triage commit with `Stage: triage` and
   `Outcome: confirmed current` or `Outcome: specification revised`.
8. When completion is genuinely blocked, admit normal Triage intake to Backlog with the smallest
   accurate `## Gate` and the `Blocked` label, using native relations for issue blockers. Split
   off an unblocked slice only when it can ship on its own.
9. Set priorities under `WORKFLOW.md`'s Priority and size, comparing the triaged batch against
   every existing Backlog issue.
10. Report each issue's verdict, priority, estimate, investigator/skeptic coverage,
    previous-to-current review commit, and one-line reason. Report the new Backlog order
    separately from the untouched Todo order, and name any untriaged Triage issue that plausibly
    outranks the new Backlog head.
