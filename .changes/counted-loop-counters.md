---
bump: patch
---

A checked build no longer checks for overflow on a counter that a counted loop steps by one at most once per iteration, such as `count = count + 1` in `while i < text.length { ... i = i + 1 }`. The counter starts at zero and is at least as wide as the index, so it can never pass the index, and the loop can now vectorize: counting a byte in 16 MiB went from 335 ms to 195 ms, the same as an `unchecked` build.
