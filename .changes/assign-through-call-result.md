---
bump: patch
---

Allow assigning to an element, field or referent reached through a `&mut` reference or slice a call returns, as in `items.asMutSlice()[0].value = 7`.
