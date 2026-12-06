---
bump: minor
---

Support `safety = "unchecked"` on every target: integer `+`, `-`, `*` and negation wrap instead of trapping, while division, conversions and indexing still check.
