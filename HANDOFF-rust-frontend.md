# Rust frontend (`vel rustc` / `vel rs`) - handoff

Branch: `julia/jolly-volta-kz07zt` (the old `exp/rust-frontend` merged onto current `main`). Compiler: `compiler/src/rust/`.

## Goal
Complete Rust frontend reusing Vel's SSA IR/optimizer, Direct backends (x86_64/AArch64/Wasm), in-process linkers and LLVM bitcode engine. Must match `rustc` (1.100.0) behavior exactly and compile many times faster than rustc on both `--backend=direct` and `--backend=llvm`. Any optimization useful to `vel` or `vel cc` must be done for all three (shared layers, or symmetric backports; `compiler/src/c/` stays pure C; `git diff origin/main -- compiler/src/c/` is empty).

## Setup
- rustc 1.100.0 is expected at `/opt/cargo/bin/rustc` (the differential tests read `RUSTC_EXE`, then that path; `tools/rust-crates-bench.py` reads `RUSTC_BIN`). With rustup: `rustup toolchain install 1.100.0 --profile minimal`, then symlink its `bin/rustc` to `/opt/cargo/bin/rustc`.
- Build: `tools/build-stage0.sh`, then `rm -rf .vel-cache && tools/build-vel.sh ./build/stage0/bin/vel`. Stage0 is lax (it drops extra call arguments and passes `&T` where `T` is expected); the stage1 that `build-vel.sh` builds is main's strict compiler, so a stage0-only build is not a compile check.
- If `build-vel.sh` fails with "failed to write executable", a resident `vel --llvm-daemon` started from `build/release/vel` holds the file open; stop that process.
- Crate checkouts: `python3 tools/rust-crates-bench.py --mode=rustc-baseline --tier=all --clone --crates-dir <dir>` clones the 18 pinned crates and validates them under rustc.

## State (verified at the commit that last updated this file, which includes `main` at `61f1b07`, on a clean `-O2` `build/release/vel`)
- Unit suite `compiler/src/rust/mod.vel -- --filter=rust.` (`--cfg allocChecks --no-cache`): **114/114**, 0 leaks.
- Conformance + differential module `compiler/src/rust/tests/mod.vel`: **178/178** (114 unit, 18 `rust.tests`, 46 `rust.diff` across Direct and LLVM at `-O0`/`-O2` vs rustc).
- Upstream crates (`tools/rust-crates-bench.py --mode=parity --tier=all`): **18/18 PASS 100%**, negative compile-fail **12/12**.
- Drop-order comparison programs (20 programs x 4 configs, kept outside the repository): **80/80** identical to rustc.
- Borrow checker and diagnostics comparison set (about 250 small programs, kept outside the repository): 229 match rustc's acceptance and primary error code, 21 do not (listed below).
- Layer suites: semantic 10, backend 191, driver 149, c 292, lang 428, all passing. `git diff origin/main -- compiler/src/c` is empty.
- `vel fmt --check`: `compiler/src/rust/` and every touched shared file pass. `backend/x86_emit/mod.vel`, `backend/x86_frame/regalloc.vel` and `backend/x86_frame/liveness.vel` fail on `main` itself and are untouched here.

## Known divergences from rustc (not fixed yet)
- Miscompile: an associated const read through a generic impl can evaluate to 0.
- Soundness (vel accepts what rustc rejects): an assignment while the place is borrowed through a `&mut` call argument (E0506); `T: 'static` bounds are not enforced.
- Moves out of a `Box`: after a partial move the remaining fields are not dropped and the box is not freed.
- Panic output: the default hook and `#[track_caller]` locations match rustc, but there is no backtrace for `RUST_BACKTRACE=1`/`full` or for a panic during a panic; locations inside rustc's own library print `<unknown>` or a sysroot path; some sysroot panic messages are worded differently (slice and str range errors, `swap`, `rotate`, `step_by`, `from_digit`, VecDeque); compiler diagnostics print absolute paths.
- Destructuring assignment: `(a, b) = pair()` gives a false E0382, `P { x, y } = ...` a false E0381, `(.., y) = ...` a false E0308.
- `async fn` returning a type that needs drop crashes the compiler in layout (`computeTypeReprEnv`).
- Library gaps: `rchunks`, `isqrt`, `u32::div_euclid`, `pow` on some inferred integer types, `Box<i32>` to `Box<dyn Any + Send>` coercion.
- False positives: `&'static` promotion through some casts (E0515); a non-exhaustive match report (E0004) in one const pattern case.
- Wrong primary code in a handful of borrowck cases (q11, q15, m12, m15, e7 in the comparison set).
- Library gaps: `From<E> for Box<dyn Error>`, `char` Debug escaping; `#![feature]` on stable is not rejected with E0554.
- Const eval: several `const fn` bodies using raw pointer writes or `MaybeUninit` still give E0080 "unsupported".
- Darwin object paths in `codegen.vel`/`driver.vel` (`packWithLocals`, `packFragment`) are type-checked only.

## Performance
Merged so far: lazy per-body extern MIR decode, mmapped sysroot metadata, lazily decoded metadata sections and exported-body ASTs, packed-word hash keys in the trait environment, exact-size imports, skipping teardown at process exit, type summary flags and indexes in typeck/traits/mono/lower_ssa, parallel LLVM module splitting, parallel Direct emission, indexed symbol lookups in the shared object writers, and a complete codegen unit cache key (the old key missed instruction operands, so edits could reuse stale objects).

Bench at `2791ea5` (before the merge with `main` at `61f1b07`; not re-measured since) (`--mode=bench --runs=3`, min of 3, rlib, warm sysroot, `--no-cache`, rustc 1.100.0 measured in the same run; the machine was loaded, so read the ratios, not the absolute times):

| crate | rustc -O2 | vel Direct -O2 | vel LLVM -O2 | D2/R2 | L2/R2 |
|---|---|---|---|---|---|
| cfg-if | 27 ms | 27 ms | 25 ms | 1.00x | 1.09x |
| fnv | 52 ms | 42 ms | 49 ms | 1.25x | 1.07x |
| itoa | 169 ms | 45 ms | 56 ms | 3.73x | 3.02x |
| ryu | 231 ms | 58 ms | 205 ms | 3.96x | 1.13x |
| adler2 | 83 ms | 49 ms | 117 ms | 1.68x | 0.71x |
| hex | 97 ms | 51 ms | 71 ms | 1.90x | 1.36x |
| byteorder | 163 ms | 74 ms | 77 ms | 2.21x | 2.12x |
| bitflags | 297 ms | 61 ms | 68 ms | 4.88x | 4.37x |
| crc32fast | 141 ms | 59 ms | 176 ms | 2.40x | 0.80x |
| base64 | 505 ms | 110 ms | 187 ms | 4.59x | 2.70x |
| memchr | 589 ms | 180 ms | 392 ms | 3.27x | 1.50x |
| once_cell | 171 ms | 79 ms | 82 ms | 2.18x | 2.09x |
| smallvec | 187 ms | 81 ms | 82 ms | 2.33x | 2.28x |
| regex-lite | 1366 ms | 321 ms | 1232 ms | 4.26x | 1.11x |
| fastrand | 228 ms | 107 ms | 375 ms | 2.13x | 0.61x |
| unicode-width | 163 ms | 58 ms | 142 ms | 2.81x | 1.14x |
| semver | 467 ms | 98 ms | 311 ms | 4.79x | 1.50x |
| hmac-sha256 | 226 ms | 51 ms | 294 ms | 4.41x | 0.77x |

- Direct `-O2` is at least as fast as rustc on all 18 crates. Near-empty crates sit on a floor of about 25 to 45 ms, which is about what rustc takes.
- Cold LLVM `-O2` is still slower than rustc on adler2, crc32fast, fastrand and hmac-sha256. With a warm vel cache, LLVM builds are faster than rustc everywhere. The largest remaining LLVM cost is generated-code volume: vel emits about 2x rustc's function count, and the setjmp-based unwind frames alone cost about 0.7 s of opt and 0.7 s of llc on regex-lite (measured by removing them). Moving unwinding to landing pads is in progress.

## Next steps
1. Fix the divergences above, soundness first.
2. Perf: cut generated-code volume for LLVM (landing-pad unwinding instead of setjmp frames, fewer local instantiations of upstream items, MIR inlining of trivial `#[inline(always)]` leaves); then re-profile typeck/borrowck/lower_ssa and the fixed per-invocation floor. Measure with `tools/rust-crates-bench.py --mode=bench` and callgrind; backport shared wins to `lang/` and `c/`.
3. Final: `vel fmt --check compiler/`, clean rebuild, all 6 layer suites with `--cfg allocChecks --no-cache`, `rustc -D warnings` on the sysroot, empty `compiler/src/c/` diff.
