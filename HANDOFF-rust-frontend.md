# Rust frontend (`vel rustc` / `vel rs`) - handoff

Branch: `exp/rust-frontend` (experimental, off `main`). Compiler: `compiler/src/rust/`.

## Goal
Complete Rust frontend reusing Vel's SSA IR/optimizer, Direct backends (x86_64/AArch64/Wasm), in-process linkers and LLVM bitcode engine. Must match `rustc` (1.100.0) behavior exactly and compile many times faster than rustc on both `--backend=direct` and `--backend=llvm`. Any optimization useful to `vel` or `vel cc` must be done for all three (shared layers, or symmetric backports; `compiler/src/c/` stays pure C).

## State
Done (verified earlier): lexer, parser, macro_expand (incl. macro_rules, 9 derives), resolve, metadata (.vrmeta/.vrlib), layout, const_eval, traits, typeck, mir_build, borrowck, mono, lower_ssa, codegen/runtime (dual backend, parallel CGUs), driver, own sysroot (`sysroot/{core,alloc,std}`), CLI dispatch in `main.vel`, `rust_tests` in `tasks.vel`, one-line i128 fix in `backend/bitcode.vel`. Harness: `tools/rust-crates-bench.py`, `compiler/src/rust/tests/{mod,differential}.vel`; 18 crates cloned to `build/rust-crates/` (gitignored; re-clone via the script). Rustc baseline passes 18/18 crates + 12/12 negative.

IN FLIGHT / UNVERIFIED at stop time (workers were killed mid-task):
- Latest edits to `typeck/mir_build/borrowck/macro_expand/resolve` (frontend-fixer-6) pass their unit tests (50/50) but `build/release/vel` was NOT rebuilt after them.
- `lower_ssa.vel:~7953`: test block references undeclared `pushRvalueOperands` -> full `compiler/src/rust/mod.vel` test build fails. Fix first.
- `mono.vel:3210` was fixed (Rvalue.Ref/RawPtr, projLen) but untested.
- sysroot-fixer's 5 sysroot fixes (bool BitAndAssign etc., atomic cmpxchg orderings, LayoutErr, addr_of!, core::arch::x86_64 __m128i) - status unknown; check `git diff`/files and verify with `/opt/cargo/bin/rustc -D warnings`.
- Not yet done: const_eval `TyAstKind.TraitObject` (std/src/thread/scoped.rs:126, silent failure), external `cfg_if!` `$crate` macro round-trip in metadata.vel (crc32fast), base64 CTFE.

Last parity result (before the fixes above): `rust.diff` 0/46 and crates parity all `SYSROOT_FAIL` because `sysroot/std` failed (8 borrowck false positives, listed in board #135). core and alloc build on Direct and LLVM.

## Perf (early, synthetic, pre-optimization)
Direct -O0/-O2: 20x/14x faster than rustc on tiny input, ~4x on 1,127 LOC. LLVM -O2: 2.3x on tiny, ~1x on 1,127 LOC (serial 1-CGU LLVM codegen dominates; frontend only ~18ms; `-C codegen-units=4` halves it). No real-crate numbers yet; the "many times faster" goal is NOT yet shown for LLVM.

## Next steps
1. Fix test compile error, `vel fmt --check compiler/`, rebuild `build/release/vel` (`tools/build-vel.sh ./build/stage0/bin/vel`; stage0 via `tools/build-stage0.sh`). Use `--no-cache` / clear `.vel-cache` after struct-layout changes (stale cache causes <1ms crashes).
2. Get `core -> alloc -> std` building, then `rust.diff` and `python3 tools/rust-crates-bench.py --mode=parity --tier=tier1|tier2|all`; fix gaps.
3. Perf wave: default adaptive CGUs, TargetMachine/PassBuilder reuse, lazy .vrmeta loading, etc.; benchmark with `--mode=bench`; backport shared wins to `lang/` and `c/`.
4. Final: all suites with `--cfg allocChecks --no-cache` (`driver.linux_link` tests need `ld.lld`, absent on that VM), empty/audited diff in `compiler/src/c/`.
