# Tools for `silk verify` and the borrow checker

These look for wrong proofs, for borrows that outlive their value, and for
contracts that promise too little. The [validation guide](../../docs/verification-validation.md)
describes the PR, release, nightly and weekly profiles, their gates and how
to replay findings. Run individual tools while working on a change and
reduce each finding to a small regression case.

[The handoff](../../docs/verification-handoff.md#keep-checking) says which one
to run after which change, what each cannot see, and what is still open.

    tools/verify/campaign.py path/to/silk --profile pr  # finite probe and verifier regressions
    tools/verify/gaps.py path/to/silk             # the known gaps: open, closed or broken
    tools/verify/corpus.py path/to/silk           # programs that try to break the borrow checker
    tools/verify/fuzz_programs.py path/to/silk    # random programs: proofs against real runs
    tools/verify/fuzz_solver.py path/to/silk      # random contracts: Silk against Z3
    tools/verify/check_bytes.py path/to/silk FILE  # independent source check for small u8 or i8 contracts
    tools/verify/check_translation.py path/to/silk # complete counterexample sets against native execution
    tools/verify/check_rules.py path/to/silk      # rewrite rules against Z3
    tools/verify/compare_z3.py path/to/silk       # the questions of the real contracts against Z3
    tools/verify/compare_z3.py path/to/silk FILE --check-solver --confirm-unsat  # require external confirmation of refutations
    tools/verify/mutate.py path/to/silk           # changes that no contract notices
    tools/verify/coverage.py path/to/silk         # code without contracts

`gaps.py` and `corpus.py` are quick checks with stored answers; `--write`
stores new ones. `STDLIB` names another standard library than that of this
checkout. The rest of each tool is explained by `--help`.

Needs Python 3.12 or newer and Linux; `gaps.py` needs `valgrind` for run rows
(use `--verify-only` to skip them), and
`check_translation.py`, `fuzz_solver.py`, `check_rules.py` and `compare_z3.py` need Z3
(`python3 -m pip install z3-solver`). Python, because Z3 has a package for it
and the rest only starts programs and compares what they print.

[`check_bytes.py`](../../docs/verification-validation.md#checking-a-byte-function-from-source)
uses Python integer operations to evaluate source directly, independently
of the Silk compiler under test. It needs no solver package.

The optional `--confirm-unsat` mode of `compare_z3.py` also needs
`python3 -m pip install cvc5`. See [what the tool confirms](../../docs/proof-certificates.md#rechecking-the-integer-comparisons-externally).

- `gaps/`: one small program for each gap that was found, open or closed, and next to it a correct one
  whose answer must not change.
- `patches/`: changes that were tried and are not merged. Delete a patch when
  it lands.
- `corpus.tar.xz`: the programs of `corpus.py`. `--unpack DIR` writes them out.
