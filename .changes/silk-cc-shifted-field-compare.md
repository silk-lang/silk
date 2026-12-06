---
bump: patch
---

Optimized C code checks an unsigned range of a shifted-out field on the whole value: `(int)(v >> 47) >= -8`-style NaN-boxed tag checks become one compare of `v` against a constant, with no shift and no copy of `v`. `silk cc --backend=direct -O2` runs QuickJS Richards in 15.3 G instructions instead of 15.6 G, and GameBoy in 57.7 G instead of 58.7 G.
