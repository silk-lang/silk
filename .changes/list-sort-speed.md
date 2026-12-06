---
bump: patch
---

Make `List.sort` about 2.8 times faster: it insertion-sorts short runs and merges whole elements without an index permutation.
