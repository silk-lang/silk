//! The integer operations of SSE2 to AVX2 that `x86_simd` does not have, and text comparison.
use super::x86_simd::*;
use crate::mem;
use crate::ptr;

/// The sums or differences of neighboring lanes of `a` and then of `b`.
macro_rules! neighbors {
    ($($name:ident $wide:ident [$lane:ident; $n:literal] $x:ident $y:ident => $e:expr;)*) => {$(
        #[inline]
        #[target_feature(enable = "ssse3")]
        pub fn $name(a: __m128i, b: __m128i) -> __m128i {
            unsafe {
                let all: [$lane; 2 * $n] = mem::transmute([a, b]);
                let mut r: [$lane; $n] = [0; $n];
                let mut i = 0;
                while i < $n {
                    let $x = all[2 * i];
                    let $y = all[2 * i + 1];
                    r[i] = $e;
                    i += 1;
                }
                mem::transmute(r)
            }
        }

        halves! {
            "avx2" {
                $wide(a: __m256i as __m128i, b: __m256i as __m128i) -> __m256i $name;
            }
        }
    )*};
}

neighbors! {
    _mm_hadd_epi16 _mm256_hadd_epi16 [i16; 8] x y => x.wrapping_add(y);
    _mm_hadds_epi16 _mm256_hadds_epi16 [i16; 8] x y => x.saturating_add(y);
    _mm_hadd_epi32 _mm256_hadd_epi32 [i32; 4] x y => x.wrapping_add(y);
    _mm_hsub_epi16 _mm256_hsub_epi16 [i16; 8] x y => x.wrapping_sub(y);
    _mm_hsubs_epi16 _mm256_hsubs_epi16 [i16; 8] x y => x.saturating_sub(y);
    _mm_hsub_epi32 _mm256_hsub_epi32 [i32; 4] x y => x.wrapping_sub(y);
}

/// Each lane from the pair of lanes in the same place, of 128 and of 256 bits.
macro_rules! both {
    ($($f:literal { $($name:ident $wide:ident [$a:ident $b:ident; $n:literal] $x:ident $y:ident => $e:expr;)* })*) => {$($(
        #[inline]
        #[target_feature(enable = $f)]
        pub fn $name(a: __m128i, b: __m128i) -> __m128i {
            unsafe {
                let mut a: [$a; $n] = mem::transmute(a);
                let b: [$b; $n] = mem::transmute(b);
                let mut i = 0;
                while i < $n {
                    let $x = a[i];
                    let $y = b[i];
                    a[i] = $e;
                    i += 1;
                }
                mem::transmute(a)
            }
        }

        halves! {
            "avx2" {
                $wide(a: __m256i as __m128i, b: __m256i as __m128i) -> __m256i $name;
            }
        }
    )*)*};
}

both! {
    "ssse3" {
        _mm_mulhrs_epi16 _mm256_mulhrs_epi16 [i16 i16; 8] x y => (((x as i32 * y as i32 >> 14) + 1) >> 1) as i16;
        _mm_sign_epi8 _mm256_sign_epi8 [i8 i8; 16] x y => if y < 0 { x.wrapping_neg() } else if y == 0 { 0 } else { x };
        _mm_sign_epi16 _mm256_sign_epi16 [i16 i16; 8] x y => if y < 0 { x.wrapping_neg() } else if y == 0 { 0 } else { x };
        _mm_sign_epi32 _mm256_sign_epi32 [i32 i32; 4] x y => if y < 0 { x.wrapping_neg() } else if y == 0 { 0 } else { x };
    }
    "avx2" {
        _mm_sllv_epi32 _mm256_sllv_epi32 [u32 u32; 4] x k => if k < 32 { x << k } else { 0 };
        _mm_sllv_epi64 _mm256_sllv_epi64 [u64 u64; 2] x k => if k < 64 { x << k } else { 0 };
        _mm_srlv_epi32 _mm256_srlv_epi32 [u32 u32; 4] x k => if k < 32 { x >> k } else { 0 };
        _mm_srlv_epi64 _mm256_srlv_epi64 [u64 u64; 2] x k => if k < 64 { x >> k } else { 0 };
        _mm_srav_epi32 _mm256_srav_epi32 [i32 u32; 4] x k => x >> if k < 32 { k } else { 31 };
    }
}

/// Shifts of each lane by the number in the low half of `count`.
macro_rules! shifts {
    ($($name:ident $wide:ident [$lane:ident; $n:literal] $x:ident $k:ident => $e:expr;)*) => {$(
        #[inline]
        #[target_feature(enable = "sse2")]
        pub fn $name(a: __m128i, count: __m128i) -> __m128i {
            unsafe {
                let mut a: [$lane; $n] = mem::transmute(a);
                let count: [u64; 2] = mem::transmute(count);
                let $k = count[0];
                let mut i = 0;
                while i < $n {
                    let $x = a[i];
                    a[i] = $e;
                    i += 1;
                }
                mem::transmute(a)
            }
        }

        #[inline]
        #[target_feature(enable = "avx2")]
        pub fn $wide(a: __m256i, count: __m128i) -> __m256i {
            unsafe {
                let a: [__m128i; 2] = mem::transmute(a);
                mem::transmute([$name(a[0], count), $name(a[1], count)])
            }
        }
    )*};
}

shifts! {
    _mm_sll_epi16 _mm256_sll_epi16 [u16; 8] x k => if k < 16 { x << k } else { 0 };
    _mm_sll_epi32 _mm256_sll_epi32 [u32; 4] x k => if k < 32 { x << k } else { 0 };
    _mm_sll_epi64 _mm256_sll_epi64 [u64; 2] x k => if k < 64 { x << k } else { 0 };
    _mm_srl_epi16 _mm256_srl_epi16 [u16; 8] x k => if k < 16 { x >> k } else { 0 };
    _mm_srl_epi32 _mm256_srl_epi32 [u32; 4] x k => if k < 32 { x >> k } else { 0 };
    _mm_srl_epi64 _mm256_srl_epi64 [u64; 2] x k => if k < 64 { x >> k } else { 0 };
    _mm_sra_epi16 _mm256_sra_epi16 [i16; 8] x k => x >> if k < 16 { k } else { 15 };
    _mm_sra_epi32 _mm256_sra_epi32 [i32; 4] x k => x >> if k < 32 { k } else { 31 };
}

/// The low lanes of a vector made wider.
macro_rules! widened {
    ($($f:literal $v:ident { $($name:ident [$from:ident; $m:literal] => [$to:ident; $n:literal];)* })*) => {$($(
        #[inline]
        #[target_feature(enable = $f)]
        pub fn $name(a: __m128i) -> $v {
            unsafe {
                let a: [$from; $m] = mem::transmute(a);
                let mut r: [$to; $n] = [0; $n];
                let mut i = 0;
                while i < $n {
                    r[i] = a[i] as $to;
                    i += 1;
                }
                mem::transmute(r)
            }
        }
    )*)*};
}

widened! {
    "sse4.1" __m128i {
        _mm_cvtepi8_epi16 [i8; 16] => [i16; 8];
        _mm_cvtepi8_epi32 [i8; 16] => [i32; 4];
        _mm_cvtepi8_epi64 [i8; 16] => [i64; 2];
        _mm_cvtepi16_epi32 [i16; 8] => [i32; 4];
        _mm_cvtepi16_epi64 [i16; 8] => [i64; 2];
        _mm_cvtepi32_epi64 [i32; 4] => [i64; 2];
        _mm_cvtepu8_epi16 [u8; 16] => [i16; 8];
        _mm_cvtepu8_epi32 [u8; 16] => [i32; 4];
        _mm_cvtepu8_epi64 [u8; 16] => [i64; 2];
        _mm_cvtepu16_epi32 [u16; 8] => [i32; 4];
        _mm_cvtepu16_epi64 [u16; 8] => [i64; 2];
        _mm_cvtepu32_epi64 [u32; 4] => [i64; 2];
    }
    "avx2" __m256i {
        _mm256_cvtepi8_epi16 [i8; 16] => [i16; 16];
        _mm256_cvtepi8_epi32 [i8; 16] => [i32; 8];
        _mm256_cvtepi8_epi64 [i8; 16] => [i64; 4];
        _mm256_cvtepi16_epi32 [i16; 8] => [i32; 8];
        _mm256_cvtepi16_epi64 [i16; 8] => [i64; 4];
        _mm256_cvtepi32_epi64 [i32; 4] => [i64; 4];
        _mm256_cvtepu8_epi16 [u8; 16] => [i16; 16];
        _mm256_cvtepu8_epi32 [u8; 16] => [i32; 8];
        _mm256_cvtepu8_epi64 [u8; 16] => [i64; 4];
        _mm256_cvtepu16_epi32 [u16; 8] => [i32; 8];
        _mm256_cvtepu16_epi64 [u16; 8] => [i64; 4];
        _mm256_cvtepu32_epi64 [u32; 4] => [i64; 4];
    }
}

/// The lanes of `b` for the set bits of the immediate, and those of `a` for the others.
macro_rules! blends {
    ($($f:literal $name:ident <$k:ident> $v:ident [$lane:ident; $n:literal] $mask:literal;)*) => {$(
        #[inline]
        #[target_feature(enable = $f)]
        #[rustc_legacy_const_generics(2)]
        pub fn $name<const $k: i32>(a: $v, b: $v) -> $v {
            unsafe {
                let mut a: [$lane; $n] = mem::transmute(a);
                let b: [$lane; $n] = mem::transmute(b);
                let mut i = 0;
                while i < $n {
                    if ($k >> (i & $mask)) & 1 != 0 {
                        a[i] = b[i];
                    }
                    i += 1;
                }
                mem::transmute(a)
            }
        }
    )*};
}

blends! {
    "sse4.1" _mm_blend_epi16<IMM8> __m128i [i16; 8] 7;
    "avx2" _mm256_blend_epi16<IMM8> __m256i [i16; 16] 7;
    "avx2" _mm_blend_epi32<IMM4> __m128i [i32; 4] 3;
    "avx2" _mm256_blend_epi32<IMM8> __m256i [i32; 8] 7;
}

lists! {
    "sse4.1" {
        // The lowest value and its place.
        _mm_minpos_epu16(a: __m128i as [u16; 8]) -> __m128i [u16; 8] {
            let mut r = [0u16; 8];
            let mut i = 1;
            while i < 8 {
                if a[i] < a[r[1] as usize] {
                    r[1] = i as u16;
                }
                i += 1;
            }
            r[0] = a[r[1] as usize];
            r
        };
    }
    "sse4a" {
        _mm_extract_si64(x: __m128i as [u64; 2], y: __m128i as [u8; 16]) -> __m128i [u64; 2] [field(x[0], y[0] as u32, y[1] as u32), 0];
        _mm_insert_si64(x: __m128i as [u64; 2], y: __m128i as [u64; 2]) -> __m128i [u64; 2] [put_field(x[0], y[0], y[1] as u32, (y[1] >> 8) as u32), 0];
    }
    "avx2" {
        _mm_broadcastb_epi8(a: __m128i as [i8; 16]) -> __m128i [i8; 16] [a[0]; 16];
        _mm256_broadcastb_epi8(a: __m128i as [i8; 16]) -> __m256i [i8; 32] [a[0]; 32];
        _mm_broadcastw_epi16(a: __m128i as [i16; 8]) -> __m128i [i16; 8] [a[0]; 8];
        _mm256_broadcastw_epi16(a: __m128i as [i16; 8]) -> __m256i [i16; 16] [a[0]; 16];
        _mm_broadcastd_epi32(a: __m128i as [i32; 4]) -> __m128i [i32; 4] [a[0]; 4];
        _mm256_broadcastd_epi32(a: __m128i as [i32; 4]) -> __m256i [i32; 8] [a[0]; 8];
        _mm_broadcastq_epi64(a: __m128i as [i64; 2]) -> __m128i [i64; 2] [a[0]; 2];
        _mm256_broadcastq_epi64(a: __m128i as [i64; 2]) -> __m256i [i64; 4] [a[0]; 4];
        _mm_broadcastsi128_si256(a: __m128i as __m128i) -> __m256i [__m128i; 2] [a, a];
        _mm256_permutevar8x32_epi32(a: __m256i as [i32; 8], b: __m256i as [u32; 8]) -> __m256i [i32; 8] {
            let mut r = a;
            let mut i = 0;
            while i < 8 {
                r[i] = a[(b[i] & 7) as usize];
                i += 1;
            }
            r
        };
    }
}

/// `len` bits of `x` from bit `at` on. No bits stand for 64.
fn field(x: u64, len: u32, at: u32) -> u64 {
    let len = len & 63;
    let x = x >> (at & 63);
    if len == 0 { x } else { x & ((1 << len) - 1) }
}

/// `x` with `len` bits from bit `at` on taken from `y`.
fn put_field(x: u64, y: u64, len: u32, at: u32) -> u64 {
    let len = len & 63;
    let mask = (if len == 0 { !0 } else { (1u64 << len) - 1 }) << (at & 63);
    (x & !mask) | ((y << (at & 63)) & mask)
}

#[inline]
#[target_feature(enable = "sse4a")]
#[rustc_legacy_const_generics(1, 2)]
pub fn _mm_extracti_si64<const LEN: i32, const IDX: i32>(x: __m128i) -> __m128i {
    unsafe {
        let x: [u64; 2] = mem::transmute(x);
        mem::transmute([field(x[0], LEN as u32, IDX as u32), 0])
    }
}

#[inline]
#[target_feature(enable = "sse4a")]
#[rustc_legacy_const_generics(2, 3)]
pub fn _mm_inserti_si64<const LEN: i32, const IDX: i32>(x: __m128i, y: __m128i) -> __m128i {
    unsafe {
        let x: [u64; 2] = mem::transmute(x);
        let y: [u64; 2] = mem::transmute(y);
        mem::transmute([put_field(x[0], y[0], LEN as u32, IDX as u32), 0])
    }
}

/// Sums of the differences of four bytes of `b` and those of `a` from eight places on.
fn differences(a: [u8; 16], b: [u8; 16], how: i32) -> [u16; 8] {
    let from = if how & 4 != 0 { 4 } else { 0 };
    let with = (how & 3) as usize * 4;
    let mut r = [0u16; 8];
    let mut i = 0;
    while i < 8 {
        let mut k = 0;
        while k < 4 {
            r[i] += a[from + i + k].abs_diff(b[with + k]) as u16;
            k += 1;
        }
        i += 1;
    }
    r
}

lists_imm! {
    "sse4.1" {
        2 _mm_mpsadbw_epu8<IMM8>(a: __m128i as [u8; 16], b: __m128i as [u8; 16]) -> __m128i [u16; 8] differences(a, b, IMM8);
    }
    "avx" {
        1 _mm256_extractf128_si256<IMM1>(a: __m256i as [__m128i; 2]) -> __m128i [__m128i; 1] [a[(IMM1 & 1) as usize]];
        2 _mm256_insertf128_si256<IMM1>(a: __m256i as [__m128i; 2], b: __m128i as __m128i) -> __m256i [__m128i; 2] [
            if IMM1 & 1 == 0 { b } else { a[0] },
            if IMM1 & 1 != 0 { b } else { a[1] },
        ];
        2 _mm256_permute2f128_si256<IMM8>(a: __m256i as [__m128i; 2], b: __m256i as [__m128i; 2]) -> __m256i [__m128i; 2] [
            if IMM8 & 8 != 0 { _mm_setzero_si128() } else if IMM8 & 2 != 0 { b[(IMM8 & 1) as usize] } else { a[(IMM8 & 1) as usize] },
            if IMM8 & 128 != 0 { _mm_setzero_si128() } else if IMM8 & 32 != 0 { b[((IMM8 >> 4) & 1) as usize] } else { a[((IMM8 >> 4) & 1) as usize] },
        ];
        2 _mm256_insert_epi8<INDEX>(a: __m256i as [i8; 32], i: i8 as i8) -> __m256i [i8; 32] {
            let mut r = a;
            r[(INDEX & 31) as usize] = i;
            r
        };
        2 _mm256_insert_epi16<INDEX>(a: __m256i as [i16; 16], i: i16 as i16) -> __m256i [i16; 16] {
            let mut r = a;
            r[(INDEX & 15) as usize] = i;
            r
        };
        2 _mm256_insert_epi32<INDEX>(a: __m256i as [i32; 8], i: i32 as i32) -> __m256i [i32; 8] {
            let mut r = a;
            r[(INDEX & 7) as usize] = i;
            r
        };
        2 _mm256_insert_epi64<INDEX>(a: __m256i as [i64; 4], i: i64 as i64) -> __m256i [i64; 4] {
            let mut r = a;
            r[(INDEX & 3) as usize] = i;
            r
        };
    }
    "avx2" {
        2 _mm256_mpsadbw_epu8<IMM8>(a: __m256i as [[u8; 16]; 2], b: __m256i as [[u8; 16]; 2]) -> __m256i [[u16; 8]; 2] [
            differences(a[0], b[0], IMM8), differences(a[1], b[1], IMM8 >> 3),
        ];
    }
}

halves_imm! {
    "avx2" {
        1 _mm256_shufflehi_epi16(a: __m256i as __m128i) -> __m256i _mm_shufflehi_epi16;
        1 _mm256_shufflelo_epi16(a: __m256i as __m128i) -> __m256i _mm_shufflelo_epi16;
    }
}

masked! {
    "avx2" {
        _mm_maskload_epi32 _mm_maskstore_epi32 __m128i __m128i [i32; 4] i32;
        _mm_maskload_epi64 _mm_maskstore_epi64 __m128i __m128i [i64; 2] i64;
        _mm256_maskload_epi32 _mm256_maskstore_epi32 __m256i __m256i [i32; 8] i32;
        _mm256_maskload_epi64 _mm256_maskstore_epi64 __m256i __m256i [i64; 4] i64;
    }
}

/// Loads of the lanes at the byte offsets `offsets * SCALE` from `slice`. The second form keeps the
/// lanes of `src` whose mask does not have the highest bit set.
macro_rules! gathers {
    ($($name:ident $mask:ident $p:ident $v:ident [$lane:ident; $n:literal] $off:ident [$at:ident; $m:literal] $count:literal;)*) => {$(
        #[inline]
        #[target_feature(enable = "avx2")]
        #[rustc_legacy_const_generics(2)]
        pub unsafe fn $name<const SCALE: i32>(slice: *const $p, offsets: $off) -> $v {
            $mask::<SCALE>(mem::zeroed(), slice, offsets, mem::transmute([!0 as $lane; $n]))
        }

        #[inline]
        #[target_feature(enable = "avx2")]
        #[rustc_legacy_const_generics(4)]
        pub unsafe fn $mask<const SCALE: i32>(src: $v, slice: *const $p, offsets: $off, mask: $v) -> $v {
            let src: [$lane; $n] = mem::transmute(src);
            let mask: [$lane; $n] = mem::transmute(mask);
            let offsets: [$at; $m] = mem::transmute(offsets);
            let mut r: [$lane; $n] = [0; $n];
            let mut i = 0;
            while i < $count {
                r[i] = if mask[i] < 0 {
                    ptr::read_unaligned((slice as *const u8).wrapping_offset(offsets[i] as isize * SCALE as isize) as *const $lane)
                } else {
                    src[i]
                };
                i += 1;
            }
            mem::transmute(r)
        }
    )*};
}

gathers! {
    _mm_i32gather_epi32 _mm_mask_i32gather_epi32 i32 __m128i [i32; 4] __m128i [i32; 4] 4;
    _mm256_i32gather_epi32 _mm256_mask_i32gather_epi32 i32 __m256i [i32; 8] __m256i [i32; 8] 8;
    _mm_i32gather_ps _mm_mask_i32gather_ps f32 __m128 [i32; 4] __m128i [i32; 4] 4;
    _mm256_i32gather_ps _mm256_mask_i32gather_ps f32 __m256 [i32; 8] __m256i [i32; 8] 8;
    _mm_i32gather_epi64 _mm_mask_i32gather_epi64 i64 __m128i [i64; 2] __m128i [i32; 4] 2;
    _mm256_i32gather_epi64 _mm256_mask_i32gather_epi64 i64 __m256i [i64; 4] __m128i [i32; 4] 4;
    _mm_i32gather_pd _mm_mask_i32gather_pd f64 __m128d [i64; 2] __m128i [i32; 4] 2;
    _mm256_i32gather_pd _mm256_mask_i32gather_pd f64 __m256d [i64; 4] __m128i [i32; 4] 4;
    _mm_i64gather_epi32 _mm_mask_i64gather_epi32 i32 __m128i [i32; 4] __m128i [i64; 2] 2;
    _mm256_i64gather_epi32 _mm256_mask_i64gather_epi32 i32 __m128i [i32; 4] __m256i [i64; 4] 4;
    _mm_i64gather_ps _mm_mask_i64gather_ps f32 __m128 [i32; 4] __m128i [i64; 2] 2;
    _mm256_i64gather_ps _mm256_mask_i64gather_ps f32 __m128 [i32; 4] __m256i [i64; 4] 4;
    _mm_i64gather_epi64 _mm_mask_i64gather_epi64 i64 __m128i [i64; 2] __m128i [i64; 2] 2;
    _mm256_i64gather_epi64 _mm256_mask_i64gather_epi64 i64 __m256i [i64; 4] __m256i [i64; 4] 4;
    _mm_i64gather_pd _mm_mask_i64gather_pd f64 __m128d [i64; 2] __m128i [i64; 2] 2;
    _mm256_i64gather_pd _mm256_mask_i64gather_pd f64 __m256d [i64; 4] __m256i [i64; 4] 4;
}

#[inline]
#[target_feature(enable = "sse4.1")]
pub fn _mm_testc_si128(a: __m128i, b: __m128i) -> i32 {
    _mm_testz_si128(_mm_andnot_si128(a, b), b)
}

#[inline]
#[target_feature(enable = "sse4.1")]
pub fn _mm_testnzc_si128(a: __m128i, b: __m128i) -> i32 {
    (_mm_testz_si128(a, b) == 0 && _mm_testc_si128(a, b) == 0) as i32
}

#[inline]
#[target_feature(enable = "sse4.1")]
pub fn _mm_test_all_zeros(a: __m128i, mask: __m128i) -> i32 {
    _mm_testz_si128(a, mask)
}

#[inline]
#[target_feature(enable = "sse4.1")]
pub fn _mm_test_all_ones(a: __m128i) -> i32 {
    _mm_testc_si128(a, _mm_set1_epi32(-1))
}

#[inline]
#[target_feature(enable = "sse4.1")]
pub fn _mm_test_mix_ones_zeros(a: __m128i, mask: __m128i) -> i32 {
    _mm_testnzc_si128(a, mask)
}

#[inline]
#[target_feature(enable = "avx")]
pub fn _mm256_testc_si256(a: __m256i, b: __m256i) -> i32 {
    let a: [__m128i; 2] = unsafe { mem::transmute(a) };
    let b: [__m128i; 2] = unsafe { mem::transmute(b) };
    _mm_testc_si128(a[0], b[0]) & _mm_testc_si128(a[1], b[1])
}

#[inline]
#[target_feature(enable = "avx")]
pub fn _mm256_testnzc_si256(a: __m256i, b: __m256i) -> i32 {
    (_mm256_testz_si256(a, b) == 0 && _mm256_testc_si256(a, b) == 0) as i32
}

#[inline]
#[target_feature(enable = "avx")]
pub fn _mm256_cvtsi256_si32(a: __m256i) -> i32 {
    let a: [i32; 8] = unsafe { mem::transmute(a) };
    a[0]
}

#[inline]
#[target_feature(enable = "avx2")]
#[rustc_legacy_const_generics(1)]
pub fn _mm256_extract_epi16<const INDEX: i32>(a: __m256i) -> i32 {
    let a: [u16; 16] = unsafe { mem::transmute(a) };
    a[(INDEX & 15) as usize] as i32
}

/// Loads and stores of all or the lowest bits of a vector.
macro_rules! moves {
    ($($f:literal { $($load:ident $store:ident $p:ident $v:ident $part:ident;)* })*) => {$($(
        #[inline]
        #[target_feature(enable = $f)]
        pub unsafe fn $load(mem_addr: *const $p) -> $v {
            let mut r: $v = mem::zeroed();
            ptr::copy_nonoverlapping(mem_addr as *const u8, &mut r as *mut $v as *mut u8, mem::size_of::<$part>());
            r
        }

        #[inline]
        #[target_feature(enable = $f)]
        pub unsafe fn $store(mem_addr: *mut $p, a: $v) {
            ptr::copy_nonoverlapping(&a as *const $v as *const u8, mem_addr as *mut u8, mem::size_of::<$part>());
        }
    )*)*};
}

moves! {
    "sse2" {
        _mm_loadu_si16 _mm_storeu_si16 u8 __m128i u16;
        _mm_loadu_si32 _mm_storeu_si32 u8 __m128i u32;
        _mm_loadu_si64 _mm_storeu_si64 u8 __m128i u64;
    }
}

#[inline]
#[target_feature(enable = "sse3")]
pub unsafe fn _mm_lddqu_si128(mem_addr: *const __m128i) -> __m128i {
    _mm_loadu_si128(mem_addr)
}

#[inline]
#[target_feature(enable = "avx")]
pub unsafe fn _mm256_lddqu_si256(mem_addr: *const __m256i) -> __m256i {
    _mm256_loadu_si256(mem_addr)
}

#[inline]
#[target_feature(enable = "sse4.1")]
pub unsafe fn _mm_stream_load_si128(mem_addr: *const __m128i) -> __m128i {
    _mm_load_si128(mem_addr)
}

#[inline]
#[target_feature(enable = "avx2")]
pub unsafe fn _mm256_stream_load_si256(mem_addr: *const __m256i) -> __m256i {
    _mm256_load_si256(mem_addr)
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn _mm_stream_si128(mem_addr: *mut __m128i, a: __m128i) {
    _mm_store_si128(mem_addr, a)
}

#[inline]
#[target_feature(enable = "avx")]
pub unsafe fn _mm256_stream_si256(mem_addr: *mut __m256i, a: __m256i) {
    _mm256_store_si256(mem_addr, a)
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn _mm_stream_si32(mem_addr: *mut i32, a: i32) {
    *mem_addr = a;
}

#[inline]
#[target_feature(enable = "avx")]
pub unsafe fn _mm256_loadu2_m128i(hiaddr: *const __m128i, loaddr: *const __m128i) -> __m256i {
    _mm256_set_m128i(_mm_loadu_si128(hiaddr), _mm_loadu_si128(loaddr))
}

#[inline]
#[target_feature(enable = "avx")]
pub unsafe fn _mm256_storeu2_m128i(hiaddr: *mut __m128i, loaddr: *mut __m128i, a: __m256i) {
    let a: [__m128i; 2] = mem::transmute(a);
    _mm_storeu_si128(loaddr, a[0]);
    _mm_storeu_si128(hiaddr, a[1]);
}

/// Stores the bytes of `a` whose mask has the highest bit set.
#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn _mm_maskmoveu_si128(a: __m128i, mask: __m128i, mem_addr: *mut i8) {
    let a: [i8; 16] = mem::transmute(a);
    let mask: [i8; 16] = mem::transmute(mask);
    let mut i = 0;
    while i < 16 {
        if mask[i] < 0 {
            *mem_addr.add(i) = a[i];
        }
        i += 1;
    }
}

#[cfg(target_arch = "x86_64")]
#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn _mm_stream_si64(mem_addr: *mut i64, a: i64) {
    *mem_addr = a;
}

#[cfg(target_arch = "x86_64")]
#[inline]
#[target_feature(enable = "sse2")]
pub fn _mm_cvtsi64x_si128(a: i64) -> __m128i {
    _mm_cvtsi64_si128(a)
}

#[cfg(target_arch = "x86_64")]
#[inline]
#[target_feature(enable = "sse2")]
pub fn _mm_cvtsi128_si64x(a: __m128i) -> i64 {
    _mm_cvtsi128_si64(a)
}

/// The text comparison of SSE4.2. A text has bytes or 16-bit units, of either sign.
struct Compared {
    /// How many units a vector has.
    n: usize,
    a_len: usize,
    b_len: usize,
    /// The result as bits, one for each unit of `b`.
    bits: u32,
}

/// The units of `v` as numbers.
fn units(v: __m128i, how: i32) -> [i32; 16] {
    let bytes: [u8; 16] = unsafe { mem::transmute(v) };
    let mut r = [0i32; 16];
    let mut i = 0;
    while i < 16 {
        if how & 1 == 0 {
            r[i] = if how & 2 != 0 { bytes[i] as i8 as i32 } else { bytes[i] as i32 };
        } else if i < 8 {
            let x = u16::from_le_bytes([bytes[2 * i], bytes[2 * i + 1]]);
            r[i] = if how & 2 != 0 { x as i16 as i32 } else { x as i32 };
        }
        i += 1;
    }
    r
}

/// The number of units before the first zero.
fn text_len(v: __m128i, how: i32) -> i32 {
    let v = units(v, how);
    let n = if how & 1 != 0 { 8 } else { 16 };
    let mut i = 0;
    while i < n && v[i] != 0 {
        i += 1;
    }
    i as i32
}

fn compare_text(a: __m128i, a_len: i32, b: __m128i, b_len: i32, how: i32) -> Compared {
    let n = if how & 1 != 0 { 8 } else { 16 };
    let limit = |len: i32| if len.unsigned_abs() as usize > n { n } else { len.unsigned_abs() as usize };
    let a_len = limit(a_len);
    let b_len = limit(b_len);
    let a = units(a, how);
    let b = units(b, how);
    let mut bits = 0u32;
    let mut j = 0;
    while j < n {
        let mut holds = false;
        let mut i = 0;
        match (how >> 2) & 3 {
            // Any unit of `a` is there.
            0 => while i < a_len {
                holds |= j < b_len && a[i] == b[j];
                i += 1;
            },
            // One of the ranges of `a` has it.
            1 => while i + 1 < a_len {
                holds |= j < b_len && a[i] <= b[j] && b[j] <= a[i + 1];
                i += 2;
            },
            // The same unit.
            2 => holds = if j < a_len && j < b_len { a[j] == b[j] } else { j >= a_len && j >= b_len },
            // `a` begins there.
            _ => {
                holds = true;
                while i < a_len && j + i < n {
                    holds &= j + i < b_len && a[i] == b[j + i];
                    i += 1;
                }
            }
        }
        if holds {
            bits |= 1 << j;
        }
        j += 1;
    }
    let all = if n == 16 { 0xffff } else { 0xff };
    if how & 0x30 == 0x10 {
        bits ^= all;
    } else if how & 0x30 == 0x30 {
        bits ^= (1 << b_len) - 1;
    }
    Compared { n, a_len, b_len, bits }
}

impl Compared {
    fn index(&self, how: i32) -> i32 {
        if self.bits == 0 {
            self.n as i32
        } else if how & 0x40 != 0 {
            31 - self.bits.leading_zeros() as i32
        } else {
            self.bits.trailing_zeros() as i32
        }
    }

    fn mask(&self, how: i32) -> __m128i {
        if how & 0x40 == 0 {
            return unsafe { mem::transmute([self.bits, 0, 0, 0]) };
        }
        let size = 16 / self.n;
        let mut r = [0u8; 16];
        let mut i = 0;
        while i < 16 {
            if (self.bits >> (i / size)) & 1 != 0 {
                r[i] = 0xff;
            }
            i += 1;
        }
        unsafe { mem::transmute(r) }
    }
}

/// The instructions for texts that end at a zero and for texts with lengths, and what each returns.
macro_rules! texts {
    ($($implicit:ident $explicit:ident $r:ty, $c:ident => $e:expr;)*) => {$(
        #[inline]
        #[target_feature(enable = "sse4.2")]
        #[rustc_legacy_const_generics(2)]
        pub fn $implicit<const IMM8: i32>(a: __m128i, b: __m128i) -> $r {
            $explicit::<IMM8>(a, text_len(a, IMM8), b, text_len(b, IMM8))
        }

        #[inline]
        #[target_feature(enable = "sse4.2")]
        #[rustc_legacy_const_generics(4)]
        pub fn $explicit<const IMM8: i32>(a: __m128i, la: i32, b: __m128i, lb: i32) -> $r {
            let $c = compare_text(a, la, b, lb, IMM8);
            $e
        }
    )*};
}

texts! {
    _mm_cmpistrm _mm_cmpestrm __m128i, c => c.mask(IMM8);
    _mm_cmpistri _mm_cmpestri i32, c => c.index(IMM8);
    _mm_cmpistrz _mm_cmpestrz i32, c => (c.b_len < c.n) as i32;
    _mm_cmpistrc _mm_cmpestrc i32, c => (c.bits != 0) as i32;
    _mm_cmpistrs _mm_cmpestrs i32, c => (c.a_len < c.n) as i32;
    _mm_cmpistro _mm_cmpestro i32, c => (c.bits & 1) as i32;
    _mm_cmpistra _mm_cmpestra i32, c => (c.bits == 0 && c.b_len == c.n) as i32;
}

pub const _SIDD_UBYTE_OPS: i32 = 0;
pub const _SIDD_UWORD_OPS: i32 = 1;
pub const _SIDD_SBYTE_OPS: i32 = 2;
pub const _SIDD_SWORD_OPS: i32 = 3;
pub const _SIDD_CMP_EQUAL_ANY: i32 = 0;
pub const _SIDD_CMP_RANGES: i32 = 4;
pub const _SIDD_CMP_EQUAL_EACH: i32 = 8;
pub const _SIDD_CMP_EQUAL_ORDERED: i32 = 12;
pub const _SIDD_POSITIVE_POLARITY: i32 = 0;
pub const _SIDD_NEGATIVE_POLARITY: i32 = 0x10;
pub const _SIDD_MASKED_POSITIVE_POLARITY: i32 = 0x20;
pub const _SIDD_MASKED_NEGATIVE_POLARITY: i32 = 0x30;
pub const _SIDD_LEAST_SIGNIFICANT: i32 = 0;
pub const _SIDD_MOST_SIGNIFICANT: i32 = 0x40;
pub const _SIDD_BIT_MASK: i32 = 0;
pub const _SIDD_UNIT_MASK: i32 = 0x40;
