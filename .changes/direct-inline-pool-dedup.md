---
bump: patch
---

Fix undefined symbol link errors in optimized direct-backend builds when a function is called with multiple lifetime patterns (such as `'static` and local borrows) and enters the SSA inline pool.
