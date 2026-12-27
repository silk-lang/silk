# Fixed-width vectors and byte scanning

Use [`std.simd.bytes`](bytes.silk) to search slices. `findByte` and `findEither`
take a starting offset and return an absolute index or `None`. The module also
provides `rfindByte`, `countByte`, `firstNonAscii` and `commonPrefix`.
[Source scanners](../text/scan.silk) use the same packed byte predicates.

Use `std.simd.Vector<T, W>` for arithmetic on fixed-size groups. `T` is an
8-, 16-, 32- or 64-bit integer, `f32` or `f64`. The width marker `W` is
`u128` for 16 bytes or `u256` for 32 bytes. For example, a 128-bit vector
holds four 32-bit integers.

```silk
import std.simd { Vector }
import std.simd.bytes

fn main() -> i32 {
  var input: [4]i32 = { -1, 5, 13, -3 }
  var values = match Vector<i32, u128>.load(input[..], 0) {
    .Some(v) => v,
    .None => { return 1 },
  }
  var zero = Vector<i32, u128>.splat(0)
  var positive = values.lanesGreater(zero)
  var kept = Vector<i32, u128>.select(positive, values, zero)
  if (positive.count() != 2 || kept.reduceAdd() != 18) return 2
  if (bytes.commonPrefix("lane", "lamp") != 2) return 3
  return 0
}
```

## Lane semantics

- `load` and `store` count offsets in elements and check the entire range
  before access. `get` and `set` check individual indices. The `data` field
  holds the lanes in memory order. `shuffle` takes one index per output lane
  into the concatenation of two vectors.
- Comparisons produce a [`Mask`](mask.silk). Bit zero corresponds to lane zero.
  Use `any`, `all`, `count`, `first`, `last` or iterate using `popFirst`.
- Integer addition, subtraction, multiplication and sums wrap at the lane
  width. Use `saturatingAdd` and `saturatingSubtract` for clamping. Shifts
  reject counts outside the lane width. Rotations use counts modulo the width.
- Floating-point minimum and maximum propagate NaNs and order negative zero
  before positive zero. `reduceAdd` sums from left to right.
  `reduceAddUnordered` groups pairs and can round differently.
- `v.convert<U, V>()` preserves lane count and may change the total width.
  An integer destination rejects overflow and non-finite values with `None`
  after truncation toward zero. `v.bitcast<U>()` preserves bytes in native
  memory order and may change the lane count.

## Hardware and portability

[`U8x16` and `U8x32`](mod.silk) process eight byte lanes per 64-bit word.
They provide packed comparisons, selection, wrapping and saturating addition
and subtraction, high-bit masks, ASCII identifier and whitespace classification.
On Linux, `findByte` delegates searches of at least 16 bytes to libc's
`memchr`. Other searches use bounded word loads and scalar tails.

[`CpuFeatures.detect()`](cpu.silk) queries process capabilities using the x86-64
instructions `cpuid` and `xgetbv`, Linux AArch64 auxiliary vectors or
macOS arm64 system properties. Call once outside hot loops. Use `has(.Avx2)`
or `has(.Neon)` to choose a kernel and keep a portable fallback.
`baseline()` describes conservative architecture defaults. `byteWidth()`
returns the widest detected packed-byte arithmetic width or zero if unknown.

## One program for several processors

`[[gnu::target("avx2,bmi2")]]` in front of a function or method, generic or not,
lets the compiler use these features in it, in its closures and in what is
inlined into it. A function is never inlined where a feature of it is missing.
Choose once at the start, as the processor stops at an instruction it lacks:

```silk
import std.simd.cpu { CpuFeatures }

fn sum(values: &[u32]) -> u32 {
  var all: u32 = 0
  for (var i: usize = 0; i < values.len; i++) all += values[i]
  return all
}

[[gnu::target("avx2")]]
fn sumAvx2(values: &[u32]) -> u32 {
  var all: u32 = 0
  for (var i: usize = 0; i < values.len; i++) all += values[i]
  return all
}

struct Kernels { sum: *fn(&[u32]) -> u32 }

fn kernels() -> Kernels {
  var table: Kernels = { .sum = &sum }
  if (CpuFeatures.detect().has(.Avx2)) table.sum = &sumAvx2
  return table
}

fn main() -> i32 {
  const values: [3]u32 = { 1, 2, 3 }
  return kernels().sum(values[..]) == 6 ? 0 : 1
}
```

x86-64 has `ssse3`, `sse4.1`, `sse4.2`, `popcnt`, `lzcnt`, `bmi`, `bmi2`, `avx`,
`avx2`, `fma`, `arch=x86-64-v2` and `arch=x86-64-v3`. AArch64 has `crc`, `lse`,
`rdm`, `fp16`, `dotprod`, `i8mm`, `aes`, `sha2` and `sha3`. Another name is an
error, so choose by `Target.arch` with `static if`.

Silk currently exposes no general vector intrinsics.
The [numeric implementation](vector.silk) uses fixed-length loops. Optimized LLVM
can emit native SIMD for these loops. Generated instructions depend on the
target, backend and operation. All APIs also work with scalar code.

Adapted from [the original Silk SIMD](https://github.com/silk-lang/silk/tree/2a50c925b/stdlib/silk/simd)
under the [Silk license](../LICENSE-silk).
