---
bump: patch
---

Fix Windows `optimization = "speed"` builds with the bundled clang failing with `unknown argument: '-cc1'` unless `SILK_CLANG` is set.
