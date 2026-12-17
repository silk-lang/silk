# Rust frontend (`vel rustc` / `vel rs`) - handoff

Branch: `julia/jolly-volta-kz07zt` (the old `exp/rust-frontend` merged onto current `main`). Compiler: `compiler/src/rust/`.

## Goal
Complete Rust frontend reusing Vel's SSA IR/optimizer, Direct backends (x86_64/AArch64/Wasm), in-process linkers and LLVM bitcode engine. Must match `rustc` (1.100.0) behavior exactly and compile many times faster than rustc on both `--backend=direct` and `--backend=llvm`. Any optimization useful to `vel` or `vel cc` must be done for all three (shared layers, or symmetric backports; `compiler/src/c/` stays pure C; `git diff origin/main -- compiler/src/c/` is empty).

## Setup
- rustc 1.100.0 is expected at `/opt/cargo/bin/rustc` (the differential tests read `RUSTC_EXE`, then that path; `tools/rust-crates-bench.py` reads `RUSTC_BIN`). With rustup: `rustup toolchain install 1.100.0 --profile minimal`, then symlink its `bin/rustc` to `/opt/cargo/bin/rustc`.
- Build: `tools/build-stage0.sh`, then `rm -rf .vel-cache && tools/build-vel.sh ./build/stage0/bin/vel`. Stage0 is lax (it drops extra call arguments and passes `&T` where `T` is expected); the stage1 that `build-vel.sh` builds is main's strict compiler, so a stage0-only build is not a compile check.
- If `build-vel.sh` fails with "failed to write executable", a resident `vel --llvm-daemon` started from `build/release/vel` holds the file open; stop that process.
- Crate checkouts: `python3 tools/rust-crates-bench.py --mode=rustc-baseline --tier=all --clone --crates-dir <dir>` clones the 18 pinned crates and validates them under rustc.

## Related branches
- `julia/jolly-volta-kz07zt-corpora`: the comparison programs and runner scripts referred to below (borrowck set, drop-order programs, the 219-program corpus, neighbor programs for individual fixes). Not part of the repository's tests.
- `julia/jolly-volta-kz07zt-wip-<name>` and `...-wip-<name>-uncommitted`: unreviewed work in progress from parallel agents, pushed periodically so it survives a lost session. Nothing there has been through the full verification; take commits from them only after running it.

## State (verified at the commit that last updated this file, which includes `main` at `61f1b07`, on a clean `-O2` `build/release/vel`)
- Unit suite `compiler/src/rust/mod.vel -- --filter=rust.` (`--cfg allocChecks --no-cache`): **114/114**, 0 leaks.
- Conformance + differential module `compiler/src/rust/tests/mod.vel`: **178/178** (114 unit, 18 `rust.tests`, 46 `rust.diff` across Direct and LLVM at `-O0`/`-O2` vs rustc).
- Upstream crates (`tools/rust-crates-bench.py --mode=parity --tier=all`): **18/18 PASS 100%**, negative compile-fail **12/12**.
- Drop-order comparison programs (20 programs x 4 configs, kept outside the repository): **80/80** identical to rustc.
- Borrow checker and diagnostics comparison set (250 small programs, kept outside the repository): 249 match rustc's acceptance and primary error code; `cp/e7` gives E0277 where rustc gives an uncoded error.
- Runtime and compile-fail corpus (219 programs, kept outside the repository): 217 match; n005 gives E0599 for E0277 and n103 misses E0034 (trait scope).
- Layer suites: semantic 10, backend 191, driver 149, c 292, lang 428, all passing. `git diff origin/main -- compiler/src/c` is empty.
- `vel fmt --check`: `compiler/src/rust/` and every touched shared file pass. `backend/x86_emit/mod.vel`, `backend/x86_frame/regalloc.vel` and `backend/x86_frame/liveness.vel` fail on `main` itself and are untouched here.

## Known divergences from rustc (not fixed yet)
Two comparison sets are kept outside the repository: the borrowck/diagnostics set (249 of 250 match) and a 219-program corpus of runtime and compile-fail programs (217 match). The open items, most severe first:
- Wrong runtime behavior: a closure inside a generic function can read the wrong value (closure type args lack the parent generics; repro `clg`); `Box<dyn FnOnce()>` holding an `Fn` closure leaks its captures (no `call_once` vtable shim); coroutine layouts do not overlap per-variant locals, so some futures are a byte larger than rustc's.
- Accepts invalid programs: an elided output tied to `&self` that returns another parameter (`fn f(&self, a: &u8) -> &u8 { a }`; `lowerFnSig` erases elided late-bound regions when the return type mentions one); `impl Sized + 'b` holding `'a` data; deref stores between distinct named lifetimes; overlapping inherent impls (E0592); methods of traits that are not in scope (vel does not track trait scope, so E0034 is also missing).
- Rejects valid programs: a trait default constant reading `Self::A` overridden in a generic impl, used in a free const or array length (typeck cannot select generic impls; `mono.ensureInstConst` can); projection of a trait with a const generic argument; an or-pattern with a guard and a move (false E0382); capture precision for receiver autoderef and overloaded index; a fn item inside a tuple in an array literal does not coerce to a fn pointer; an inferred `Vec<Box<dyn Fn()>>` of borrowing closures (false E0597); a two-phase borrow with a closure capture (false E0502); a few library gaps (`cbrt`, `Debug` for fn pointers, shift traits on references); E0038 is not implemented.
- `async fn`, async blocks and `.await` work (rustc's coroutine transform); async closures work except `async move` closures whose future borrows the closure's captures (reported as unsupported) and AsyncFnMut-style mutation, and the `AsyncFn*` traits are missing; futures can be larger than rustc's (saved locals do not share storage across suspend points), and coroutine types from another crate are untested.
- Wrong primary error code in a few cases: `"5".parse()` gives E0283 for E0284; a const item with a non-const destructor gives E0080 for E0493; the panic lint is missing when a free const already failed in typeck; a variable declared inside a loop and used after a possible move gives E0382 for E0381; E0525 and E0310 are not implemented; vel stops after E0554 where rustc keeps going.
- Warnings vel never emits: dead_code "field is never read", unused_assignments, unused_must_use.
- Panic output: no backtrace for `RUST_BACKTRACE=1`/`full` or for a panic during a panic; locations inside rustc's own library print `<unknown>` or a sysroot path; `clone_from_slice` on a `Copy` type uses its own length message where rustc's specialization reports `copy_from_slice`'s; compiler diagnostics print absolute paths.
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
