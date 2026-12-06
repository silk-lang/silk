---
bump: patch
---

`silk cc --backend=direct -O2` runs interpreter loops faster: values passed back to a loop are computed at the end of their block, unused dispatch table reads are dropped, 64 -> 32 bit truncations fold into 32-bit compares, and 64-bit constants load straight into the destination register. QuickJS Richards goes from 18.2 G to 16.1 G instructions. `-g` at `-O2` now also emits line tables on the direct backend.
