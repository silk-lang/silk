---
bump: patch
---

Make `HashMap` lookups and inserts faster: an entry no longer stores its hash, so it takes a third less memory for 8-byte keys and values.
