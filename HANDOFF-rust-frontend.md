# Rust frontend (`vel rustc` / `vel rs`) - handoff

Branch: `julia/jolly-volta-kz07zt` (the old `exp/rust-frontend` merged onto current `main`). Compiler: `compiler/src/rust/`.

## Goal
Complete Rust frontend reusing Vel's SSA IR/optimizer, Direct backends (x86_64/AArch64/Wasm), in-process linkers and LLVM bitcode engine. Must match `rustc` (1.100.0) behavior exactly and compile many times faster than rustc on both `--backend=direct` and `--backend=llvm`. Any optimization useful to `vel` or `vel cc` must be done for all three (shared layers, or symmetric backports; `compiler/src/c/` stays pure C; `git diff origin/main -- compiler/src/c/` is empty).

## Setup
- rustc 1.100.0 is expected at `/opt/cargo/bin/rustc` (the differential tests read `RUSTC_EXE`, then that path; `tools/rust-crates-bench.py` reads `RUSTC_BIN`). With rustup: `rustup toolchain install 1.100.0 --profile minimal`, then symlink its `bin/rustc` to `/opt/cargo/bin/rustc`.
- Build: `tools/build-stage0.sh`, then `rm -rf .vel-cache && tools/build-vel.sh ./build/stage0/bin/vel`. Stage0 is lax (it drops extra call arguments and passes `&T` where `T` is expected); the stage1 that `build-vel.sh` builds is main's strict compiler, so a stage0-only build is not a compile check.
- If `build-vel.sh` fails with "failed to write executable", a resident `vel --llvm-daemon` started from `build/release/vel` holds the file open; stop that process.
- Crate checkouts: `python3 tools/rust-crates-bench.py --mode=rustc-baseline --tier=all --clone --crates-dir <dir>` clones the 18 pinned crates and validates them under rustc.

## State (verified at `95899da` on a clean `-O2` `build/release/vel`)
- Unit suite `compiler/src/rust/mod.vel -- --filter=rust.` (`--cfg allocChecks --no-cache`): **114/114**, 0 leaks.
- Conformance + differential module `compiler/src/rust/tests/mod.vel`: **178/178** (114 unit, 18 `rust.tests`, 46 `rust.diff` across Direct and LLVM at `-O0`/`-O2` vs rustc).
- Upstream crates (`tools/rust-crates-bench.py --mode=parity --tier=all`, configs `rustc-O0/O2`, `vel-direct-O0/O2`, `vel-llvm-O0/O2`): **18/18 PASS 100%**, negative compile-fail **12/12**.
- Other layers at `41e7e9b` (later commits touch only `compiler/src/rust/`): semantic 10, backend 190, driver 149, c 290, lang 424, all passing.
- `vel fmt --check`: `compiler/src/rust/` passes. `backend/x86_emit/mod.vel`, `backend/x86_frame/regalloc.vel` and `backend/x86_frame/liveness.vel` fail on `main` itself and are untouched here.

## Known divergences from rustc (not fixed yet)
- Assignment through a dereference (`*slot = v`, `r.field = v` via `&mut`, by-ref closure captures) never drops the old value; overwrite-drop planning in `borrowck.vel` only runs for `derefCount == 0`. `Packet::drop` in the sysroot's `std/src/thread/mod.rs` works around it with `drop(slot.take())`.
- Zero-sized values with a `Drop` impl are never dropped.
- Borrowck false positives: `let r: (String, &String); { let s = String::new(); r = (String::new(), &s); }` (drop liveness not field-precise); `&Pt { .. }` / `&E::C { .. }` promoted to `&'static` give E0515; `fn g<T>() -> &'static Option<T> { &None }`.
- Borrowck false negative: `let x: &'static i32 = &g();` with a non-const `fn g` is accepted (rustc: E0716).
- Read from code, not run: the promotable predicate accepts `Cast`, `Repeat` and const-item temporaries that SSA lowering does not promote; the driver skips exporting cross-crate const objects with relocations.
- Darwin object paths in `codegen.vel`/`driver.vel` (`packWithLocals`, `packFragment`) are type-checked only.

## Performance (rough, noisy 4-core VM, rlib with a warm sysroot cache)
`vel rustc` is currently slower than rustc on most crates: cfg-if about 80 ms vs 12 ms (fixed per-invocation overhead), regex-lite about 420 ms vs 410 ms on `-O0` and 3.2 s vs 0.85 s on LLVM `-O` (one codegen unit processed serially). Phase trace with `--trace`.

## Next steps
1. Fix the drop divergences above, then the borrowck divergences.
2. Perf: fixed overhead (lazy `.vrmeta` loading, prebuilt indexes, unattributed time), frontend throughput (typeck/traits/borrowck/mono/lower_ssa hot paths, the large-static path), codegen (adaptive CGUs and parallel LLVM, daemon/TargetMachine reuse). Measure with `tools/rust-crates-bench.py --mode=bench` and callgrind; backport shared wins to `lang/` and `c/`.
3. Final: `vel fmt --check compiler/`, clean rebuild, all 6 layer suites with `--cfg allocChecks --no-cache`, `rustc -D warnings` on the sysroot, empty `compiler/src/c/` diff.
