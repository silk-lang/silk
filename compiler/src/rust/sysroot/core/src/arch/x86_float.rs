//! The floating point operations of SSE to AVX and FMA, written lane by lane.
use super::x86_simd::*;
use crate::intrinsics;
use crate::mem;
use crate::ptr;

extern "C" {
    fn fmaf(x: f32, y: f32, z: f32) -> f32;
    fn fma(x: f64, y: f64, z: f64) -> f64;
}

/// Each lane from the pair of lanes in the same place.
macro_rules! pairs {
    ($($f:literal { $($name:ident $v:ident [$lane:ident; $n:literal] $x:ident $y:ident => $e:expr;)* })*) => {$($(
        #[inline]
        #[target_feature(enable = $f)]
        pub fn $name(a: $v, b: $v) -> $v {
            unsafe {
                let mut a: [$lane; $n] = mem::transmute(a);
                let b: [$lane; $n] = mem::transmute(b);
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
    )*)*};
}

/// The lowest lane from the lowest lanes of `a` and `b`, and the other lanes of `a`.
macro_rules! lowest {
    ($($f:literal { $($name:ident $v:ident [$lane:ident; $n:literal] $x:ident $y:ident => $e:expr;)* })*) => {$($(
        #[inline]
        #[target_feature(enable = $f)]
        pub fn $name(a: $v, b: $v) -> $v {
            unsafe {
                let mut a: [$lane; $n] = mem::transmute(a);
                let b: [$lane; $n] = mem::transmute(b);
                let $x = a[0];
                let $y = b[0];
                a[0] = $e;
                mem::transmute(a)
            }
        }
    )*)*};
}

/// Each lane from the lane in the same place.
macro_rules! lanes {
    ($($f:literal { $($name:ident $v:ident [$lane:ident; $n:literal] $x:ident => $e:expr;)* })*) => {$($(
        #[inline]
        #[target_feature(enable = $f)]
        pub fn $name(a: $v) -> $v {
            unsafe {
                let mut a: [$lane; $n] = mem::transmute(a);
                let mut i = 0;
                while i < $n {
                    let $x = a[i];
                    a[i] = $e;
                    i += 1;
                }
                mem::transmute(a)
            }
        }
    )*)*};
}

/// Comparisons: a lane has all bits set where the comparison holds. The first name compares all
/// lanes and the second one the lowest.
macro_rules! compares {
    ($($f:literal { $($name:ident $low:ident $v:ident [$lane:ident $bits:ident; $n:literal] $x:ident $y:ident => $e:expr;)* })*) => {$($(
        #[inline]
        #[target_feature(enable = $f)]
        pub fn $name(a: $v, b: $v) -> $v {
            unsafe {
                let a: [$lane; $n] = mem::transmute(a);
                let b: [$lane; $n] = mem::transmute(b);
                let mut r: [$bits; $n] = [0; $n];
                let mut i = 0;
                while i < $n {
                    let $x = a[i];
                    let $y = b[i];
                    if $e {
                        r[i] = !0;
                    }
                    i += 1;
                }
                mem::transmute(r)
            }
        }

        #[inline]
        #[target_feature(enable = $f)]
        pub fn $low(a: $v, b: $v) -> $v {
            unsafe {
                let mut r: [$bits; $n] = mem::transmute(a);
                let a: [$lane; $n] = mem::transmute(a);
                let b: [$lane; $n] = mem::transmute(b);
                let $x = a[0];
                let $y = b[0];
                r[0] = if $e { !0 } else { 0 };
                mem::transmute(r)
            }
        }
    )*)*};
}

/// Whether the lowest lanes compare as given.
macro_rules! tests {
    ($($f:literal { $($name:ident $quiet:ident $v:ident [$lane:ident; $n:literal] $x:ident $y:ident => $e:expr;)* })*) => {$($(
        #[inline]
        #[target_feature(enable = $f)]
        pub fn $name(a: $v, b: $v) -> i32 {
            unsafe {
                let a: [$lane; $n] = mem::transmute(a);
                let b: [$lane; $n] = mem::transmute(b);
                let $x = a[0];
                let $y = b[0];
                $e as i32
            }
        }

        #[inline]
        #[target_feature(enable = $f)]
        pub fn $quiet(a: $v, b: $v) -> i32 {
            $name(a, b)
        }
    )*)*};
}

/// Functions of vectors, whose expression makes the lanes of the result from those of the arguments.
macro_rules! lists {
    ($($f:literal { $($name:ident ($($a:ident: $v:ident as $t:ty),*) -> $r:ident [$lane:ty; $n:literal] $e:expr;)* })*) => {$($(
        #[inline]
        #[target_feature(enable = $f)]
        pub fn $name($($a: $v),*) -> $r {
            unsafe {
                $(let $a: $t = mem::transmute($a);)*
                let r: [$lane; $n] = $e;
                mem::transmute(r)
            }
        }
    )*)*};
}

/// The same with an immediate, whose place among the parameters comes first.
macro_rules! lists_imm {
    ($($f:literal { $($at:literal $name:ident <$k:ident> ($($a:ident: $v:ident as $t:ty),*) -> $r:ident [$lane:ty; $n:literal] $e:expr;)* })*) => {$($(
        #[inline]
        #[target_feature(enable = $f)]
        #[rustc_legacy_const_generics($at)]
        pub fn $name<const $k: i32>($($a: $v),*) -> $r {
            unsafe {
                $(let $a: $t = mem::transmute($a);)*
                let r: [$lane; $n] = $e;
                mem::transmute(r)
            }
        }
    )*)*};
}

/// Operations of 256 bits that work on each half.
macro_rules! halves {
    ($($f:literal { $($name:ident ($($a:ident: $v:ident as $h:ident),*) -> $r:ident $part:ident;)* })*) => {$($(
        #[inline]
        #[target_feature(enable = $f)]
        pub fn $name($($a: $v),*) -> $r {
            unsafe {
                $(let $a: [$h; 2] = mem::transmute($a);)*
                mem::transmute([$part($($a[0]),*), $part($($a[1]),*)])
            }
        }
    )*)*};
}

/// The same with the immediate for both halves.
macro_rules! halves_imm {
    ($($f:literal { $($at:literal $name:ident ($($a:ident: $v:ident as $h:ident),*) -> $r:ident $part:ident;)* })*) => {$($(
        #[inline]
        #[target_feature(enable = $f)]
        #[rustc_legacy_const_generics($at)]
        pub fn $name<const IMM: i32>($($a: $v),*) -> $r {
            unsafe {
                $(let $a: [$h; 2] = mem::transmute($a);)*
                mem::transmute([$part::<IMM>($($a[0]),*), $part::<IMM>($($a[1]),*)])
            }
        }
    )*)*};
}

/// Conversions that keep the bits, see `casts!` of the integer operations.
macro_rules! casts {
    ($($f:literal { $($name:ident $from:ident => $to:ident;)* })*) => {$($(
        #[inline]
        #[target_feature(enable = $f)]
        pub fn $name(a: $from) -> $to {
            unsafe {
                let mut r: $to = mem::zeroed();
                let n = if mem::size_of::<$from>() < mem::size_of::<$to>() {
                    mem::size_of::<$from>()
                } else {
                    mem::size_of::<$to>()
                };
                ptr::copy_nonoverlapping(&a as *const $from as *const u8, &mut r as *mut $to as *mut u8, n);
                r
            }
        }
    )*)*};
}

macro_rules! memory {
    ($($f:literal { $($load:ident $loadu:ident $store:ident $storeu:ident $stream:ident $v:ident $p:ty;)* })*) => {$($(
        #[inline]
        #[target_feature(enable = $f)]
        pub unsafe fn $load(mem_addr: *const $p) -> $v {
            *(mem_addr as *const $v)
        }

        #[inline]
        #[target_feature(enable = $f)]
        pub unsafe fn $loadu(mem_addr: *const $p) -> $v {
            ptr::read_unaligned(mem_addr as *const $v)
        }

        #[inline]
        #[target_feature(enable = $f)]
        pub unsafe fn $store(mem_addr: *mut $p, a: $v) {
            *(mem_addr as *mut $v) = a;
        }

        #[inline]
        #[target_feature(enable = $f)]
        pub unsafe fn $storeu(mem_addr: *mut $p, a: $v) {
            ptr::write_unaligned(mem_addr as *mut $v, a);
        }

        #[inline]
        #[target_feature(enable = $f)]
        pub unsafe fn $stream(mem_addr: *mut $p, a: $v) {
            *(mem_addr as *mut $v) = a;
        }
    )*)*};
}

/// Loads and stores of the lanes whose mask has the highest bit set.
macro_rules! masked {
    ($($f:literal { $($load:ident $store:ident $v:ident $m:ident [$bits:ident; $n:literal] $p:ident;)* })*) => {$($(
        #[inline]
        #[target_feature(enable = $f)]
        pub unsafe fn $load(mem_addr: *const $p, mask: $m) -> $v {
            let mask: [$bits; $n] = mem::transmute(mask);
            let mut r: [$bits; $n] = [0; $n];
            let mut i = 0;
            while i < $n {
                if mask[i] < 0 {
                    r[i] = ptr::read_unaligned((mem_addr as *const $bits).add(i));
                }
                i += 1;
            }
            mem::transmute(r)
        }

        #[inline]
        #[target_feature(enable = $f)]
        pub unsafe fn $store(mem_addr: *mut $p, mask: $m, a: $v) {
            let mask: [$bits; $n] = mem::transmute(mask);
            let a: [$bits; $n] = mem::transmute(a);
            let mut i = 0;
            while i < $n {
                if mask[i] < 0 {
                    ptr::write_unaligned((mem_addr as *mut $bits).add(i), a[i]);
                }
                i += 1;
            }
        }
    )*)*};
}

/// Rounds like the low bits of the immediate of `roundps` say. Without a direction of its own the
/// immediate asks for the current one, which is to the nearest.
#[inline]
fn round(x: f64, how: i32) -> f64 {
    unsafe {
        match how & 7 {
            1 => intrinsics::floorf64(x),
            2 => intrinsics::ceilf64(x),
            3 => intrinsics::truncf64(x),
            _ => intrinsics::round_ties_even_f64(x),
        }
    }
}

/// The integer `x` as an `i32`, or the lowest one if it does not fit.
#[inline]
fn to_i32(x: f64) -> i32 {
    if x >= -2147483648.0 && x < 2147483648.0 { x as i32 } else { i32::MIN }
}

#[inline]
fn to_i64(x: f64) -> i64 {
    if x >= -9223372036854775808.0 && x < 9223372036854775808.0 { x as i64 } else { i64::MIN }
}

/// Whether the comparison with the number `how` of `cmpps` holds.
#[inline]
fn compare(x: f64, y: f64, how: i32) -> bool {
    let unordered = x != x || y != y;
    match how & 15 {
        0 => x == y,
        1 => x < y,
        2 => x <= y,
        3 => unordered,
        4 => x != y,
        5 => !(x < y),
        6 => !(x <= y),
        7 => !unordered,
        8 => x == y || unordered,
        9 => !(x >= y),
        10 => !(x > y),
        11 => false,
        12 => x != y && !unordered,
        13 => x >= y,
        14 => x > y,
        _ => true,
    }
}

#[inline]
fn sqrt32(x: f32) -> f32 {
    unsafe { intrinsics::sqrtf32(x) }
}

#[inline]
fn sqrt64(x: f64) -> f64 {
    unsafe { intrinsics::sqrtf64(x) }
}

pairs! {
    "sse" {
        _mm_add_ps __m128 [f32; 4] x y => x + y;
        _mm_sub_ps __m128 [f32; 4] x y => x - y;
        _mm_mul_ps __m128 [f32; 4] x y => x * y;
        _mm_div_ps __m128 [f32; 4] x y => x / y;
        _mm_min_ps __m128 [f32; 4] x y => if x < y { x } else { y };
        _mm_max_ps __m128 [f32; 4] x y => if x > y { x } else { y };
        _mm_and_ps __m128 [u32; 4] x y => x & y;
        _mm_andnot_ps __m128 [u32; 4] x y => !x & y;
        _mm_or_ps __m128 [u32; 4] x y => x | y;
        _mm_xor_ps __m128 [u32; 4] x y => x ^ y;
    }
    "sse2" {
        _mm_add_pd __m128d [f64; 2] x y => x + y;
        _mm_sub_pd __m128d [f64; 2] x y => x - y;
        _mm_mul_pd __m128d [f64; 2] x y => x * y;
        _mm_div_pd __m128d [f64; 2] x y => x / y;
        _mm_min_pd __m128d [f64; 2] x y => if x < y { x } else { y };
        _mm_max_pd __m128d [f64; 2] x y => if x > y { x } else { y };
        _mm_and_pd __m128d [u64; 2] x y => x & y;
        _mm_andnot_pd __m128d [u64; 2] x y => !x & y;
        _mm_or_pd __m128d [u64; 2] x y => x | y;
        _mm_xor_pd __m128d [u64; 2] x y => x ^ y;
    }
}

lowest! {
    "sse" {
        _mm_add_ss __m128 [f32; 4] x y => x + y;
        _mm_sub_ss __m128 [f32; 4] x y => x - y;
        _mm_mul_ss __m128 [f32; 4] x y => x * y;
        _mm_div_ss __m128 [f32; 4] x y => x / y;
        _mm_min_ss __m128 [f32; 4] x y => if x < y { x } else { y };
        _mm_max_ss __m128 [f32; 4] x y => if x > y { x } else { y };
        _mm_move_ss __m128 [f32; 4] _x y => y;
    }
    "sse2" {
        _mm_add_sd __m128d [f64; 2] x y => x + y;
        _mm_sub_sd __m128d [f64; 2] x y => x - y;
        _mm_mul_sd __m128d [f64; 2] x y => x * y;
        _mm_div_sd __m128d [f64; 2] x y => x / y;
        _mm_min_sd __m128d [f64; 2] x y => if x < y { x } else { y };
        _mm_max_sd __m128d [f64; 2] x y => if x > y { x } else { y };
        _mm_sqrt_sd __m128d [f64; 2] _x y => sqrt64(y);
        _mm_move_sd __m128d [f64; 2] _x y => y;
    }
    "sse4.1" {
        _mm_floor_ss __m128 [f32; 4] _x y => round(y as f64, 1) as f32;
        _mm_floor_sd __m128d [f64; 2] _x y => round(y, 1);
        _mm_ceil_ss __m128 [f32; 4] _x y => round(y as f64, 2) as f32;
        _mm_ceil_sd __m128d [f64; 2] _x y => round(y, 2);
    }
}

lanes! {
    "sse" {
        _mm_sqrt_ps __m128 [f32; 4] x => sqrt32(x);
    }
    "sse2" {
        _mm_sqrt_pd __m128d [f64; 2] x => sqrt64(x);
    }
    "sse4.1" {
        _mm_floor_ps __m128 [f32; 4] x => round(x as f64, 1) as f32;
        _mm_floor_pd __m128d [f64; 2] x => round(x, 1);
        _mm_ceil_ps __m128 [f32; 4] x => round(x as f64, 2) as f32;
        _mm_ceil_pd __m128d [f64; 2] x => round(x, 2);
    }
}

compares! {
    "sse" {
        _mm_cmpeq_ps _mm_cmpeq_ss __m128 [f32 u32; 4] x y => x == y;
        _mm_cmplt_ps _mm_cmplt_ss __m128 [f32 u32; 4] x y => x < y;
        _mm_cmple_ps _mm_cmple_ss __m128 [f32 u32; 4] x y => x <= y;
        _mm_cmpgt_ps _mm_cmpgt_ss __m128 [f32 u32; 4] x y => x > y;
        _mm_cmpge_ps _mm_cmpge_ss __m128 [f32 u32; 4] x y => x >= y;
        _mm_cmpneq_ps _mm_cmpneq_ss __m128 [f32 u32; 4] x y => x != y;
        _mm_cmpnlt_ps _mm_cmpnlt_ss __m128 [f32 u32; 4] x y => !(x < y);
        _mm_cmpnle_ps _mm_cmpnle_ss __m128 [f32 u32; 4] x y => !(x <= y);
        _mm_cmpngt_ps _mm_cmpngt_ss __m128 [f32 u32; 4] x y => !(x > y);
        _mm_cmpnge_ps _mm_cmpnge_ss __m128 [f32 u32; 4] x y => !(x >= y);
        _mm_cmpord_ps _mm_cmpord_ss __m128 [f32 u32; 4] x y => x == x && y == y;
        _mm_cmpunord_ps _mm_cmpunord_ss __m128 [f32 u32; 4] x y => x != x || y != y;
    }
    "sse2" {
        _mm_cmpeq_pd _mm_cmpeq_sd __m128d [f64 u64; 2] x y => x == y;
        _mm_cmplt_pd _mm_cmplt_sd __m128d [f64 u64; 2] x y => x < y;
        _mm_cmple_pd _mm_cmple_sd __m128d [f64 u64; 2] x y => x <= y;
        _mm_cmpgt_pd _mm_cmpgt_sd __m128d [f64 u64; 2] x y => x > y;
        _mm_cmpge_pd _mm_cmpge_sd __m128d [f64 u64; 2] x y => x >= y;
        _mm_cmpneq_pd _mm_cmpneq_sd __m128d [f64 u64; 2] x y => x != y;
        _mm_cmpnlt_pd _mm_cmpnlt_sd __m128d [f64 u64; 2] x y => !(x < y);
        _mm_cmpnle_pd _mm_cmpnle_sd __m128d [f64 u64; 2] x y => !(x <= y);
        _mm_cmpngt_pd _mm_cmpngt_sd __m128d [f64 u64; 2] x y => !(x > y);
        _mm_cmpnge_pd _mm_cmpnge_sd __m128d [f64 u64; 2] x y => !(x >= y);
        _mm_cmpord_pd _mm_cmpord_sd __m128d [f64 u64; 2] x y => x == x && y == y;
        _mm_cmpunord_pd _mm_cmpunord_sd __m128d [f64 u64; 2] x y => x != x || y != y;
    }
}

tests! {
    "sse" {
        _mm_comieq_ss _mm_ucomieq_ss __m128 [f32; 4] x y => (x == y);
        _mm_comilt_ss _mm_ucomilt_ss __m128 [f32; 4] x y => (x < y);
        _mm_comile_ss _mm_ucomile_ss __m128 [f32; 4] x y => (x <= y);
        _mm_comigt_ss _mm_ucomigt_ss __m128 [f32; 4] x y => (x > y);
        _mm_comige_ss _mm_ucomige_ss __m128 [f32; 4] x y => (x >= y);
        _mm_comineq_ss _mm_ucomineq_ss __m128 [f32; 4] x y => (x != y);
    }
    "sse2" {
        _mm_comieq_sd _mm_ucomieq_sd __m128d [f64; 2] x y => (x == y);
        _mm_comilt_sd _mm_ucomilt_sd __m128d [f64; 2] x y => (x < y);
        _mm_comile_sd _mm_ucomile_sd __m128d [f64; 2] x y => (x <= y);
        _mm_comigt_sd _mm_ucomigt_sd __m128d [f64; 2] x y => (x > y);
        _mm_comige_sd _mm_ucomige_sd __m128d [f64; 2] x y => (x >= y);
        _mm_comineq_sd _mm_ucomineq_sd __m128d [f64; 2] x y => (x != y);
    }
}

lists! {
    "sse" {
        _mm_sqrt_ss(a: __m128 as [f32; 4]) -> __m128 [f32; 4] [sqrt32(a[0]), a[1], a[2], a[3]];
        _mm_unpackhi_ps(a: __m128 as [f32; 4], b: __m128 as [f32; 4]) -> __m128 [f32; 4] [a[2], b[2], a[3], b[3]];
        _mm_unpacklo_ps(a: __m128 as [f32; 4], b: __m128 as [f32; 4]) -> __m128 [f32; 4] [a[0], b[0], a[1], b[1]];
        _mm_movehl_ps(a: __m128 as [f32; 4], b: __m128 as [f32; 4]) -> __m128 [f32; 4] [b[2], b[3], a[2], a[3]];
        _mm_movelh_ps(a: __m128 as [f32; 4], b: __m128 as [f32; 4]) -> __m128 [f32; 4] [a[0], a[1], b[0], b[1]];
        _mm_cvtsi32_ss(a: __m128 as [f32; 4], b: i32 as i32) -> __m128 [f32; 4] [b as f32, a[1], a[2], a[3]];
        _mm_cvt_si2ss(a: __m128 as [f32; 4], b: i32 as i32) -> __m128 [f32; 4] [b as f32, a[1], a[2], a[3]];
        _mm_set_ss(a: f32 as f32) -> __m128 [f32; 4] [a, 0.0, 0.0, 0.0];
        _mm_set1_ps(a: f32 as f32) -> __m128 [f32; 4] [a; 4];
        _mm_set_ps1(a: f32 as f32) -> __m128 [f32; 4] [a; 4];
        _mm_set_ps(a: f32 as f32, b: f32 as f32, c: f32 as f32, d: f32 as f32) -> __m128 [f32; 4] [d, c, b, a];
        _mm_setr_ps(a: f32 as f32, b: f32 as f32, c: f32 as f32, d: f32 as f32) -> __m128 [f32; 4] [a, b, c, d];
        _mm_setzero_ps() -> __m128 [f32; 4] [0.0; 4];
        _mm_undefined_ps() -> __m128 [f32; 4] [0.0; 4];
    }
    "sse2" {
        _mm_unpackhi_pd(a: __m128d as [f64; 2], b: __m128d as [f64; 2]) -> __m128d [f64; 2] [a[1], b[1]];
        _mm_unpacklo_pd(a: __m128d as [f64; 2], b: __m128d as [f64; 2]) -> __m128d [f64; 2] [a[0], b[0]];
        _mm_set_sd(a: f64 as f64) -> __m128d [f64; 2] [a, 0.0];
        _mm_set1_pd(a: f64 as f64) -> __m128d [f64; 2] [a, a];
        _mm_set_pd1(a: f64 as f64) -> __m128d [f64; 2] [a, a];
        _mm_set_pd(a: f64 as f64, b: f64 as f64) -> __m128d [f64; 2] [b, a];
        _mm_setr_pd(a: f64 as f64, b: f64 as f64) -> __m128d [f64; 2] [a, b];
        _mm_setzero_pd() -> __m128d [f64; 2] [0.0; 2];
        _mm_undefined_pd() -> __m128d [f64; 2] [0.0; 2];
        _mm_cvtepi32_pd(a: __m128i as [i32; 4]) -> __m128d [f64; 2] [a[0] as f64, a[1] as f64];
        _mm_cvtsi32_sd(a: __m128d as [f64; 2], b: i32 as i32) -> __m128d [f64; 2] [b as f64, a[1]];
        _mm_cvtepi32_ps(a: __m128i as [i32; 4]) -> __m128 [f32; 4] [a[0] as f32, a[1] as f32, a[2] as f32, a[3] as f32];
        _mm_cvtps_epi32(a: __m128 as [f32; 4]) -> __m128i [i32; 4] [
            to_i32(round(a[0] as f64, 0)), to_i32(round(a[1] as f64, 0)), to_i32(round(a[2] as f64, 0)), to_i32(round(a[3] as f64, 0)),
        ];
        _mm_cvttps_epi32(a: __m128 as [f32; 4]) -> __m128i [i32; 4] [
            to_i32(round(a[0] as f64, 3)), to_i32(round(a[1] as f64, 3)), to_i32(round(a[2] as f64, 3)), to_i32(round(a[3] as f64, 3)),
        ];
        _mm_cvtpd_epi32(a: __m128d as [f64; 2]) -> __m128i [i32; 4] [to_i32(round(a[0], 0)), to_i32(round(a[1], 0)), 0, 0];
        _mm_cvttpd_epi32(a: __m128d as [f64; 2]) -> __m128i [i32; 4] [to_i32(round(a[0], 3)), to_i32(round(a[1], 3)), 0, 0];
        _mm_cvtpd_ps(a: __m128d as [f64; 2]) -> __m128 [f32; 4] [a[0] as f32, a[1] as f32, 0.0, 0.0];
        _mm_cvtps_pd(a: __m128 as [f32; 4]) -> __m128d [f64; 2] [a[0] as f64, a[1] as f64];
        _mm_cvtsd_ss(a: __m128 as [f32; 4], b: __m128d as [f64; 2]) -> __m128 [f32; 4] [b[0] as f32, a[1], a[2], a[3]];
        _mm_cvtss_sd(a: __m128d as [f64; 2], b: __m128 as [f32; 4]) -> __m128d [f64; 2] [b[0] as f64, a[1]];
    }
    "sse3" {
        _mm_addsub_ps(a: __m128 as [f32; 4], b: __m128 as [f32; 4]) -> __m128 [f32; 4] [a[0] - b[0], a[1] + b[1], a[2] - b[2], a[3] + b[3]];
        _mm_addsub_pd(a: __m128d as [f64; 2], b: __m128d as [f64; 2]) -> __m128d [f64; 2] [a[0] - b[0], a[1] + b[1]];
        _mm_hadd_ps(a: __m128 as [f32; 4], b: __m128 as [f32; 4]) -> __m128 [f32; 4] [a[0] + a[1], a[2] + a[3], b[0] + b[1], b[2] + b[3]];
        _mm_hadd_pd(a: __m128d as [f64; 2], b: __m128d as [f64; 2]) -> __m128d [f64; 2] [a[0] + a[1], b[0] + b[1]];
        _mm_hsub_ps(a: __m128 as [f32; 4], b: __m128 as [f32; 4]) -> __m128 [f32; 4] [a[0] - a[1], a[2] - a[3], b[0] - b[1], b[2] - b[3]];
        _mm_hsub_pd(a: __m128d as [f64; 2], b: __m128d as [f64; 2]) -> __m128d [f64; 2] [a[0] - a[1], b[0] - b[1]];
        _mm_movedup_pd(a: __m128d as [f64; 2]) -> __m128d [f64; 2] [a[0], a[0]];
        _mm_movehdup_ps(a: __m128 as [f32; 4]) -> __m128 [f32; 4] [a[1], a[1], a[3], a[3]];
        _mm_moveldup_ps(a: __m128 as [f32; 4]) -> __m128 [f32; 4] [a[0], a[0], a[2], a[2]];
    }
    "sse4.1" {
        _mm_blendv_ps(a: __m128 as [f32; 4], b: __m128 as [f32; 4], mask: __m128 as [i32; 4]) -> __m128 [f32; 4] {
            let mut r = a;
            let mut i = 0;
            while i < 4 {
                if mask[i] < 0 {
                    r[i] = b[i];
                }
                i += 1;
            }
            r
        };
        _mm_blendv_pd(a: __m128d as [f64; 2], b: __m128d as [f64; 2], mask: __m128d as [i64; 2]) -> __m128d [f64; 2] [
            if mask[0] < 0 { b[0] } else { a[0] },
            if mask[1] < 0 { b[1] } else { a[1] },
        ];
    }
    "avx" {
        _mm_permutevar_ps(a: __m128 as [f32; 4], b: __m128i as [usize; 2]) -> __m128 [f32; 4] [
            a[b[0] & 3], a[(b[0] >> 32) & 3], a[b[1] & 3], a[(b[1] >> 32) & 3],
        ];
        _mm_permutevar_pd(a: __m128d as [f64; 2], b: __m128i as [usize; 2]) -> __m128d [f64; 2] [a[(b[0] >> 1) & 1], a[(b[1] >> 1) & 1]];
        _mm256_set1_ps(a: f32 as f32) -> __m256 [f32; 8] [a; 8];
        _mm256_set1_pd(a: f64 as f64) -> __m256d [f64; 4] [a; 4];
        _mm256_setzero_ps() -> __m256 [f32; 8] [0.0; 8];
        _mm256_setzero_pd() -> __m256d [f64; 4] [0.0; 4];
        _mm256_undefined_ps() -> __m256 [f32; 8] [0.0; 8];
        _mm256_undefined_pd() -> __m256d [f64; 4] [0.0; 4];
        _mm256_set_pd(a: f64 as f64, b: f64 as f64, c: f64 as f64, d: f64 as f64) -> __m256d [f64; 4] [d, c, b, a];
        _mm256_setr_pd(a: f64 as f64, b: f64 as f64, c: f64 as f64, d: f64 as f64) -> __m256d [f64; 4] [a, b, c, d];
        _mm256_set_ps(a: f32 as f32, b: f32 as f32, c: f32 as f32, d: f32 as f32, e: f32 as f32, f: f32 as f32, g: f32 as f32, h: f32 as f32) -> __m256 [f32; 8] [h, g, f, e, d, c, b, a];
        _mm256_setr_ps(a: f32 as f32, b: f32 as f32, c: f32 as f32, d: f32 as f32, e: f32 as f32, f: f32 as f32, g: f32 as f32, h: f32 as f32) -> __m256 [f32; 8] [a, b, c, d, e, f, g, h];
        _mm256_set_m128(hi: __m128 as __m128, lo: __m128 as __m128) -> __m256 [__m128; 2] [lo, hi];
        _mm256_set_m128d(hi: __m128d as __m128d, lo: __m128d as __m128d) -> __m256d [__m128d; 2] [lo, hi];
        _mm256_setr_m128(lo: __m128 as __m128, hi: __m128 as __m128) -> __m256 [__m128; 2] [lo, hi];
        _mm256_setr_m128d(lo: __m128d as __m128d, hi: __m128d as __m128d) -> __m256d [__m128d; 2] [lo, hi];
        _mm256_cvtepi32_pd(a: __m128i as [i32; 4]) -> __m256d [f64; 4] [a[0] as f64, a[1] as f64, a[2] as f64, a[3] as f64];
        _mm256_cvtps_pd(a: __m128 as [f32; 4]) -> __m256d [f64; 4] [a[0] as f64, a[1] as f64, a[2] as f64, a[3] as f64];
        _mm256_cvtpd_ps(a: __m256d as [f64; 4]) -> __m128 [f32; 4] [a[0] as f32, a[1] as f32, a[2] as f32, a[3] as f32];
        _mm256_cvtpd_epi32(a: __m256d as [f64; 4]) -> __m128i [i32; 4] [
            to_i32(round(a[0], 0)), to_i32(round(a[1], 0)), to_i32(round(a[2], 0)), to_i32(round(a[3], 0)),
        ];
        _mm256_cvttpd_epi32(a: __m256d as [f64; 4]) -> __m128i [i32; 4] [
            to_i32(round(a[0], 3)), to_i32(round(a[1], 3)), to_i32(round(a[2], 3)), to_i32(round(a[3], 3)),
        ];
    }
    "avx2" {
        _mm_broadcastss_ps(a: __m128 as [f32; 4]) -> __m128 [f32; 4] [a[0]; 4];
        _mm256_broadcastss_ps(a: __m128 as [f32; 4]) -> __m256 [f32; 8] [a[0]; 8];
        _mm_broadcastsd_pd(a: __m128d as [f64; 2]) -> __m128d [f64; 2] [a[0]; 2];
        _mm256_broadcastsd_pd(a: __m128d as [f64; 2]) -> __m256d [f64; 4] [a[0]; 4];
        _mm256_permutevar8x32_ps(a: __m256 as [f32; 8], idx: __m256i as [u32; 8]) -> __m256 [f32; 8] {
            let mut r = a;
            let mut i = 0;
            while i < 8 {
                r[i] = a[(idx[i] & 7) as usize];
                i += 1;
            }
            r
        };
    }
}

lists_imm! {
    "sse" {
        2 _mm_shuffle_ps<MASK>(a: __m128 as [f32; 4], b: __m128 as [f32; 4]) -> __m128 [f32; 4] [
            a[(MASK & 3) as usize], a[((MASK >> 2) & 3) as usize], b[((MASK >> 4) & 3) as usize], b[((MASK >> 6) & 3) as usize],
        ];
    }
    "sse2" {
        2 _mm_shuffle_pd<MASK>(a: __m128d as [f64; 2], b: __m128d as [f64; 2]) -> __m128d [f64; 2] [
            a[(MASK & 1) as usize], b[((MASK >> 1) & 1) as usize],
        ];
    }
    "sse4.1" {
        2 _mm_blend_ps<IMM4>(a: __m128 as [f32; 4], b: __m128 as [f32; 4]) -> __m128 [f32; 4] [
            if IMM4 & 1 != 0 { b[0] } else { a[0] },
            if IMM4 & 2 != 0 { b[1] } else { a[1] },
            if IMM4 & 4 != 0 { b[2] } else { a[2] },
            if IMM4 & 8 != 0 { b[3] } else { a[3] },
        ];
        2 _mm_blend_pd<IMM2>(a: __m128d as [f64; 2], b: __m128d as [f64; 2]) -> __m128d [f64; 2] [
            if IMM2 & 1 != 0 { b[0] } else { a[0] },
            if IMM2 & 2 != 0 { b[1] } else { a[1] },
        ];
        2 _mm_insert_ps<IMM8>(a: __m128 as [f32; 4], b: __m128 as [f32; 4]) -> __m128 [f32; 4] {
            let mut r = a;
            r[((IMM8 >> 4) & 3) as usize] = b[((IMM8 >> 6) & 3) as usize];
            let mut i = 0;
            while i < 4 {
                if (IMM8 >> i) & 1 != 0 {
                    r[i] = 0.0;
                }
                i += 1;
            }
            r
        };
        2 _mm_dp_ps<IMM8>(a: __m128 as [f32; 4], b: __m128 as [f32; 4]) -> __m128 [f32; 4] {
            let mut p = [0f32; 4];
            let mut i = 0;
            while i < 4 {
                if (IMM8 >> (4 + i)) & 1 != 0 {
                    p[i] = a[i] * b[i];
                }
                i += 1;
            }
            let sum = (p[0] + p[1]) + (p[2] + p[3]);
            let mut r = [0f32; 4];
            i = 0;
            while i < 4 {
                if (IMM8 >> i) & 1 != 0 {
                    r[i] = sum;
                }
                i += 1;
            }
            r
        };
        2 _mm_dp_pd<IMM8>(a: __m128d as [f64; 2], b: __m128d as [f64; 2]) -> __m128d [f64; 2] {
            let x = if IMM8 & 16 != 0 { a[0] * b[0] } else { 0.0 };
            let y = if IMM8 & 32 != 0 { a[1] * b[1] } else { 0.0 };
            let sum = x + y;
            [if IMM8 & 1 != 0 { sum } else { 0.0 }, if IMM8 & 2 != 0 { sum } else { 0.0 }]
        };
        1 _mm_round_ps<ROUNDING>(a: __m128 as [f32; 4]) -> __m128 [f32; 4] [
            round(a[0] as f64, ROUNDING) as f32, round(a[1] as f64, ROUNDING) as f32,
            round(a[2] as f64, ROUNDING) as f32, round(a[3] as f64, ROUNDING) as f32,
        ];
        1 _mm_round_pd<ROUNDING>(a: __m128d as [f64; 2]) -> __m128d [f64; 2] [round(a[0], ROUNDING), round(a[1], ROUNDING)];
        2 _mm_round_ss<ROUNDING>(a: __m128 as [f32; 4], b: __m128 as [f32; 4]) -> __m128 [f32; 4] [
            round(b[0] as f64, ROUNDING) as f32, a[1], a[2], a[3],
        ];
        2 _mm_round_sd<ROUNDING>(a: __m128d as [f64; 2], b: __m128d as [f64; 2]) -> __m128d [f64; 2] [round(b[0], ROUNDING), a[1]];
    }
    "avx" {
        2 _mm_cmp_ps<IMM5>(a: __m128 as [f32; 4], b: __m128 as [f32; 4]) -> __m128 [u32; 4] {
            let mut r = [0u32; 4];
            let mut i = 0;
            while i < 4 {
                if compare(a[i] as f64, b[i] as f64, IMM5) {
                    r[i] = !0;
                }
                i += 1;
            }
            r
        };
        2 _mm_cmp_pd<IMM5>(a: __m128d as [f64; 2], b: __m128d as [f64; 2]) -> __m128d [u64; 2] [
            if compare(a[0], b[0], IMM5) { !0 } else { 0 },
            if compare(a[1], b[1], IMM5) { !0 } else { 0 },
        ];
        2 _mm_cmp_ss<IMM5>(a: __m128 as [f32; 4], b: __m128 as [f32; 4]) -> __m128 [f32; 4] [
            if compare(a[0] as f64, b[0] as f64, IMM5) { f32::from_bits(!0) } else { 0.0 }, a[1], a[2], a[3],
        ];
        2 _mm_cmp_sd<IMM5>(a: __m128d as [f64; 2], b: __m128d as [f64; 2]) -> __m128d [f64; 2] [
            if compare(a[0], b[0], IMM5) { f64::from_bits(!0) } else { 0.0 }, a[1],
        ];
        1 _mm_permute_ps<IMM8>(a: __m128 as [f32; 4]) -> __m128 [f32; 4] [
            a[(IMM8 & 3) as usize], a[((IMM8 >> 2) & 3) as usize], a[((IMM8 >> 4) & 3) as usize], a[((IMM8 >> 6) & 3) as usize],
        ];
        1 _mm_permute_pd<IMM2>(a: __m128d as [f64; 2]) -> __m128d [f64; 2] [a[(IMM2 & 1) as usize], a[((IMM2 >> 1) & 1) as usize]];
        1 _mm256_permute_pd<IMM4>(a: __m256d as [f64; 4]) -> __m256d [f64; 4] [
            a[(IMM4 & 1) as usize], a[((IMM4 >> 1) & 1) as usize], a[2 + ((IMM4 >> 2) & 1) as usize], a[2 + ((IMM4 >> 3) & 1) as usize],
        ];
        2 _mm256_shuffle_pd<MASK>(a: __m256d as [f64; 4], b: __m256d as [f64; 4]) -> __m256d [f64; 4] [
            a[(MASK & 1) as usize], b[((MASK >> 1) & 1) as usize], a[2 + ((MASK >> 2) & 1) as usize], b[2 + ((MASK >> 3) & 1) as usize],
        ];
        2 _mm256_blend_ps<IMM8>(a: __m256 as [f32; 8], b: __m256 as [f32; 8]) -> __m256 [f32; 8] {
            let mut r = a;
            let mut i = 0;
            while i < 8 {
                if (IMM8 >> i) & 1 != 0 {
                    r[i] = b[i];
                }
                i += 1;
            }
            r
        };
        2 _mm256_blend_pd<IMM4>(a: __m256d as [f64; 4], b: __m256d as [f64; 4]) -> __m256d [f64; 4] [
            if IMM4 & 1 != 0 { b[0] } else { a[0] },
            if IMM4 & 2 != 0 { b[1] } else { a[1] },
            if IMM4 & 4 != 0 { b[2] } else { a[2] },
            if IMM4 & 8 != 0 { b[3] } else { a[3] },
        ];
        1 _mm256_extractf128_ps<IMM1>(a: __m256 as [__m128; 2]) -> __m128 [__m128; 1] [a[(IMM1 & 1) as usize]];
        1 _mm256_extractf128_pd<IMM1>(a: __m256d as [__m128d; 2]) -> __m128d [__m128d; 1] [a[(IMM1 & 1) as usize]];
        2 _mm256_insertf128_ps<IMM1>(a: __m256 as [__m128; 2], b: __m128 as __m128) -> __m256 [__m128; 2] [
            if IMM1 & 1 == 0 { b } else { a[0] },
            if IMM1 & 1 != 0 { b } else { a[1] },
        ];
        2 _mm256_insertf128_pd<IMM1>(a: __m256d as [__m128d; 2], b: __m128d as __m128d) -> __m256d [__m128d; 2] [
            if IMM1 & 1 == 0 { b } else { a[0] },
            if IMM1 & 1 != 0 { b } else { a[1] },
        ];
        2 _mm256_permute2f128_ps<IMM8>(a: __m256 as [__m128; 2], b: __m256 as [__m128; 2]) -> __m256 [__m128; 2] [
            if IMM8 & 8 != 0 { _mm_setzero_ps() } else if IMM8 & 2 != 0 { b[(IMM8 & 1) as usize] } else { a[(IMM8 & 1) as usize] },
            if IMM8 & 128 != 0 { _mm_setzero_ps() } else if IMM8 & 32 != 0 { b[((IMM8 >> 4) & 1) as usize] } else { a[((IMM8 >> 4) & 1) as usize] },
        ];
        2 _mm256_permute2f128_pd<IMM8>(a: __m256d as [__m128d; 2], b: __m256d as [__m128d; 2]) -> __m256d [__m128d; 2] [
            if IMM8 & 8 != 0 { _mm_setzero_pd() } else if IMM8 & 2 != 0 { b[(IMM8 & 1) as usize] } else { a[(IMM8 & 1) as usize] },
            if IMM8 & 128 != 0 { _mm_setzero_pd() } else if IMM8 & 32 != 0 { b[((IMM8 >> 4) & 1) as usize] } else { a[((IMM8 >> 4) & 1) as usize] },
        ];
    }
    "avx2" {
        1 _mm256_permute4x64_pd<IMM8>(a: __m256d as [f64; 4]) -> __m256d [f64; 4] [
            a[(IMM8 & 3) as usize], a[((IMM8 >> 2) & 3) as usize], a[((IMM8 >> 4) & 3) as usize], a[((IMM8 >> 6) & 3) as usize],
        ];
    }
}

halves! {
    "avx" {
        _mm256_add_ps(a: __m256 as __m128, b: __m256 as __m128) -> __m256 _mm_add_ps;
        _mm256_add_pd(a: __m256d as __m128d, b: __m256d as __m128d) -> __m256d _mm_add_pd;
        _mm256_sub_ps(a: __m256 as __m128, b: __m256 as __m128) -> __m256 _mm_sub_ps;
        _mm256_sub_pd(a: __m256d as __m128d, b: __m256d as __m128d) -> __m256d _mm_sub_pd;
        _mm256_mul_ps(a: __m256 as __m128, b: __m256 as __m128) -> __m256 _mm_mul_ps;
        _mm256_mul_pd(a: __m256d as __m128d, b: __m256d as __m128d) -> __m256d _mm_mul_pd;
        _mm256_div_ps(a: __m256 as __m128, b: __m256 as __m128) -> __m256 _mm_div_ps;
        _mm256_div_pd(a: __m256d as __m128d, b: __m256d as __m128d) -> __m256d _mm_div_pd;
        _mm256_min_ps(a: __m256 as __m128, b: __m256 as __m128) -> __m256 _mm_min_ps;
        _mm256_min_pd(a: __m256d as __m128d, b: __m256d as __m128d) -> __m256d _mm_min_pd;
        _mm256_max_ps(a: __m256 as __m128, b: __m256 as __m128) -> __m256 _mm_max_ps;
        _mm256_max_pd(a: __m256d as __m128d, b: __m256d as __m128d) -> __m256d _mm_max_pd;
        _mm256_and_ps(a: __m256 as __m128, b: __m256 as __m128) -> __m256 _mm_and_ps;
        _mm256_and_pd(a: __m256d as __m128d, b: __m256d as __m128d) -> __m256d _mm_and_pd;
        _mm256_andnot_ps(a: __m256 as __m128, b: __m256 as __m128) -> __m256 _mm_andnot_ps;
        _mm256_andnot_pd(a: __m256d as __m128d, b: __m256d as __m128d) -> __m256d _mm_andnot_pd;
        _mm256_or_ps(a: __m256 as __m128, b: __m256 as __m128) -> __m256 _mm_or_ps;
        _mm256_or_pd(a: __m256d as __m128d, b: __m256d as __m128d) -> __m256d _mm_or_pd;
        _mm256_xor_ps(a: __m256 as __m128, b: __m256 as __m128) -> __m256 _mm_xor_ps;
        _mm256_xor_pd(a: __m256d as __m128d, b: __m256d as __m128d) -> __m256d _mm_xor_pd;
        _mm256_addsub_ps(a: __m256 as __m128, b: __m256 as __m128) -> __m256 _mm_addsub_ps;
        _mm256_addsub_pd(a: __m256d as __m128d, b: __m256d as __m128d) -> __m256d _mm_addsub_pd;
        _mm256_hadd_ps(a: __m256 as __m128, b: __m256 as __m128) -> __m256 _mm_hadd_ps;
        _mm256_hadd_pd(a: __m256d as __m128d, b: __m256d as __m128d) -> __m256d _mm_hadd_pd;
        _mm256_hsub_ps(a: __m256 as __m128, b: __m256 as __m128) -> __m256 _mm_hsub_ps;
        _mm256_hsub_pd(a: __m256d as __m128d, b: __m256d as __m128d) -> __m256d _mm_hsub_pd;
        _mm256_unpackhi_ps(a: __m256 as __m128, b: __m256 as __m128) -> __m256 _mm_unpackhi_ps;
        _mm256_unpackhi_pd(a: __m256d as __m128d, b: __m256d as __m128d) -> __m256d _mm_unpackhi_pd;
        _mm256_unpacklo_ps(a: __m256 as __m128, b: __m256 as __m128) -> __m256 _mm_unpacklo_ps;
        _mm256_unpacklo_pd(a: __m256d as __m128d, b: __m256d as __m128d) -> __m256d _mm_unpacklo_pd;
        _mm256_blendv_ps(a: __m256 as __m128, b: __m256 as __m128, c: __m256 as __m128) -> __m256 _mm_blendv_ps;
        _mm256_blendv_pd(a: __m256d as __m128d, b: __m256d as __m128d, c: __m256d as __m128d) -> __m256d _mm_blendv_pd;
        _mm256_permutevar_ps(a: __m256 as __m128, b: __m256i as __m128i) -> __m256 _mm_permutevar_ps;
        _mm256_permutevar_pd(a: __m256d as __m128d, b: __m256i as __m128i) -> __m256d _mm_permutevar_pd;
        _mm256_sqrt_ps(a: __m256 as __m128) -> __m256 _mm_sqrt_ps;
        _mm256_sqrt_pd(a: __m256d as __m128d) -> __m256d _mm_sqrt_pd;
        _mm256_floor_ps(a: __m256 as __m128) -> __m256 _mm_floor_ps;
        _mm256_floor_pd(a: __m256d as __m128d) -> __m256d _mm_floor_pd;
        _mm256_ceil_ps(a: __m256 as __m128) -> __m256 _mm_ceil_ps;
        _mm256_ceil_pd(a: __m256d as __m128d) -> __m256d _mm_ceil_pd;
        _mm256_movehdup_ps(a: __m256 as __m128) -> __m256 _mm_movehdup_ps;
        _mm256_moveldup_ps(a: __m256 as __m128) -> __m256 _mm_moveldup_ps;
        _mm256_movedup_pd(a: __m256d as __m128d) -> __m256d _mm_movedup_pd;
        _mm256_rcp_ps(a: __m256 as __m128) -> __m256 _mm_rcp_ps;
        _mm256_rsqrt_ps(a: __m256 as __m128) -> __m256 _mm_rsqrt_ps;
        _mm256_cvtepi32_ps(a: __m256i as __m128i) -> __m256 _mm_cvtepi32_ps;
        _mm256_cvtps_epi32(a: __m256 as __m128) -> __m256i _mm_cvtps_epi32;
        _mm256_cvttps_epi32(a: __m256 as __m128) -> __m256i _mm_cvttps_epi32;
    }
}

halves_imm! {
    "avx" {
        2 _mm256_shuffle_ps(a: __m256 as __m128, b: __m256 as __m128) -> __m256 _mm_shuffle_ps;
        2 _mm256_dp_ps(a: __m256 as __m128, b: __m256 as __m128) -> __m256 _mm_dp_ps;
        2 _mm256_cmp_ps(a: __m256 as __m128, b: __m256 as __m128) -> __m256 _mm_cmp_ps;
        2 _mm256_cmp_pd(a: __m256d as __m128d, b: __m256d as __m128d) -> __m256d _mm_cmp_pd;
        1 _mm256_permute_ps(a: __m256 as __m128) -> __m256 _mm_permute_ps;
        1 _mm256_round_ps(a: __m256 as __m128) -> __m256 _mm_round_ps;
        1 _mm256_round_pd(a: __m256d as __m128d) -> __m256d _mm_round_pd;
    }
}

casts! {
    "sse2" {
        _mm_castpd_ps __m128d => __m128;
        _mm_castps_pd __m128 => __m128d;
    }
    "avx" {
        _mm256_castpd_ps __m256d => __m256;
        _mm256_castps_pd __m256 => __m256d;
        _mm256_castps_si256 __m256 => __m256i;
        _mm256_castsi256_ps __m256i => __m256;
        _mm256_castpd_si256 __m256d => __m256i;
        _mm256_castsi256_pd __m256i => __m256d;
        _mm256_castps256_ps128 __m256 => __m128;
        _mm256_castpd256_pd128 __m256d => __m128d;
        _mm256_castps128_ps256 __m128 => __m256;
        _mm256_castpd128_pd256 __m128d => __m256d;
        _mm256_zextps128_ps256 __m128 => __m256;
        _mm256_zextpd128_pd256 __m128d => __m256d;
    }
}

memory! {
    "sse" {
        _mm_load_ps _mm_loadu_ps _mm_store_ps _mm_storeu_ps _mm_stream_ps __m128 f32;
    }
    "sse2" {
        _mm_load_pd _mm_loadu_pd _mm_store_pd _mm_storeu_pd _mm_stream_pd __m128d f64;
    }
    "avx" {
        _mm256_load_ps _mm256_loadu_ps _mm256_store_ps _mm256_storeu_ps _mm256_stream_ps __m256 f32;
        _mm256_load_pd _mm256_loadu_pd _mm256_store_pd _mm256_storeu_pd _mm256_stream_pd __m256d f64;
    }
}

masked! {
    "avx" {
        _mm_maskload_ps _mm_maskstore_ps __m128 __m128i [i32; 4] f32;
        _mm_maskload_pd _mm_maskstore_pd __m128d __m128i [i64; 2] f64;
        _mm256_maskload_ps _mm256_maskstore_ps __m256 __m256i [i32; 8] f32;
        _mm256_maskload_pd _mm256_maskstore_pd __m256d __m256i [i64; 4] f64;
    }
}

/// Approximations, whose bits the processor chooses.
macro_rules! estimates {
    ($($name:ident $op:literal;)*) => {$(
        #[inline]
        #[target_feature(enable = "sse")]
        pub fn $name(a: __m128) -> __m128 {
            unsafe {
                let mut r = a;
                asm!($op, r = inout(xmm_reg) r, options(pure, nomem, nostack, preserves_flags));
                r
            }
        }
    )*};
}

estimates! {
    _mm_rcp_ps "rcpps {r}, {r}";
    _mm_rcp_ss "rcpss {r}, {r}";
    _mm_rsqrt_ps "rsqrtps {r}, {r}";
    _mm_rsqrt_ss "rsqrtss {r}, {r}";
}

/// Single values from the lowest lane.
macro_rules! scalars {
    ($($f:literal { $($name:ident $v:ident [$lane:ident; $n:literal] -> $r:ident $x:ident => $e:expr;)* })*) => {$($(
        #[inline]
        #[target_feature(enable = $f)]
        pub fn $name(a: $v) -> $r {
            let a: [$lane; $n] = unsafe { mem::transmute(a) };
            let $x = a[0];
            $e
        }
    )*)*};
}

scalars! {
    "sse" {
        _mm_cvtss_f32 __m128 [f32; 4] -> f32 x => x;
        _mm_cvtss_si32 __m128 [f32; 4] -> i32 x => to_i32(round(x as f64, 0));
        _mm_cvt_ss2si __m128 [f32; 4] -> i32 x => to_i32(round(x as f64, 0));
        _mm_cvttss_si32 __m128 [f32; 4] -> i32 x => to_i32(round(x as f64, 3));
        _mm_cvtt_ss2si __m128 [f32; 4] -> i32 x => to_i32(round(x as f64, 3));
    }
    "sse2" {
        _mm_cvtsd_f64 __m128d [f64; 2] -> f64 x => x;
        _mm_cvtsd_si32 __m128d [f64; 2] -> i32 x => to_i32(round(x, 0));
        _mm_cvttsd_si32 __m128d [f64; 2] -> i32 x => to_i32(round(x, 3));
    }
    "avx" {
        _mm256_cvtss_f32 __m256 [f32; 8] -> f32 x => x;
        _mm256_cvtsd_f64 __m256d [f64; 4] -> f64 x => x;
    }
}

/// Tests of the sign bits of `a & b` and `!a & b`.
macro_rules! sign_tests {
    ($($testz:ident $testc:ident $testnzc:ident $v:ident [$lane:ident; $n:literal];)*) => {$(
        #[inline]
        #[target_feature(enable = "avx")]
        pub fn $testz(a: $v, b: $v) -> i32 {
            let a: [$lane; $n] = unsafe { mem::transmute(a) };
            let b: [$lane; $n] = unsafe { mem::transmute(b) };
            let mut both = 0;
            let mut i = 0;
            while i < $n {
                both |= a[i] & b[i];
                i += 1;
            }
            (both >= 0) as i32
        }

        #[inline]
        #[target_feature(enable = "avx")]
        pub fn $testc(a: $v, b: $v) -> i32 {
            let a: [$lane; $n] = unsafe { mem::transmute(a) };
            let b: [$lane; $n] = unsafe { mem::transmute(b) };
            let mut only = 0;
            let mut i = 0;
            while i < $n {
                only |= !a[i] & b[i];
                i += 1;
            }
            (only >= 0) as i32
        }

        #[inline]
        #[target_feature(enable = "avx")]
        pub fn $testnzc(a: $v, b: $v) -> i32 {
            ($testz(a, b) == 0 && $testc(a, b) == 0) as i32
        }
    )*};
}

sign_tests! {
    _mm_testz_ps _mm_testc_ps _mm_testnzc_ps __m128 [i32; 4];
    _mm_testz_pd _mm_testc_pd _mm_testnzc_pd __m128d [i64; 2];
    _mm256_testz_ps _mm256_testc_ps _mm256_testnzc_ps __m256 [i32; 8];
    _mm256_testz_pd _mm256_testc_pd _mm256_testnzc_pd __m256d [i64; 4];
}

#[inline]
#[target_feature(enable = "avx")]
pub fn _mm256_movemask_ps(a: __m256) -> i32 {
    let a: [__m128; 2] = unsafe { mem::transmute(a) };
    _mm_movemask_ps(a[0]) | (_mm_movemask_ps(a[1]) << 4)
}

#[inline]
#[target_feature(enable = "avx")]
pub fn _mm256_movemask_pd(a: __m256d) -> i32 {
    let a: [__m128d; 2] = unsafe { mem::transmute(a) };
    _mm_movemask_pd(a[0]) | (_mm_movemask_pd(a[1]) << 2)
}

#[inline]
#[target_feature(enable = "sse4.1")]
#[rustc_legacy_const_generics(1)]
pub fn _mm_extract_ps<const IMM8: i32>(a: __m128) -> i32 {
    let a: [i32; 4] = unsafe { mem::transmute(a) };
    a[(IMM8 & 3) as usize]
}

/// Products of `a` and `b` with `c` added, rounded once. The product is negated for the first flag,
/// and `c` for the second one in the lanes with even numbers and for the third one in the others.
macro_rules! fused {
    ($($ps:ident $pd:ident $ps256:ident $pd256:ident $p:literal $s:literal $t:literal;)*) => {$(
        #[inline]
        #[target_feature(enable = "fma")]
        pub fn $ps(a: __m128, b: __m128, c: __m128) -> __m128 {
            unsafe {
                let mut a: [f32; 4] = mem::transmute(a);
                let b: [f32; 4] = mem::transmute(b);
                let c: [f32; 4] = mem::transmute(c);
                let mut i = 0;
                while i < 4 {
                    let x = if $p { -a[i] } else { a[i] };
                    let z = if if i & 1 == 0 { $s } else { $t } { -c[i] } else { c[i] };
                    a[i] = fmaf(x, b[i], z);
                    i += 1;
                }
                mem::transmute(a)
            }
        }

        #[inline]
        #[target_feature(enable = "fma")]
        pub fn $pd(a: __m128d, b: __m128d, c: __m128d) -> __m128d {
            unsafe {
                let mut a: [f64; 2] = mem::transmute(a);
                let b: [f64; 2] = mem::transmute(b);
                let c: [f64; 2] = mem::transmute(c);
                let mut i = 0;
                while i < 2 {
                    let x = if $p { -a[i] } else { a[i] };
                    let z = if if i & 1 == 0 { $s } else { $t } { -c[i] } else { c[i] };
                    a[i] = fma(x, b[i], z);
                    i += 1;
                }
                mem::transmute(a)
            }
        }

        halves! {
            "fma" {
                $ps256(a: __m256 as __m128, b: __m256 as __m128, c: __m256 as __m128) -> __m256 $ps;
                $pd256(a: __m256d as __m128d, b: __m256d as __m128d, c: __m256d as __m128d) -> __m256d $pd;
            }
        }
    )*};
}

fused! {
    _mm_fmadd_ps _mm_fmadd_pd _mm256_fmadd_ps _mm256_fmadd_pd false false false;
    _mm_fmsub_ps _mm_fmsub_pd _mm256_fmsub_ps _mm256_fmsub_pd false true true;
    _mm_fnmadd_ps _mm_fnmadd_pd _mm256_fnmadd_ps _mm256_fnmadd_pd true false false;
    _mm_fnmsub_ps _mm_fnmsub_pd _mm256_fnmsub_ps _mm256_fnmsub_pd true true true;
    _mm_fmaddsub_ps _mm_fmaddsub_pd _mm256_fmaddsub_ps _mm256_fmaddsub_pd false true false;
    _mm_fmsubadd_ps _mm_fmsubadd_pd _mm256_fmsubadd_ps _mm256_fmsubadd_pd false false true;
}

/// The lowest lane of a fused operation, and the other lanes of `a`.
macro_rules! fused_lowest {
    ($($ss:ident $ps:ident $sd:ident $pd:ident;)*) => {$(
        #[inline]
        #[target_feature(enable = "fma")]
        pub fn $ss(a: __m128, b: __m128, c: __m128) -> __m128 {
            _mm_move_ss(a, $ps(a, b, c))
        }

        #[inline]
        #[target_feature(enable = "fma")]
        pub fn $sd(a: __m128d, b: __m128d, c: __m128d) -> __m128d {
            _mm_move_sd(a, $pd(a, b, c))
        }
    )*};
}

fused_lowest! {
    _mm_fmadd_ss _mm_fmadd_ps _mm_fmadd_sd _mm_fmadd_pd;
    _mm_fmsub_ss _mm_fmsub_ps _mm_fmsub_sd _mm_fmsub_pd;
    _mm_fnmadd_ss _mm_fnmadd_ps _mm_fnmadd_sd _mm_fnmadd_pd;
    _mm_fnmsub_ss _mm_fnmsub_ps _mm_fnmsub_sd _mm_fnmsub_pd;
}

#[inline]
#[target_feature(enable = "avx")]
pub fn _mm_broadcast_ss(a: &f32) -> __m128 {
    _mm_set1_ps(*a)
}

#[inline]
#[target_feature(enable = "avx")]
pub fn _mm256_broadcast_ss(a: &f32) -> __m256 {
    _mm256_set1_ps(*a)
}

#[inline]
#[target_feature(enable = "avx")]
pub fn _mm256_broadcast_sd(a: &f64) -> __m256d {
    _mm256_set1_pd(*a)
}

#[inline]
#[target_feature(enable = "avx")]
pub fn _mm256_broadcast_ps(a: &__m128) -> __m256 {
    _mm256_set_m128(*a, *a)
}

#[inline]
#[target_feature(enable = "avx")]
pub fn _mm256_broadcast_pd(a: &__m128d) -> __m256d {
    _mm256_set_m128d(*a, *a)
}

#[inline]
#[target_feature(enable = "sse")]
pub fn _MM_TRANSPOSE4_PS(row0: &mut __m128, row1: &mut __m128, row2: &mut __m128, row3: &mut __m128) {
    unsafe {
        let m: [[f32; 4]; 4] = mem::transmute([*row0, *row1, *row2, *row3]);
        *row0 = _mm_setr_ps(m[0][0], m[1][0], m[2][0], m[3][0]);
        *row1 = _mm_setr_ps(m[0][1], m[1][1], m[2][1], m[3][1]);
        *row2 = _mm_setr_ps(m[0][2], m[1][2], m[2][2], m[3][2]);
        *row3 = _mm_setr_ps(m[0][3], m[1][3], m[2][3], m[3][3]);
    }
}

/// Reads of single values.
macro_rules! loads {
    ($($f:literal { $($name:ident $p:ident -> $v:ident $x:ident => $e:expr;)* })*) => {$($(
        #[inline]
        #[target_feature(enable = $f)]
        pub unsafe fn $name(p: *const $p) -> $v {
            let $x = p;
            $e
        }
    )*)*};
}

loads! {
    "sse" {
        _mm_load_ss f32 -> __m128 p => _mm_set_ss(ptr::read_unaligned(p));
        _mm_load1_ps f32 -> __m128 p => _mm_set1_ps(ptr::read_unaligned(p));
        _mm_load_ps1 f32 -> __m128 p => _mm_set1_ps(ptr::read_unaligned(p));
        _mm_loadr_ps f32 -> __m128 p => _mm_set_ps(*p, *p.add(1), *p.add(2), *p.add(3));
    }
    "sse2" {
        _mm_load_sd f64 -> __m128d p => _mm_set_sd(ptr::read_unaligned(p));
        _mm_load1_pd f64 -> __m128d p => _mm_set1_pd(ptr::read_unaligned(p));
        _mm_load_pd1 f64 -> __m128d p => _mm_set1_pd(ptr::read_unaligned(p));
        _mm_loadr_pd f64 -> __m128d p => _mm_set_pd(*p, *p.add(1));
    }
    "sse3" {
        _mm_loaddup_pd f64 -> __m128d p => _mm_set1_pd(ptr::read_unaligned(p));
    }
}

/// Writes of single values.
macro_rules! stores {
    ($($f:literal { $($name:ident $lane:ident $v:ident [$t:ident; $n:literal] $p:ident $a:ident => $e:expr;)* })*) => {$($(
        #[inline]
        #[target_feature(enable = $f)]
        pub unsafe fn $name(p: *mut $lane, a: $v) {
            let $p = p;
            let $a: [$t; $n] = mem::transmute(a);
            $e
        }
    )*)*};
}

stores! {
    "sse" {
        _mm_store_ss f32 __m128 [f32; 4] p a => ptr::write_unaligned(p, a[0]);
        _mm_store1_ps f32 __m128 [f32; 4] p a => _mm_store_ps(p, _mm_set1_ps(a[0]));
        _mm_store_ps1 f32 __m128 [f32; 4] p a => _mm_store_ps(p, _mm_set1_ps(a[0]));
        _mm_storer_ps f32 __m128 [f32; 4] p a => _mm_store_ps(p, _mm_set_ps(a[0], a[1], a[2], a[3]));
    }
    "sse2" {
        _mm_store_sd f64 __m128d [f64; 2] p a => ptr::write_unaligned(p, a[0]);
        _mm_storel_pd f64 __m128d [f64; 2] p a => ptr::write_unaligned(p, a[0]);
        _mm_storeh_pd f64 __m128d [f64; 2] p a => ptr::write_unaligned(p, a[1]);
        _mm_store1_pd f64 __m128d [f64; 2] p a => _mm_store_pd(p, _mm_set1_pd(a[0]));
        _mm_store_pd1 f64 __m128d [f64; 2] p a => _mm_store_pd(p, _mm_set1_pd(a[0]));
        _mm_storer_pd f64 __m128d [f64; 2] p a => _mm_store_pd(p, _mm_set_pd(a[0], a[1]));
    }
    "sse4a" {
        _mm_stream_ss f32 __m128 [f32; 4] p a => ptr::write_unaligned(p, a[0]);
        _mm_stream_sd f64 __m128d [f64; 2] p a => ptr::write_unaligned(p, a[0]);
    }
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn _mm_loadh_pd(a: __m128d, mem_addr: *const f64) -> __m128d {
    _mm_setr_pd(_mm_cvtsd_f64(a), ptr::read_unaligned(mem_addr))
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn _mm_loadl_pd(a: __m128d, mem_addr: *const f64) -> __m128d {
    _mm_move_sd(a, _mm_load_sd(mem_addr))
}

#[inline]
#[target_feature(enable = "avx")]
pub unsafe fn _mm256_loadu2_m128(hiaddr: *const f32, loaddr: *const f32) -> __m256 {
    _mm256_set_m128(_mm_loadu_ps(hiaddr), _mm_loadu_ps(loaddr))
}

#[inline]
#[target_feature(enable = "avx")]
pub unsafe fn _mm256_loadu2_m128d(hiaddr: *const f64, loaddr: *const f64) -> __m256d {
    _mm256_set_m128d(_mm_loadu_pd(hiaddr), _mm_loadu_pd(loaddr))
}

#[inline]
#[target_feature(enable = "avx")]
pub unsafe fn _mm256_storeu2_m128(hiaddr: *mut f32, loaddr: *mut f32, a: __m256) {
    let a: [__m128; 2] = mem::transmute(a);
    _mm_storeu_ps(loaddr, a[0]);
    _mm_storeu_ps(hiaddr, a[1]);
}

#[inline]
#[target_feature(enable = "avx")]
pub unsafe fn _mm256_storeu2_m128d(hiaddr: *mut f64, loaddr: *mut f64, a: __m256d) {
    let a: [__m128d; 2] = mem::transmute(a);
    _mm_storeu_pd(loaddr, a[0]);
    _mm_storeu_pd(hiaddr, a[1]);
}

fn half_to_f32(h: u16) -> f32 {
    let sign = ((h & 0x8000) as u32) << 16;
    let exp = ((h >> 10) & 31) as u32;
    let frac = (h & 0x3ff) as u32;
    if exp == 31 {
        // A signaling NaN becomes a quiet one.
        return f32::from_bits(sign | 0x7f80_0000 | (frac << 13) | if frac != 0 { 0x40_0000 } else { 0 });
    }
    if exp == 0 {
        let x = frac as f32 / 16777216.0;
        return if sign != 0 { -x } else { x };
    }
    f32::from_bits(sign | ((exp + 112) << 23) | (frac << 13))
}

fn f32_to_half(x: f32, how: i32) -> u16 {
    let bits = x.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 255) as i32;
    let frac = bits & 0x7f_ffff;
    if exp == 255 {
        return sign | 0x7c00 | if frac != 0 { 0x200 | (frac >> 13) as u16 } else { 0 };
    }
    // The bits below the result, whose lowest bit is worth 2^-24 at least.
    let e = exp - 112;
    let whole = if exp == 0 { frac } else { frac | 0x80_0000 };
    let cut = if e >= 1 { 13 } else if e > -12 { (14 - e) as u32 } else { 26 };
    let kept = whole >> cut;
    let rest = whole & ((1 << cut) - 1);
    let half = 1 << (cut - 1);
    let up = match how & 7 {
        1 => sign != 0 && rest != 0,
        2 => sign == 0 && rest != 0,
        3 => false,
        _ => rest > half || (rest == half && kept & 1 != 0),
    };
    let r = kept + up as u32 + if e >= 1 { ((e - 1) as u32) << 10 } else { 0 };
    if r >= 0x7c00 {
        // Too large: infinity, or the largest value when rounding goes the other way.
        let stays = how & 7 == 3 || (how & 7 == 1 && sign == 0) || (how & 7 == 2 && sign != 0);
        return sign | if stays { 0x7bff } else { 0x7c00 };
    }
    sign | r as u16
}

lists! {
    "f16c" {
        _mm_cvtph_ps(a: __m128i as [u16; 8]) -> __m128 [f32; 4] [half_to_f32(a[0]), half_to_f32(a[1]), half_to_f32(a[2]), half_to_f32(a[3])];
        _mm256_cvtph_ps(a: __m128i as [u16; 8]) -> __m256 [f32; 8] [
            half_to_f32(a[0]), half_to_f32(a[1]), half_to_f32(a[2]), half_to_f32(a[3]),
            half_to_f32(a[4]), half_to_f32(a[5]), half_to_f32(a[6]), half_to_f32(a[7]),
        ];
    }
}

lists_imm! {
    "f16c" {
        1 _mm_cvtps_ph<IMM_ROUNDING>(a: __m128 as [f32; 4]) -> __m128i [u16; 8] [
            f32_to_half(a[0], IMM_ROUNDING), f32_to_half(a[1], IMM_ROUNDING), f32_to_half(a[2], IMM_ROUNDING), f32_to_half(a[3], IMM_ROUNDING), 0, 0, 0, 0,
        ];
        1 _mm256_cvtps_ph<IMM_ROUNDING>(a: __m256 as [f32; 8]) -> __m128i [u16; 8] [
            f32_to_half(a[0], IMM_ROUNDING), f32_to_half(a[1], IMM_ROUNDING), f32_to_half(a[2], IMM_ROUNDING), f32_to_half(a[3], IMM_ROUNDING),
            f32_to_half(a[4], IMM_ROUNDING), f32_to_half(a[5], IMM_ROUNDING), f32_to_half(a[6], IMM_ROUNDING), f32_to_half(a[7], IMM_ROUNDING),
        ];
    }
}

// These need 64-bit registers.
#[cfg(target_arch = "x86_64")]
mod x64 {
    use super::*;

    scalars! {
        "sse" {
            _mm_cvtss_si64 __m128 [f32; 4] -> i64 x => to_i64(round(x as f64, 0));
            _mm_cvttss_si64 __m128 [f32; 4] -> i64 x => to_i64(round(x as f64, 3));
        }
        "sse2" {
            _mm_cvtsd_si64 __m128d [f64; 2] -> i64 x => to_i64(round(x, 0));
            _mm_cvtsd_si64x __m128d [f64; 2] -> i64 x => to_i64(round(x, 0));
            _mm_cvttsd_si64 __m128d [f64; 2] -> i64 x => to_i64(round(x, 3));
            _mm_cvttsd_si64x __m128d [f64; 2] -> i64 x => to_i64(round(x, 3));
        }
    }

    lists! {
        "sse" {
            _mm_cvtsi64_ss(a: __m128 as [f32; 4], b: i64 as i64) -> __m128 [f32; 4] [b as f32, a[1], a[2], a[3]];
        }
        "sse2" {
            _mm_cvtsi64_sd(a: __m128d as [f64; 2], b: i64 as i64) -> __m128d [f64; 2] [b as f64, a[1]];
            _mm_cvtsi64x_sd(a: __m128d as [f64; 2], b: i64 as i64) -> __m128d [f64; 2] [b as f64, a[1]];
        }
    }
}

#[cfg(target_arch = "x86_64")]
pub use x64::*;

/// The numbers of the comparisons of `_mm_cmp_ps` and others.
macro_rules! numbers {
    ($($t:ident { $($name:ident $n:expr;)* })*) => {$($(pub const $name: $t = $n;)*)*};
}

numbers! {
    i32 {
        _CMP_EQ_OQ 0;
        _CMP_LT_OS 1;
        _CMP_LE_OS 2;
        _CMP_UNORD_Q 3;
        _CMP_NEQ_UQ 4;
        _CMP_NLT_US 5;
        _CMP_NLE_US 6;
        _CMP_ORD_Q 7;
        _CMP_EQ_UQ 8;
        _CMP_NGE_US 9;
        _CMP_NGT_US 10;
        _CMP_FALSE_OQ 11;
        _CMP_NEQ_OQ 12;
        _CMP_GE_OS 13;
        _CMP_GT_OS 14;
        _CMP_TRUE_UQ 15;
        _CMP_EQ_OS 16;
        _CMP_LT_OQ 17;
        _CMP_LE_OQ 18;
        _CMP_UNORD_S 19;
        _CMP_NEQ_US 20;
        _CMP_NLT_UQ 21;
        _CMP_NLE_UQ 22;
        _CMP_ORD_S 23;
        _CMP_EQ_US 24;
        _CMP_NGE_UQ 25;
        _CMP_NGT_UQ 26;
        _CMP_FALSE_OS 27;
        _CMP_NEQ_OS 28;
        _CMP_GE_OQ 29;
        _CMP_GT_OQ 30;
        _CMP_TRUE_US 31;
        _MM_FROUND_TO_NEAREST_INT 0;
        _MM_FROUND_TO_NEG_INF 1;
        _MM_FROUND_TO_POS_INF 2;
        _MM_FROUND_TO_ZERO 3;
        _MM_FROUND_CUR_DIRECTION 4;
        _MM_FROUND_RAISE_EXC 0;
        _MM_FROUND_NO_EXC 8;
        _MM_FROUND_NINT 0;
        _MM_FROUND_FLOOR 1;
        _MM_FROUND_CEIL 2;
        _MM_FROUND_TRUNC 3;
        _MM_FROUND_RINT 4;
        _MM_FROUND_NEARBYINT 12;
        _MM_HINT_T0 3;
        _MM_HINT_T1 2;
        _MM_HINT_T2 1;
        _MM_HINT_NTA 0;
        _MM_HINT_ET0 7;
        _MM_HINT_ET1 6;
    }
    u32 {
        _MM_EXCEPT_INVALID 1;
        _MM_EXCEPT_DENORM 2;
        _MM_EXCEPT_DIV_ZERO 4;
        _MM_EXCEPT_OVERFLOW 8;
        _MM_EXCEPT_UNDERFLOW 16;
        _MM_EXCEPT_INEXACT 32;
        _MM_EXCEPT_MASK 63;
        _MM_MASK_INVALID 0x80;
        _MM_MASK_DENORM 0x100;
        _MM_MASK_DIV_ZERO 0x200;
        _MM_MASK_OVERFLOW 0x400;
        _MM_MASK_UNDERFLOW 0x800;
        _MM_MASK_INEXACT 0x1000;
        _MM_MASK_MASK 0x1f80;
        _MM_ROUND_NEAREST 0;
        _MM_ROUND_DOWN 0x2000;
        _MM_ROUND_UP 0x4000;
        _MM_ROUND_TOWARD_ZERO 0x6000;
        _MM_ROUND_MASK 0x6000;
        _MM_FLUSH_ZERO_MASK 0x8000;
        _MM_FLUSH_ZERO_ON 0x8000;
        _MM_FLUSH_ZERO_OFF 0;
    }
}
