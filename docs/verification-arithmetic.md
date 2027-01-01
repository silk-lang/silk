# Arithmetic proofs in Silk

Silk simplifies bit-vector expressions before it asks the solver for an answer. A mistake in a simplification can survive a second check of the solver's input. For that reason [check_rules.py](../tools/verify/check_rules.py) compares the expression **before** rewriting with the actual result of [term.silk](../compiler/src/lang/verify/term.silk). Z3 looks for inputs on which they disagree.

## What changed

* Signed division and remainder of two sign-extended operands can run at one bit more than the wider original operand. That bit holds the positive quotient of the minimum divided by −1. The verifier keeps at least 32 bits when narrowing so the whole-word reasoner still recognizes the quotient times the divisor plus the remainder in ordinary 32-bit expressions. It sign-extends the result to the requested width. The solver's bit-vector definitions for zero divisors are preserved. Silk's separate checks for invalid division still apply.
* Filling the high bits with ones exactly when the sign bit is set counts as sign extension. This lets the verifier compare the compiler's hand-written sign extension with a signed cast.
* Polynomial cancellation also works against constants. To compare a product of a zero-extended sum with the expanded product, first check the identity at full width. If the narrow sum wraps at bit `b`, the difference is the factor times `2^b`. Equality at width `w` then requires the bottom `w - b` bits of the factor to be zero.
* For unsigned `x` and `k < 2^b`, the bits above the lowest `b` bits of `x * k` represent at most `x`. Wrapping the product or truncating the high part can only decrease this value.
* A rotation preserves the number of ones. For shifts joined by OR the verifier checks that they use the same input and opposite counts modulo the word width. This includes a zero count and an optional branch that keeps the original word.
* The low bit of a population count equals the XOR of all the input bits. The verifier follows bit positions through slices, padding, concatenation and XOR, cancelling repeated contributions in pairs. It only accepts a match when each bit of the same input occurs an odd number of times.

## Widening a quotient and its divisor

For unsigned `q = a / b` with `b != 0`, the product `q * b` fits in the original width because it is at most `a`. The verifier can compute that product before zero extension. It must use the same divisor. Negating `b` in the narrow type can make the product too large.

The [regression](../tools/verify/gaps/proof_widened_quotient.silk) uses 32-bit values `a = 8`, `b = 2`. Negating `b` gives 4,294,967,294. Widening both operands before multiplying by the quotient 4 gives 17,179,869,176. Multiplying first in 32 bits and then widening gives 4,294,967,288. The old rewrite discarded the high word and proved a false equality. The named `widened_quotient` checks in `check_rules.py` also exercise negation after extension. To rerun only the Silk example, use `python3 tools/verify/gaps.py "$silk" --only widened_quotient`.

## Arithmetic under assumptions

The [whole-word reasoner](../compiler/src/lang/verify/reason.silk) can use facts that hold only in the current branch. It computes signed product bounds at the four corners of the factor intervals. Two signed operands of at most 64 bits multiply exactly in 128 bits. If any corner falls outside the signed result type, the reasoner skips that bound. When a comparison has been converted to an unsigned one, it uses the original signed interpretation only when the sign is known.

For unsigned products, each factor must be bounded and the product must fit before the order of both factors establishes the order of the results. Applying the rule first to squares then to their products with the original factors covers cubes. Exact unsigned squares also reflect the order of their inputs. A sum of two squares is at least twice the product when the sum cannot wrap, since the squared difference is nonnegative.

Bounds also allow cancellation of a nonzero divisor after multiplication and combination of successive divisions by nonzero divisors. Both require the relevant product to fit. Taking remainders before adding or multiplying preserves the final remainder when the unreduced expression fits. The verifier checks that the moduli match. It still checks division by zero separately. It consults at most 64 recent facts for these bounds, so it can miss a useful fact in a large conjunction.

At the default budget all nine valid [product bounds](../tools/verify/gaps/prove_product_bounds.silk), three [remainder and division identities](../tools/verify/gaps/prove_remainders.silk) and three [parity checks](../tools/verify/gaps/prove_parity_chain.silk) prove. Eight wraparound cases produce counterexamples. For instance, `65536 * 65536` in 32 bits equals zero, so even equality of squares does not imply equality of the inputs without bounds. The false `wrongSum` remains unknown. An input of `a = b = 1` and `n = 2` breaks it. The reasoner still lacks a general proof for [multiplication assembled from partial products](../tools/verify/gaps/prove_product_by_parts.silk).

## What is covered in Silk itself

| Code | Contract |
| --- | --- |
| [Constant folding](../compiler/src/backend/ssa_folding.silk) | For all 32-bit input patterns, signed division and remainder reject zero divisors and minimum divided by −1. Otherwise they agree with a 128-bit reference truncated to 32 bits. |
| [Unsigned high-half multiplication](../compiler/src/backend/ssa_folding.silk) | Each of the four 32-bit partial products agrees with its expected high word in isolation. Multiplying two all-ones words also checks carries. These cases catch a reversed middle-word shift but leave general pairs of 64-bit inputs open. |
| [AArch64 branches](../compiler/src/backend/aarch64_encode.silk) | Each of the three branch range checks accepts exactly the displacements that round-trip through its signed word field, using machine-width address arithmetic. |
| [Heap](../compiler/src/driver/heap.silk) | The selected size class gives a multiple of 16 bytes and its index fits the local table exactly up to the size limit. Eligibility requires a nonzero size at most the size limit and a requested alignment from 1 to 16. |
| [ELF input](../compiler/src/driver/elf_input.silk) | A recognized load has room for the instruction prefix and four-byte displacement. Checking the remaining length also rejects an offset near the machine maximum where adding four could wrap. The check of the section headers, which all readers of an object or a shared library rely on, reads only inside the file, whatever the header says. |
| [Layout](../stdlib/mem/layout.silk) | Rounding up returns the least aligned address at or above the input, or fails on invalid alignment or overflow. |
| [Verifier terms](../compiler/src/lang/verify/term.silk) | Masks have the intended low bits for widths 0 through 128. The power-of-two test agrees with counting one set bit. |

These contracts cover specific functions. For example, the heap proofs do not show that every allocation is safe, and the branch proofs do not validate an entire emitted program.

## Recheck

Run from the repository root with a newly built compiler in `$silk`. Install Python's `z3-solver` for the independent checks. The full gap suite also uses Valgrind.

```sh
"$silk" verify --no-cache --stdlib stdlib --root compiler/src --budget 30000000 compiler/src/main.silk
"$silk" verify --no-cache --stdlib stdlib --root stdlib stdlib/tests.silk
python3 tools/verify/gaps.py "$silk"
python3 tools/verify/check_rules.py "$silk" --mode named --seconds 45 --seed 3311 --z3-ms 3000 -j 2
python3 tools/verify/fuzz_solver.py "$silk" --seconds 35 --seed 937771 -j 2
```

One run of the named checks generated 5,250 terms. Z3 confirmed 4,460 changed terms and timed out on one long sum. An independent check of that sum succeeded by proving that the two differences being compared to zero were negatives of each other. A separate run generated 1,080 source contracts and found no disagreement. Z3 left 87 questions open, including five that Silk also left open. The seeds reproduce the input sequence. The time limits affect the number tested. These checks sample the implementation and leave room for undiscovered errors.
