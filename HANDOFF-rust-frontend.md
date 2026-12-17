# Rust frontend (`vel rustc` / `vel rs`) - handoff

Branch: `julia/jolly-volta-kz07zt` (the old `exp/rust-frontend` merged onto current `main`). Compiler: `compiler/src/rust/`.

## Goal
Complete Rust frontend reusing Vel's SSA IR/optimizer, Direct backends (x86_64/AArch64/Wasm), in-process linkers and LLVM bitcode engine. Must match `rustc` (1.100.0) behavior exactly and compile many times faster than rustc on both `--backend=direct` and `--backend=llvm`. Any optimization useful to `vel` or `vel cc` must be done for all three (shared layers, or symmetric backports; `compiler/src/c/` stays pure C; `git diff origin/main -- compiler/src/c/` is empty).

## Setup
- rustc 1.100.0 is expected at `/opt/cargo/bin/rustc` (the differential tests read `RUSTC_EXE`, then that path; `tools/rust-crates-bench.py` reads `RUSTC_BIN`). With rustup: `rustup toolchain install 1.100.0 --profile minimal`, then symlink its `bin/rustc` to `/opt/cargo/bin/rustc`.
- Build: `tools/build-stage0.sh`, then `rm -rf .vel-cache && tools/build-vel.sh ./build/stage0/bin/vel`. Stage0 is lax (it drops extra call arguments and passes `&T` where `T` is expected); the stage1 that `build-vel.sh` builds is main's strict compiler, so a stage0-only build is not a compile check.
- If `build-vel.sh` fails with "failed to write executable", a resident `vel --llvm-daemon` started from `build/release/vel` holds the file open; stop that process.
- Crate checkouts: `python3 tools/rust-crates-bench.py --mode=rustc-baseline --tier=all --clone --crates-dir <dir>` clones the 18 pinned crates and validates them under rustc.

## State (verified at `e81147a` on a clean `-O2` `build/release/vel`)
- Unit suite `compiler/src/rust/mod.vel -- --filter=rust.` (`--cfg allocChecks --no-cache`): **114/114**, 0 leaks.
- Conformance + differential module `compiler/src/rust/tests/mod.vel`: **178/178** (114 unit, 18 `rust.tests`, 46 `rust.diff` across Direct and LLVM at `-O0`/`-O2` vs rustc).
- Upstream crates (`tools/rust-crates-bench.py --mode=parity --tier=all`): **18/18 PASS 100%**, negative compile-fail **12/12**.
- Drop-order comparison programs (20 programs x 4 configs, kept outside the repository): **80/80** identical to rustc.
- Layer suites: semantic 10, backend 190, driver 149, c 290, lang 424, all passing. `git diff origin/main -- compiler/src/c` is empty.
- `vel fmt --check`: `compiler/src/rust/` and every touched shared file pass. `backend/x86_emit/mod.vel`, `backend/x86_frame/regalloc.vel` and `backend/x86_frame/liveness.vel` fail on `main` itself and are untouched here.

## Known divergences from rustc (not fixed yet)
- Soundness: vel accepts some programs rustc rejects: assignment to a place that is still borrowed through a deref, field or index (rustc E0506/E0502), an overwrite drop of a local not counted as a drop-liveness use (E0506), `let x: &'static i32 = &g();` with a non-const `fn g` (E0716).
- Moves out of a `Box`: after `take(bp.b)` the remaining fields are not dropped and the box is not freed; `let inner = *b;` leaks the allocation; `*bb` on `Box<Box<T>>` gives a false E0277.
- A destructor that panics during an overwrite drop skips the rest of the frame's cleanup (overwrite drops have no unwind edge).
- False positives: field-imprecise drop liveness (`r = (String::new(), &s)`), `&'static` promotion of struct/enum-variant literals and `&None` in generic fns (E0515), a safe assignment to a `ManuallyDrop` union field (E0133). Wrong codes: E0384 for E0594, E0277 for E0382 after a Box move.
- Const eval: `core::ptr::write` in a const fn segfaults the compiler (`evalAddrOf`); `mem::replace` / `MaybeUninit::write` in const give E0080 "unsupported"; generic const writes give E0080 "cannot compute layout".
- Darwin object paths in `codegen.vel`/`driver.vel` (`packWithLocals`, `packFragment`) are type-checked only.

## Performance
Round 1 (merged): lazy per-body extern MIR decode, mmapped sysroot metadata, skipping teardown of the largest structures at process exit, type summary flags and indexes in typeck/traits/mono/lower_ssa, parallel LLVM module splitting, parallel Direct emission, indexed symbol lookups in the shared object writers, and a complete codegen unit cache key (the old key missed instruction operands, so edits could reuse stale objects). Rough numbers (rlib, warm sysroot cache, `--no-cache`, rustc 1.100.0):
- Direct `-O2` is about 1.3x to 5x faster than rustc `-O2` on 16 of 18 crates; near-empty crates are still slower (cfg-if about 27 ms vs 13 ms on a quiet machine): the floor is mostly decoding and importing core's metadata.
- LLVM `-O2`: regex-lite codegen went from 2.45 s to 0.59 s (whole build about 0.96 s vs rustc 0.86 s); fastrand about 417 ms vs 166 ms. vel emits about 2x rustc's function count (local instantiation of upstream inline/generic items, address-taken unwind cleanup functions).
- unicode-width `lib --test` on Direct went from about 19 s to under 1 s (quadratic symbol scan removed).

## Next steps
1. Fix the divergences above, soundness first.
2. Perf: make metadata decode/import/CTFE setup proportional to what a crate uses (lazy or indexed `.vrmeta`); cut generated-code volume (local instantiation of upstream items, unwind cleanup functions); then re-profile typeck/borrowck/lower_ssa. Measure with `tools/rust-crates-bench.py --mode=bench` and callgrind; backport shared wins to `lang/` and `c/`.
3. Final: `vel fmt --check compiler/`, clean rebuild, all 6 layer suites with `--cfg allocChecks --no-cache`, `rustc -D warnings` on the sysroot, empty `compiler/src/c/` diff.
