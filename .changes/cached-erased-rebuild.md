---
bump: patch
---

A cached `silk build` or `silk task` with nothing changed no longer lowers every function again to close the program's erased (`&any`) member sets; it costs about what loading the cache and linking cost.
