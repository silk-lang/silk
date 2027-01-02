# Sharing SIMD optimizations in Silk

The Silk and C direct frontends pass an explicit `SsaTarget` into
`ssa_pipeline.prepareWithData`. The Wasm frontend selects scalar or SIMD
mode in `prepareWasm`: SIMD at `-O3` or with `-msimd128`, unless
`-mno-simd128` is given. `wasm_features.usesSimd` decides it for LLVM too,
which gets it as a target feature. The generic entry point keeps target-specific
optimizations disabled. LLVM runs its own optimization pipeline.

## Where to add a transformation

1. Put the loop match and its legality checks in `compiler/src/backend/ssa_idioms.silk`.
   For example, `streamReduction` proves bounds for every input and keeps a
   scalar tail. Use the function's address width for arithmetic and the
   explicit target for instruction availability.
2. Describe the computation with ordinary SSA instructions when possible.
   For a shared SIMD intrinsic, document the lane and overflow rules in
   `ssa_function.silk`, check its shape in `ssa_verification.silk`, and update
   `ssa_text.silk` and `ssa_value_numbering.silk`.
3. Supply the instruction selection in each participating emitter. On
   AArch64, also list supported operations in `aarch64_frame/types.silk` so
   the allocator and emitter agree about vector registers.
4. Gate the transformation before mutating the graph. Use a scalar fallback
   when a target lacks a lowering. Preserve feature checks for optional
   instructions and update fragment cache keys for changed output.

## Example lowerings

| SSA operation | x86-64 | AArch64 NEON | Wasm SIMD |
|---|---|---|---|
| `DotI16Pairs` | `PMADDWD` | `SMULL`, `SMULL2`, `ADDP` | `i32x4.dot_i16x8_s` |
| `EqualMask` and `GreaterMask` | `PCMPEQ*`, `PCMPGT*` | `CMEQ`, `CMGT` | Uses ordinary vector comparisons instead |
| `NarrowSigned` | `PACKSSWB`, `PACKSSDW` | `SQXTN`, `SQXTN2` | `i8x16.narrow_i16x8_s`, `i16x8.narrow_i32x4_s` |
| `SumAbsoluteDifferences` | `PSADBW` | `UABD`, `UADDLP` | Minimum, maximum and pairwise additions |
| `SwizzleBytes` | Uses a restricted arithmetic mapping for hex | `TBL` | `i8x16.swizzle` |

For the dot product, the two inputs each contain eight signed halfwords.
Adjacent products sum modulo 2³² into four words. The pair of products
`(-32768)² + (-32768)²` must produce `0x80000000`. The ARM emitter keeps
both inputs intact until it has multiplied the high half, even when the
result shares a register with an input.

At `-O3` the ARM path also enables scanning, guarded sums, prefix reductions,
memory forwarding, late stack promotion and switch threading. SSE2-specific
strategies, including sign correction for unsigned halfword multiplication,
remain local to x86-64.

## Operations of `@simd`

`lang/simd.silk` numbers the operations of `std.simd.Vector`, defines their
results and rejects arrays that they do not take. `lang/lower_ssa/simd.silk`
composes each one for the target. The Direct backends with vector registers get
parts of 16 bytes and the named operations above. On x86-64,
`backend/ssa_wide_vectors.silk` joins the parts to 32 bytes in functions with
AVX2 and to 64 in those for `arch=x86-64-v4`. LLVM and wasm without SIMD get
ordinary vector instructions, in the forms that LLVM recognizes. A new operation
needs a number in both `lang/simd.silk` and `std.simd.vector`, a
scalar model in `stdlib/simd/lane_model.silk`, and nothing in the emitters if
existing instructions can express it.

## Inspect the generated ARM code on Linux

With a rebuilt compiler in `$SILK` and LLVM tools on the path, the following
commands compile the existing native probe without a Mac SDK.

```sh
src=examples/bench/x86/guard
"$SILK" --stdlib stdlib --root "$src" --target aarch64-apple-darwin \
  --backend=direct -O3 --no-cache -c "$src/probe.silk" -o /tmp/silk-probe.o
llvm-objdump -d --disassemble-symbols=_dotSigned /tmp/silk-probe.o
```

## Freestanding Wasm imports

Direct Wasm builds reject unresolved calls by default. Pass
`--cfg wasmHostImports` when the embedding host supplies external
functions. The linker imports reachable unresolved calls from `env`,
using the lowered Wasm signature at each call site. Conflicting
signatures for the same name fail at link time. Hosts must implement
all imports reported by `WebAssembly.Module.imports`.

For C, `silk cc` hands each `-Wl,` option to `wasm-ld`:
`-Wl,--allow-undefined` imports undefined functions from `env`, and
`-Wl,--export=name` exports one.

## Sections of C variables

`__attribute__((section("name")))` puts a global variable in the section
`name`. On Linux and WebAssembly, the variables in a section whose name is
a C identifier lie together, and the linker defines `__start_name` and
`__stop_name` around them. On macOS the name is `segment,section`, and the
edges are `section$start$segment$section` and `section$end$segment$section`.
What is in `.init_array` or `__DATA,__mod_init_func` runs before `main`.

- A `static` variable in a function cannot be in such a section (`C0232`).
- A declaration in a function cannot have an `__asm__("name")` of its own (`C0234`).
- `#pragma redefine_extname`, `#pragma weak a = b` (`C0235`), `ifunc`, and `ms_abi`
  or `sysv_abi` where it is not the convention of the target (`C0195`) are errors.
- The direct backends ignore `section` and `aligned` on a function. LLVM
  honours both.
- A thread-local variable on macOS stays where dyld looks for it.
- An edit of a file with such variables causes a full link.

## Shared Wasm memory

`-pthread` on `wasm32-unknown-unknown` sets the cfg flag `wasmThreads`,
which is part of the keys for code, and `wasm-threads-v1` is the version
of how that code is made. Atomic operations then use the instructions for
shared memory (`wasm_body.atomicModify`), thread-local objects are at an
offset from `__tls_base`, and the linker writes passive segments that the
first instance copies. For LLVM the same flag adds the feature `atomics`
and the options of `wasm-ld`.

For formatting into memory without file descriptors, use `std.io.sink`
for `Writer`, `ByteBufWriter` and `IoError`. Hosted I/O modules re-export
these types. A freestanding panic traps.
