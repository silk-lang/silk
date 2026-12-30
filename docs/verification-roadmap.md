# Silk prover reliability plan

The baseline is revision `7dee5ff89`. The verifier suite has 65 questions, 30 open and zero regressions. On Linux the strict library audit leaves 37 contracts and 491 callers unknown. A caller can have several reasons for an unknown result. Count distinct goals separately from diagnostics.

## Progress and next decision

The first two changes to private state closed two rows, covering five previously undecided claims. The suite now reports 28 open questions and zero regressions. All 634 library audit verdicts stayed the same. The first unknown call in 391 proofs is now identified at its source. Of those notes, 38 name a callee and 353 refer to indirect calls. These counts describe the first such call per proof, so one line can appear many times.

**Next, investigate allocator dispatch.** The first unknown call in 27 proofs occurs at [`AllocRef.realloc`](../stdlib/mem/allocator.silk#L141). Trace one known implementation through the copy into a dynamic interface. Use a second case with an unknown allocator to check that the verifier still requires evidence about the callee. Measure changes by distinct audit verdicts. Resolving the first call may reveal another assumption.

## 1. Make an undecided result actionable

* [x] Point each audited proof at its first call with unknown behavior. Name the callee when possible and distinguish an indirect call whose target is unknown. Check the location across files and ensure repeated runs agree.
* [x] Explain why a function called from a clause can exceed the loop limit even if it has an invariant. Preserve the genuine failure in `prove_loop_in_clause.silk`.
* [x] Compare the audit against the baseline. Diagnostics alone should change no verdicts.

## 2. Improve proofs of private state

* [x] Model integer atomic operations on live local storage that has never been exposed. Keep shared and uncertain locations conservative. Check both outcomes of a comparison, repeated reads and a value that a different thread may change.
* [x] Separate the addresses of distinct live, nonempty local objects for `prove_mem_swap.silk`. Require explicit lifetimes for locals. Check ended slots, zero-size values, shared inputs and one-past addresses.
* [ ] Track references inside large by-value arguments across calls. Check the receiving implementation before allowing another borrow. Repeat the service-loop cases for Linux, Windows and wasm64.

## 3. Extend arithmetic and value handling

* Start with signed products on bounded intervals, then products where both factors change. Check every rule against wraparound and an independent solver. Keep the false examples in `prove_product_bounds.silk` unproved.
* Follow with quotient and remainder identities, bit parity and nested value descriptions. Check inactive enum payloads and arrays across the register boundary. Track unsupported widths and floating-point operations separately.
* Leave budget increases until the same questions have been measured at both budgets. Record time, peak memory and newly decided cases.

## 4. Strengthen what the contracts promise

* Classify the 79 surviving edits from the 235-edit sample with seed 171027. Start with constant folding, scanners and collection updates. Separate edits that preserve behavior from examples where a contract accepts a wrong answer.
* Add an independent expected result for each confirmed omission. Recheck unchanged implementations and repeat the same edits. Keep examples that still pass visible.
* Use the audit to prioritize heavily used helpers. Add precise input conditions and check their callers. Record changes in unknown, conditional and partial counts separately.

## 5. Check the whole proof path

* Keep checking SAT evidence. Extend independent checking to the word-level reasoning and source translation that precede SAT. Compare against executed examples, including incorrect claims and controlled changes to the verifier.
* Run the [validation profiles](verification-validation.md) on the same revision. Confirm exit status, cache consistency, solver disagreements, checked evidence and [known gaps](verification-handoff.md). Report unresolved cases separately.
* Run the full scheduled profiles on hosted CI when available. Review the remaining language features, target limitations and performance work in the handoff as separate changes.

Any incorrect proof takes priority over this order. Preserve a reproducer, fix the underlying rule and check the affected targets before expanding coverage.
