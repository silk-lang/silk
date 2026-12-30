# Arithmetic proofs in Silk

Silk simplifies bit-vector expressions before it asks the solver for an answer. A mistake in a simplification can survive a second check of the solver's input. For that reason [check_rules.py](../tools/verify/check_rules.py) compares the expression **before** rewriting with the actual result of [term.silk](../compiler/src/lang/verify/term.silk). Z3 looks for inputs on which they disagree.

## What changed

* Signed division and remainder of two sign-extended operands can run at one bit more than the wider original operand. That bit holds the positive quotient of the minimum divided by −1. The verifier keeps at least 32 bits when narrowing so the whole-word reasoner still recognizes the quotient times the divisor plus the remainder in ordinary 32-bit expressions. It sign-extends the result to the requested width. The solver's bit-vector definitions for zero divisors are preserved. Silk's separate checks for invalid division still apply.
* Filling the high bits with ones exactly when the sign bit is set counts as sign extension. This lets the verifier compare the compiler's hand-written sign extension with a signed cast.
* Polynomial cancellation also works against constants. To compare a product of a zero-extended sum with the expanded product, first check the identity at full width. If the narrow sum wraps at bit `b`, the difference is the factor times `2^b`. Equality at width `w` then requires the bottom `w - b` bits of the factor to be zero.
* For unsigned `x` and `k < 2^b`, the bits above the lowest `b` bits of `x * k` represent at most `x`. Wrapping the product or truncating the high part can only decrease this value.
* A rotation preserves the number of ones. For shifts joined by OR the verifier checks that they use the same input and opposite counts modulo the word width. This includes a zero count and an optional branch that keeps the original word.

Six previously undecided checks in the [gap suite](../tools/verify/gaps/) now prove at the default budget. They cover signed quotient and remainder, cancellation, distributivity after widening, the high half of a 128-bit product and a rotation with a variable count. All seven false contracts in those four files still fail. Six other checks in `prove_product_bounds.silk` remain undecided, including signed bounds and comparing two products when both factors change.

## What is covered in Silk itself

| Code | Contract |
| --- | --- |
| [Constant folding](../compiler/src/backend/ssa_folding.silk) | For all 32-bit input patterns, signed division and remainder reject zero divisors and minimum divided by −1. Otherwise they agree with a 128-bit reference truncated to 32 bits. |
| [Unsigned high-half multiplication](../compiler/src/backend/ssa_folding.silk) | Each of the four 32-bit partial products agrees with its expected high word in isolation. Multiplying two all-ones words also checks carries. These cases catch a reversed middle-word shift but leave general pairs of 64-bit inputs open. |
| [AArch64 branches](../compiler/src/backend/aarch64_encode.silk) | Each of the three branch range checks accepts exactly the displacements that round-trip through its signed word field, using machine-width address arithmetic. |
| [Heap](../compiler/src/driver/heap.silk) | The selected size class gives a multiple of 16 bytes and its index fits the local table exactly up to the size limit. Eligibility requires a nonzero size at most the size limit and a requested alignment from 1 to 16. |
| [ELF input](../compiler/src/driver/elf_input.silk) | A recognized load has room for the instruction prefix and four-byte displacement. Checking the remaining length also rejects an offset near the machine maximum where adding four could wrap. |
| [Layout](../stdlib/mem/layout.silk) | Rounding up returns the least aligned address at or above the input, or fails on invalid alignment or overflow. |
| [Verifier terms](../compiler/src/lang/verify/term.silk) | Masks have the intended low bits for widths 0 through 128. The power-of-two test agrees with counting one set bit. |

These contracts cover specific functions. For example, the heap proofs do not show that every allocation is safe, and the branch proofs do not validate an entire emitted program.

## Recheck

Run from the repository root with a newly built compiler in `$silk`. Install Python's `z3-solver` for the independent checks. The full gap suite also uses Valgrind.

```sh
"$silk" verify --no-cache --stdlib stdlib --root compiler/src --budget 30000000 compiler/src/main.silk
"$silk" verify --no-cache --stdlib stdlib --root stdlib stdlib/tests.silk
python3 tools/verify/gaps.py "$silk"
python3 tools/verify/check_rules.py "$silk" --mode named --seconds 35 --seed 237481 --z3-ms 2000 -j 2
python3 tools/verify/fuzz_solver.py "$silk" --seconds 35 --seed 754511 -j 2
```

One run of the named checks generated 1,750 terms. Z3 confirmed 1,453 changed terms and left one open. A separate run generated 1,260 source contracts and found no disagreement. Z3 left 80 questions open and Silk reported four unknowns, with three questions in both groups. The seeds reproduce the input sequence. The time limits affect the number tested. These checks sample the implementation and leave room for undiscovered errors.
