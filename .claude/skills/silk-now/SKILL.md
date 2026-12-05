---
name: silk-now
description: Capture, independently triage, implement and review one immediate Silk request, and hand it off as a pull request ready for review. Use only when Julia explicitly invokes this skill or asks to track and implement a request immediately.
---

# Claude entrypoint for Silk now

Read `../../../.codex/skills/silk-now/SKILL.md` completely and follow it as the canonical skill.
Resolve every relative path in that file from its `.codex/skills/silk-now/` directory, not from this
wrapper. When the canonical workflow requires subagents or a visible plan, use Claude Code's
corresponding agent and task-tracking facilities while preserving the same coordinator boundaries.
