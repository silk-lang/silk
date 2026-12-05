---
name: silk-demand
description: Capture a direct request from Julia as one deduplicated Silk issue in Linear without prematurely prioritizing or implementing it. Use only when Julia explicitly invokes this skill or asks to record a request.
---

# Capture direct demand

Read `../../silk-manager/WORKFLOW.md`, `../../silk-manager/LINEAR.md`, and
`../../silk-manager/REVIEW_BASELINE.md` completely before acting.

Julia's current statement is sufficient evidence that the request was made. A link is useful but
not required. Preserve the requester, requested outcome, context, deadline, and wording when Julia
provides them. Do not invent missing detail or require a person's name when a role is sufficient.

## Procedure

1. Resolve the canonical project under `LINEAR.md`, stopping before any write if it fails.
2. Search canonical-project issues in every state for the same requested outcome and affected
   surface.
3. When one issue clearly matches, append the demand as a dated comment. Preserve its status,
   priority, estimate, and specification. A Canceled issue may return to Triage with
   `Triage disposition: intake` only when the new demand directly changes the value judgment that
   caused cancellation; technical invalidation remains canceled until triage. Demand capture does
   not advance Review baseline; a legacy issue without one gets the mechanical seed from
   `REVIEW_BASELINE.md`.
4. When several issues plausibly match, make no write and ask Julia to choose among their links.
5. When no issue matches, create one issue in the native Triage inbox with no priority or estimate.
   Use the issue shape in `WORKFLOW.md`, `Origin: direct demand`, `Triage disposition: intake`, the
   faithful request as evidence, draft acceptance, an immutable Source baseline, and an initial
   Review baseline at the same full commit with `Stage: demand intake` and `Outcome: intake only`.
   Preserve Julia's stated reason in `## Why this matters`; if none was given, say the request is
   direct demand and list the missing impact as a triage question. Add current/desired snippets
   only from Julia's request or the repository, keeping a user-supplied example faithful. Use
   `Feature`, `Bug`, or `Improvement` only when the request clearly fits. Set Area under
   `LINEAR.md`.
6. Read the issue back and report its identifier, title, link, requester, captured outcome, and
   Review baseline commit and stage.

This skill records demand. It does not decide that the requested solution is correct, admit the
issue to Backlog or Todo, edit code, or create a PR.
