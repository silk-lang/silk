---
bump: patch
---

Share native C/C++/ObjC `.o` files across checkouts in `$SILK_HOME/cache/v1/native/` using two-level manifests, `-ffile-prefix-map`, immutable `publishIfAbsent` objects, shadowing invalidation, and post-compile source/timestamp revalidation.
