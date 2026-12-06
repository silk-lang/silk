---
bump: patch
---

`silk cc --backend=direct -O2` folds an address sum made in another block into the loads and stores that use it, so `sp[-1]` read in several interpreter handlers no longer keeps `sp - 8` in a register beside `sp`. QuickJS Richards runs in 13.9 G instructions instead of 15.3 G, GameBoy in 53.1 G instead of 57.7 G.
