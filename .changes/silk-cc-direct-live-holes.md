---
bump: patch
---

`silk cc --backend=direct -O2` gives values live ranges with holes: a value is only kept in its register in the blocks where it is live, so another value can use that register in between. Loop counters and interpreter state stop being copied on every iteration and spill less. QuickJS JS_CallInternal stack accesses drop from 11.3k to 6.1k instructions, and Richards goes from 16.1 G to 15.6 G instructions.
