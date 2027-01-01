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
- `narrowTruncate` keeps the low half of each lane. `narrowSaturate<U>` clamps
  signed lanes to the range of `U`, which may be unsigned: 300 becomes 255 and
  -5 becomes 0 in `u8`.
- `average` rounds up. `multiplyHighRounded` gives 32767 for -32768 squared,
  its only result out of range. `multiplyAddPairs` wraps only if all four
  factors are -32768. `absoluteDifference` of signed lanes gives the bits of an
  unsigned lane.
- `lookup` gives 0 for an index past the last lane, in vectors of either width.
- `equalMask`, `lessMask` and the others make a vector whose lanes have all bits
  set or none, and `blend(mask, a, b)` takes `a` where they are set. This is
  faster than a `Mask` where nothing asks for the lanes' numbers. Comparisons
  with a NaN are false.
- `toFloat` rounds to nearest, ties to even. `toInt` truncates toward zero,
  clamps to the range of `i32` and gives 0 for a NaN.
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

## Vector instructions

[`Vector`](vector.silk) is a safe interface to `@simd(op, dst, a, b)`, one
operation on arrays in memory. `op` is a constant such as `SIMD_ADD`, and `dst`,
`a` and `b` point to arrays of 8 to 64-bit integers, `f32` or `f64` that hold a
vector of 16 or 32 bytes. Operations on single lanes, `SIMD_BITS` and
`SIMD_LOOKUP_NEAR` also take 64 bytes. The arrays may overlap. A call with arrays that the
operation does not take is an error at compile time. The compiler's
[`lang/simd.silk`](../../compiler/src/lang/simd.silk) defines each operation.

`SIMD_PREFETCH` reads and writes nothing: it tells the processor to load the bytes at `a` into its cache. Two operations take more arguments. `SIMD_SELECT` has a pointer to the mask.
`SIMD_SHUFFLE` has a constant for each lane of the result, which numbers the
lanes of `a` and then of `b`:

```silk
unsafe { @simd(SIMD_SHUFFLE, &mut out.data, &v.data, &v.data, 3, 2, 1, 0) }
```

`Vector.shuffle` takes the indices at run time and moves lane by lane.

Both backends turn an operation into vector instructions for x86-64, AArch64 and
wasm with SIMD, and into scalar code for wasm without. Results are the same
everywhere, except for the sign and payload of a NaN that a float operation
makes. Where a target has no single instruction, a short sequence computes the
result. On x86-64 that depends on `-march`: `lookup` and constant shuffles of
bytes need SSSE3 (`-march=x86-64-v2`), and Direct moves the bytes one by one
without. Shifts by a different count in each lane, `convert`, rotations, `sqrt`,
`fma`, the reductions, and the comparisons and `select` with a `Mask` are loops.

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
`avx2`, `fma`, `pclmul`, `avx512vbmi2`, `arch=x86-64-v2`, `arch=x86-64-v3` and
`arch=x86-64-v4`. AArch64 has `crc`, `lse`,
`rdm`, `fp16`, `dotprod`, `i8mm`, `aes`, `sha2` and `sha3`. Another name is an
error, so choose by `Target.arch` with `static if`.

The methods of `Vector` are compiled for the features of the whole program, also
when they are inlined into such a function. An `@simd` in the function itself uses
the features of the function, so `lookup` with `pshufb` in a program for all of
x86-64 is `@simd(SIMD_LOOKUP, ..)` in a function for `ssse3`.

Adapted from [the original Silk SIMD](https://github.com/silk-lang/silk/tree/2a50c925b/stdlib/silk/simd)
under the [Silk license](../LICENSE-silk).
