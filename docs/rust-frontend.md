# Rust frontend (`silk rustc` / `silk rs`) - handoff

Continue from `codex/rust-frontend-integration` in `silk-lang/silk`. The compiler lives in `compiler/src/rust/`. The base is `julia/jolly-volta-kz07zt` at `1fee165`, which already includes the unwind branch and upstream `main` through `61f1b07`.

## Goal

Complete the Rust frontend using Silk's SSA IR/optimizer, Direct backends (x86_64/AArch64/Wasm), in-process linkers and LLVM bitcode engine. The goal is behavior identical to rustc 1.100.0 and much faster compilation on both `--backend=direct` and `--backend=llvm`. Apply general optimizations to all three frontends through shared layers or equivalent backports. Keep `compiler/src/c/` pure C.

## Setup

- rustc 1.100.0 is expected at `/opt/cargo/bin/rustc` (the differential tests check `RUSTC_EXE` first and the crate runner checks `RUSTC_BIN`). With rustup, run `rustup toolchain install 1.100.0 --profile minimal`, then symlink its `bin/rustc` to `/opt/cargo/bin/rustc`.
- Build with `tools/build-stage0.sh`, then `rm -rf .silk-cache && tools/build-silk.sh ./build/stage0/bin/silk`. Stage0 is lax (it drops extra call arguments and passes `&T` where `T` is expected). Use the strict stage1 compiler produced by `build-silk.sh` to validate the build.
- If `build-silk.sh` fails with "failed to write executable", a resident `silk --llvm-daemon` started from `build/release/silk` holds the file open. Stop that process before rebuilding.
- The command `python3 tools/rust-crates-bench.py --mode=rustc-baseline --tier=all --clone --crates-dir <dir>` clones the 18 pinned crates and validates them under rustc.

If `/opt` is read-only, set both `RUSTC_EXE` and `RUSTC_BIN` to the absolute path of rustc 1.100.0. The comparison scripts also hard-code the rustc executable. Substitute its path in local copies of the scripts. Clang and LLD must be on PATH for the assembly and host linker tests.

## Integration on December 18, 2026

- `ffbde1a` combines 30 distinct changes from `-wip-correct3` at `8db8d2b` and `-wip-correct4` at `91a72fb`. Both covered generic repeat lengths and inline const operands. The base already propagated expectations into borrowed array literals. Preserve the coroutine field-group path when changing the Rust field layout algorithm.
- This commit also fixes the crash in `unw/clg/c3c.rs`. Dispatching `Clone::clone` to the closure call body used the wrong ABI. A MIR shim now clones each field of closures and tuples, with cleanup for already initialized fields if a later call unwinds. The existing closure differential test covers a generic closure with scalar and owned captures. VRMIR version 8 invalidates incompatible sysroots.
- Failed equality obligations for constant patterns now get an unnumbered diagnostic. Silk still accepts a constant pattern for a type with only a manually written PartialEq impl. Rustc requires structural equality.
- `89ffe72` retains the resolved lifetimes of opaque bounds and checks the hidden reference and returned loans against them. `unw/r3/lt4.rs` is rejected. Eighteen focused examples matched rustc, including methods, transitive bounds, elision and closures.

## Verification

A clean Linux x86_64 release build at `89ffe72` passed the following checks with rustc 1.100.0. The complete six-configuration parity run passed at `ffbde1a`. After the lifetime fix, each of the four Silk configurations ran against rustc O0 in a separate invocation, using all 18 pinned crates with slow tests enabled.

| Check | Result |
|---|---|
| Rust unit suite with allocation checks, no cache | 114/114 |
| Rust conformance and differential module, including the unit suite | 178/178 |
| All pinned crates, Direct and LLVM at O0 and O2 | 18/18 |
| Negative compile-fail checks | 12/12 |
| Drop order, all 22 top-level programs in four configurations | 88/88 |
| Borrow checker and diagnostic comparisons | 250/250 |
| Runtime and compile-fail corpus | 219/219 |
| Sysroot with `rustc -D warnings` | core, alloc and std passed |

For the sysroot, compile each `src/lib.rs` with `--edition 2021 --crate-type rlib --crate-name <name>` and give std `--extern alloc=<output>/liballoc.rlib`. The default rustc alloc has a different TryReserveError.

Semantic passed 10/10 and driver passed 149/149. Backend (190/191), C (291/292) and language (427/428) share one failed test, `llvm_native Unix socket daemon round-trip and idle shutdown`. This VM denies creating an AF_UNIX socket with EPERM. Rerun on a host with local sockets enabled. No checks were disabled. The C frontend has an empty diff against `origin/main` at `283ac97`. The Rust directory passed formatting. A full `silk fmt --check compiler/` reported the same 24 paths as the unmodified handoff base.

Use the corpus branch `julia/jolly-volta-kz07zt-corpora` at `cf6ab9a`. Its scripts assume `/tmp/claude-0/s/420029379242/scratchpad`. Create the output directories first, with enough space for linked binaries. Use one corpus run per output directory. Discard cached `v-<hash>*` results after any environmental failure. The runtime corpus compares output and exit status. The negative programs compare acceptance and error codes, so matching these sets does not establish exact diagnostic or language parity.

## Continuation: generic static opaque returns

`codex/rust-static-opaque-bounds` continues from `fa46c31`. The `unw/r3/lt5.rs`
case now reports E0310 during type checking, including when the function is never
instantiated. Hidden type parameters must satisfy the opaque return's static
bound. Generic environments retain inherited static and named outlives bounds;
transitive lifetime proofs terminate on cycles. Input reference and ADT
well-formedness, compound where bounds and static supertraits supply implied
proofs. Closure signatures are kept separate from their captured fields.

One allocation-checked typechecker regression shares parsing and resolution
across negative cases and valid explicit, inherited and implied bounds. Local
comparisons against rustc 1.100.0 matched acceptance and error-code lists for 27
focused programs. These checks do not establish complete lifetime parity.

Validation on the continuation branch: strict Direct and LLVM O2 compiler builds,
Rust units 115/115 with allocation checks and no cache, and the complete Rust
conformance/differential module 179/179. The differential programs run Direct and
LLVM at O0/O2. Formatting and `git diff --check` passed; `compiler/src/c/` is
unchanged. This host initially lacked Clang, causing driver fail-step 106 (missing
assembly output). With Clang/LLD 19 on PATH, that test passed without changes.
The pinned-crate benchmarks and the larger external corpora were not rerun for
this lifetime-only change.

The associated-constant issue remains reproducible with:

```rust
trait C { const A: usize; const B: usize = Self::A + 1; }
impl<T> C for Vec<T> { const A: usize = 7; }
const N: usize = <Vec<u8> as C>::B;
fn main() { let a = [0u8; N]; println!("{}", a.len()); }
```

Silk emits E0080 (`constant needs impl selection`); rustc accepts it. The
`NeedsInstance` retry is in `mono.ensureInstConst`, while free-constant evaluation
in typeck reports the error immediately and array lengths can be evaluated during
item lowering. Fix the phase boundary before changing the AST evaluator's impl
matching; a name-based fallback would bypass generic impl selection.

## Remaining work

- The reference toolchain here is rustc 1.100.0. Silk's own version banner still reports `1.85.0 (silk-rust)`, as asserted by its driver tests.
- Cross-crate async functions need downstream future identity and coroutine layout metadata, including `fieldGroups`. With `unw/co/xc/{colib,cobin}.rs`, Silk reports E0277 at the first await of `colib::two(4)`. Rustc prints `160 47 224`, `15` and `[9] [9]`.
- Check switch-edge initialization effects for partially moved `Option<String>` in `unw/co/sz2.rs`. The `f12` future is 88 bytes under Silk and 64 under rustc. The other sizes in that program matched. Review the saved locals and no-op drops before changing layout.
- Investigate trait default constants reading overridden associated constants in generic impls. Using the default `const B: usize = Self::A + 1` from an impl for `Vec<T>` in a free constant still produces E0080 at type checking. Check both free constants and array lengths.
- Verify nested guarded or-patterns, closure capture precision, inferred borrowing `Vec<Box<dyn Fn()>>`, two-phase borrows with captures, and closure kinds constrained by the expected bound.
- Check Send diagnostics when there are other type errors. Complete async closures with lending calls, AsyncFnMut mutation and AsyncFnOnce by-move bodies.
- Compare remaining const destructor and panic diagnostics, follow-on diagnostics after E0554, dead fields, unused assignments and unused must-use values.
- Panic backtraces, standard library panic locations, specialized slice panic text and diagnostic paths still differ. The Darwin object paths have only been type-checked.

## Performance

On this VM, Direct beat rustc on 16 of 18 crates at O2, with a median speedup of 2.44× across all 18. LLVM beat rustc on 8 of 18, with a median speedup of 0.90×. The two fastest rustc builds, `cfg-if` and `fnv`, were slower on both backends. Machine differences prevent a direct regression comparison with the previous handoff.

The branch already includes lazy per-body extern MIR decode, mmapped sysroot metadata, lazily decoded metadata sections and exported-body ASTs, packed-word hash keys in the trait environment, exact-size imports, skipping teardown at process exit, type summary flags and indexes in typeck/traits/mono/lower_ssa, parallel LLVM module splitting, parallel Direct emission, indexed symbol lookups in the shared object writers, and a codegen unit cache key that covers instruction operands.

### Measurements on the integration branch

Run `python3 tools/rust-crates-bench.py --mode=bench --tier=all --runs=3 --crates-dir <dir>` with the same crate checkouts. The benchmark uses the minimum of three rlib builds per crate with a prewarmed sysroot. Cold Silk builds use `--no-cache`. Values are milliseconds. Speedups divide the rustc time by the corresponding Silk time. Compare within this VM.

| Crate | rustc O2 | Direct O2 | LLVM O2 | Direct speedup | LLVM speedup |
|---|---:|---:|---:|---:|---:|
| cfg-if | 21.5 | 36.1 | 50.9 | 0.59× | 0.42× |
| fnv | 37.3 | 65.4 | 88.0 | 0.57× | 0.42× |
| itoa | 210.0 | 82.3 | 84.7 | 2.55× | 2.48× |
| ryu | 262.9 | 65.8 | 285.6 | 4.00× | 0.92× |
| adler2 | 88.4 | 62.2 | 140.9 | 1.42× | 0.63× |
| hex | 86.6 | 62.6 | 173.3 | 1.38× | 0.50× |
| byteorder | 212.2 | 91.3 | 134.3 | 2.32× | 1.58× |
| bitflags | 310.0 | 86.8 | 150.2 | 3.57× | 2.06× |
| crc32fast | 140.5 | 71.8 | 201.4 | 1.96× | 0.70× |
| base64 | 443.5 | 125.0 | 246.5 | 3.55× | 1.80× |
| memchr | 679.3 | 196.2 | 549.8 | 3.46× | 1.24× |
| once_cell | 183.2 | 89.0 | 123.7 | 2.06× | 1.48× |
| smallvec | 253.8 | 95.2 | 130.9 | 2.67× | 1.94× |
| regex-lite | 1488.8 | 410.1 | 1691.0 | 3.63× | 0.88× |
| fastrand | 220.1 | 137.9 | 417.5 | 1.60× | 0.53× |
| unicode-width | 117.1 | 74.7 | 193.8 | 1.57× | 0.60× |
| semver | 446.8 | 135.6 | 347.7 | 3.29× | 1.28× |
| hmac-sha256 | 236.3 | 65.2 | 329.6 | 3.63× | 0.72× |

### Performance work

Profile LLVM code volume and unwind costs first. The previous investigation found substantial setjmp frame costs on regex-lite. Evaluate landing pads, fewer local instances of upstream items and inlining trivial always-inline leaves. Measure each change and share general improvements across frontends. Re-run the layer suites and the comparisons after each integration.
