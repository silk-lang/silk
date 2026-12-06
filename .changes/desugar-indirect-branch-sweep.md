---
bump: patch
---

Fix SSA verification failures (`Rule.Placement`) when compiling computed `goto` (`&&label` / `goto *p`) with `--backend=direct -O0 -g` by sweeping removed instructions in `SsaData.desugarIndirectBranch` and `SsaData.switchOnTableIndex`.
