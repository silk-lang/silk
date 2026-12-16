# Rust frontend (`vel rustc` / `vel rs`) - handoff

Branch: `exp/rust-frontend` (off `280c6d9` on `main`). Compiler: `compiler/src/rust/`.

## Goal
Complete Rust frontend reusing Vel's SSA IR/optimizer, Direct backends (x86_64/AArch64/Wasm), in-process linkers and LLVM bitcode engine. Must match `rustc` (1.100.0) behavior exactly and compile many times faster than rustc on both `--backend=direct` and `--backend=llvm`. Any optimization useful to `vel` or `vel cc` must be done for all three (shared layers, or symmetric backports; `compiler/src/c/` stays pure C; currently `git diff --stat -- compiler/src/c/` is empty).

## State (verified at `#122` on clean `-O2` `build/release/vel`, before final 4-crate in-flight edits)
- Formatting & Sysroot: `vel fmt --check compiler/` exit 0; `sysroot/{core,alloc,std}` pass `/opt/cargo/bin/rustc --crate-type rlib --edition 2021 -D warnings`. `core -> alloc -> std` build cleanly on Direct (`-O0`/`-O2`) and LLVM (`-O0`/`-O2`).
- Unit suites (`--cfg allocChecks --no-cache`): `rust.` **114/114** PASS (`0` leaks), `rust.tests ` **18/18** PASS. (`driver.linux_link` fails only because `ld.lld` is absent on this VM.)
- Differential suite: `rust.diff` **46/46 PASS** across Direct (`-O0`/`-O2`) and LLVM (`-O0`/`-O2`) vs `rustc`.
- Negative compile-fail suite (`tools/rust-crates-bench.py`): **12/12 PASS**.
- Upstream crates (`tools/rust-crates-bench.py --mode=parity --tier=all`, all 6 configs `rustc-O0/O2`, `vel-direct-O0/O2`, `vel-llvm-O0/O2`):
  - **14/18 PASS 100%**: `cfg-if`, `fnv`, `itoa`, `ryu` (incl. 5/5 `tests/*.rs`), `adler2`, `hex`, `byteorder`, `crc32fast`, `base64`, `memchr`, `smallvec` (incl. 66/66 `src/tests.rs`), `regex-lite` (incl. 65/65 tests), `fastrand`, `hmac-sha256`.
  - **4/18 remaining** (all 4 already build `rlib` `rc=0`):
    1. `bitflags`: `DRV_COMPILE_DRIVER` (`bitflags!` expansion errors `E0277`/`E0308`/`E0080`/`E0599` in `driver_bitflags.rs`).
    2. `once_cell`: `DRV_COMPILE_DRIVER` (`E0080: unsupported function call in constant evaluation` on `SyncLazy::new(|| vec![...])` / `SyncOnceCell::new()`).
    3. `semver`: `TEST_FAIL` (`E0433` `mod util;` / `mod node;` in `tests/*.rs`; `lib`, driver, and `test_autotrait.rs` PASS).
    4. `unicode-width`: `TEST_FAIL` (`lib --test` >180s timeout on 20,171-entry `static NORMALIZATION_TEST` in `src/gen/tables_test.rs`; `lib`, driver, and 36/36 `tests/tests.rs` PASS). Profiled hotspots:
       - `mir_build.vel:8866`: lowers `NORMALIZATION_TEST` into ~221,882 `MirLocal`s and ~665,000 statements in `bb0` (should emit constant `MirConst` directly when `const_eval` already evaluated the static).
       - `borrowck.vel`: `PlaceTree.findOrPushChildWithEnv` (`2011`) linearly scans `0..nodes.len()` (~22B iters); `stmtLiveSlots` (`4813,4976`) allocates ~18.4 GB (`665k * 222k` bits); `propagateOrigins` (`4323`) / `lookupStmtLoan` (`3846`) / `checkLoanConflictsOnPlace` (`3928`) scale quadratically.
       - Secondary `O(R^2)` rodata/reloc scans: `const_eval.vel:3335` (`materializeRelocTarget`) and `lower_ssa.vel:836` (`addRodataBytes`).

## In-flight / Unverified at stop time (committed on `exp/rust-frontend`)
- Edits on disk from the final 4-crate wave (`parser/mod.vel` for `semver` non-`lib.rs`/`main.rs` crate-root `mod` paths, plus in-progress edits in `const_eval.vel`, `traits.vel`, `typeck.vel`, `mir_build.vel`, `borrowck.vel` for `once_cell`/`bitflags`/`unicode-width --test`).
- Post-stop fast checks passed: `git status -s -u` clean (`0` untracked), `vel fmt --check compiler/` exit 0, `compiler/src/c/` diff empty, `stage0` Direct `-O0` compile of `compiler/src/main.vel` exit 0, and `compiler/src/rust/mod.vel -- --filter=rust.` **114/114 PASS**.
- NOT yet done after those edits: rebuilding `-O2` `build/release/vel` (`rm -rf .vel-cache && tools/build-vel.sh ./build/stage0/bin/vel`) and re-running `--mode=parity` on `bitflags`, `once_cell`, `semver`, `unicode-width`, plus full `rust.diff` & `--mode=parity --tier=all`.
- Other non-blocking notes:
  - Valgrind on `decodeVrmirWithMeta` (`SystemAllocator`): LLVM `-O0` 0 errors / 0 leaks; Direct `-O0` flagged uninit jump in `backend/ssa_idioms.vel` (`vectorizePointerRun`), though binary output passes.
  - Pre-optimization `--mode=bench` baseline on real crates has not yet been collected.

## Next steps
1. Verify/finish the last 4 crates (`bitflags`, `once_cell`, `semver`, `unicode-width --test`), `rm -rf .vel-cache && tools/build-vel.sh ./build/stage0/bin/vel` (stage0 via `tools/build-stage0.sh`), and confirm **18/18** `--mode=parity --tier=all` + **46/46** `rust.diff` + **12/12** negative.
2. Perf wave: run `tools/rust-crates-bench.py --mode=bench` + `--trace` phase timings (on `-O2` `build/release/vel` without `--cfg allocChecks`); optimize shared LLVM backend (`TargetMachine`/`PassBuilder`/daemon reuse, adaptive default CGUs), lazy `.vrmeta` loading, `const_eval`/`lower_ssa` `O(R^2)` rodata scans; backport shared wins to `lang/` and `c/` (keeping `c/` pure C). Re-verify `--mode=bench` and `--mode=parity --tier=all`.
3. Final: `vel fmt --check compiler/`, clean rebuild, all 6 layer suites (`semantic`, `backend`, `driver`, `c`, `lang`, `rust`) with `--cfg allocChecks --no-cache`, `rustc -D warnings` on sysroot, empty/audited diff in `compiler/src/c/`.
