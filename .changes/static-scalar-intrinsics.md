---
bump: patch
---

Evaluate all sealed scalar intrinsics (wrapping and saturating arithmetic, shifts, rotations, high multiplication, floating-point operations, float/integer conversions, and `char.fromU32`) during static evaluation, and report `SEM0176` when static code reaches `Intrinsic.trap` or a runtime-only intrinsic instead of failing with an internal compiler error.
