---
bump: patch
---

Fix Windows debug builds that use `mulAdd`, such as `f32x8.mulAdd`, failing to link with an undefined `fmaf` or `fma`.
