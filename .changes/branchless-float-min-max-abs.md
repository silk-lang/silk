---
bump: patch
---

Lower `f32`/`f64` `min`, `max`, and `abs` without conditional branches using IEEE intrinsics (`llvm.minimum`, `llvm.maximum`, `llvm.fabs`) and branchless canonical NaN selection.
