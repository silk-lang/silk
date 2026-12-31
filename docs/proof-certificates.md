# Checking SAT refutations

When `Sat.solve` answers `Unsat`, a second implementation has checked that no assignment satisfies the given clauses together with the query assumptions. This applies to the SAT calls for both exact and approximate circuits. A failed check gives `Unknown` and disables further answers from that solver until reset. Allocation errors propagate to the caller.

This guarantee starts at the clauses supplied to `Sat.addClause`. It relies on the checker, the supplied formula and assumptions, and their correct execution. It leaves the translation from Silk to clauses, including symbolic execution, rewriting and bit blasting, in the trusted code. Some questions are answered entirely by those earlier stages. A contract marked `proved` can therefore have zero SAT certificates. See [what a proof takes for granted](verification.md#what-a-proof-takes-for-granted).

## What the checker does

[The search](../compiler/src/lang/verify/sat.silk) records every learned clause, even ones it later forgets. [The checker](../compiler/src/lang/verify/rup.silk) keeps its own copy of the original clauses before search simplifies them, and has its own assignments and clause index. The checker infers a literal only by reading a clause whose other literals are all false.

1. For each proposed lemma in order, temporarily assume every literal in it is false. Use unit propagation to look for a conflict. This is **reverse unit propagation** (RUP).
2. If a conflict occurs, every model of the preceding clauses satisfies the lemma. Undo the temporary assignments and add the lemma permanently. Reject the proof if a step fails.
3. Only after checking every lemma, assume the literals of the query and require a conflict by unit propagation. Undo these assignments too.

By induction, adding the lemmas preserves every model of the original clauses. The final conflict rules out all models satisfying the query. A query can be refuted with an empty proof when propagation alone suffices.

An empty stream `[]` has no clauses. The single word `[0]` encodes one empty clause. In the input formula this clause makes the formula contradictory. In the proof it is a lemma that must pass RUP without any query assumptions. Valid lemmas alone never suffice unless the final conflict also follows. Even after finding a conflict, the checker validates the remaining clause lengths, literals and query assumptions.

The checker reserves space to record one assignment per variable before propagation. This keeps rollback independent of allocation, even when checking a temporary assumption would otherwise exhaust memory. The checker reuses the checked prefix between calls. Additional input clauses can only restrict the models. No lemma depends on a temporary query assumption, so changing assumptions needs no new proof of earlier lemmas. Circuit construction folds literals using only permanent assignments established by the checker. Replay costs extra time outside the SAT search budget, and storage grows with the input and the learned clauses until reset. Use `silk verify --timings --no-cache` to see the counts on a fresh run. A cached proof contributes zero to both counts. The internal solver counters `certified` and `rejected` count SAT refutations accepted and rejected during replay.

## Replaying a certificate separately

Immediately after `Unsat`, take `Sat.certificate()` and call `rup.verify(allocator, variables, formula, proof, assumptions)` from `lang.verify.rup` with the variable count, original clauses and assumptions retained independently by the caller. The returned proof slice borrows solver storage. Copy it before reusing the solver if needed. This is an in-memory interface. The ordinary verification cache stores results and the command line does not export these proofs.

Both the formula and the proof are sequences of `u32` words. Each clause starts with its number of literals, followed by the literals. Variable `i`, numbered from zero, has positive literal `2*i` and negative literal `2*i+1`. The assumptions are just a slice of literals. The final conflict is implicit. A truncated clause or an out-of-range literal fails the check.

For example, the four clauses below exclude all four assignments to two variables. The single lemma says the first variable must be true. Assuming it false forces both values of the second variable from the first two clauses. Adding the lemma then gives a conflict from the last two.

```silk
const formula = [12]u32 { 2, 0, 2, 2, 0, 3, 2, 1, 2, 2, 1, 3 }
const proof = [2]u32 { 1, 0 }
expectTrue(expectOk(rup.verify(a, 2, formula[..], proof[..], proof[..0])))
```

Run the SAT tests from the repository root with a working Silk compiler.

```sh
silk test --stdlib stdlib --root compiler/src compiler/src/lang/verify/mod.silk --filter verify.sat
```

The tests compare incremental queries with exhaustive enumeration, exercise a long refutation under an assumption, replay a certificate separately, and inject bad evidence and a false search result.
