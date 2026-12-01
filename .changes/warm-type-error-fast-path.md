---
bump: patch
---

Speed up warm `silk check` runs after local body type errors by reporting safe single-callee MIR rejections directly in incremental discovery replay instead of falling back to a full whole-program discovery walk.
