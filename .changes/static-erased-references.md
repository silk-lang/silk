---
bump: patch
---

Support `&'static any I` erased interface references in `const` declarations and `static fn` data, and reject structs containing `&any I` at foreign and reflection boundaries.
