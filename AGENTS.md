# AGENTS.md

## Repository Overview

Silk is self-hosted. Use a working Silk compiler or the seed described in
`compiler/README.md`. The bootstrap check compares independent builds of
the same compiler sources on Direct and LLVM.

- `compiler/src/c/` is the baseline C compiler (`silk cc ...`); keep it pure C (no `silk`-specific features), and backport any general compiler, caching, or infrastructure improvements valid for C so A/B comparisons remain honest.
- `compiler/src/lang/` is the evolving `silk` language compiler (`silk ...`), reusing `c.*` preprocessing and leaf utilities during transition.
- `compiler/src/backend/` and `compiler/src/driver/` provide the shared SSA IR, optimization passes, direct backends/linkers (AArch64/Mach-O, x86_64/ELF, WebAssembly), and LLVM bitcode backend.
- See `docs/invariants.md` for `silk`'s module system, visibility, and incrementality invariants.

## Tests and CI

Tests and CI carry a very high cost and must not be added lightly, as they meaningfully impact the development cycle.
Before adding or modifying a test or CI step — or when reviewing checks added by other agents — make sure you can clearly answer each of the following:

- **Contract:** What observable behavior, invariant, or independent contract does this check verify?
- **Regression:** What credible regression would make it fail?
- **Gap:** Why does no existing check catch that regression?
- **Non-duplication:** Is each new check the only one catching its regression (no overlapping coverage)?
- **Language choice:** If the check requires a language other than Silk, why could it not be written in Silk instead?
- **Caching and invalidation:** What inputs can change this check's result, what inputs cannot, and is each case properly cached so the check never runs unnecessarily (except where caching costs more than re-executing)?
- **Setup reuse:** Are there other related tests that can share the same setup so expensive preparation work is reused as much as possible?
- **Portability and ergonomics:** Can this check be easily run in any environment (unless it specifically validates an environment-specific invariant) by someone with little knowledge of this codebase? Any prerequisite must either be resolved automatically by the task that runs it, or explicitly state what is required and how to obtain it.
