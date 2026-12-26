//! Bit operations, encryption, hashes and the state of the processor.
use super::x86_simd::*;
use crate::mem;

/// The operations of BMI1, BMI2, TBM and others on 32 and 64 bits.
macro_rules! bits {
    ($($f:literal { $($name:ident($($a:ident: $t:ty),*) -> $r:ty { $e:expr })* })*) => {$($(
        #[inline]
        #[target_feature(enable = $f)]
        pub fn $name($($a: $t),*) -> $r {
            $e
        }
    )*)*};
}

/// `len` bits of `a` from bit `start` on.
fn extract(a: u64, start: u32, len: u32) -> u64 {
    let (start, len) = (start & 255, len & 255);
    let a = if start < 64 { a >> start } else { 0 };
    if len < 64 { a & ((1 << len) - 1) } else { a }
}

/// The low bits of `a` at the places of the set bits of `mask`.
fn deposit(mut a: u64, mut mask: u64) -> u64 {
    let mut r = 0;
    while mask != 0 {
        let low = mask & mask.wrapping_neg();
        if a & 1 != 0 {
            r |= low;
        }
        a >>= 1;
        mask ^= low;
    }
    r
}

/// The bits of `a` at the places of the set bits of `mask`, side by side.
fn gather_bits(a: u64, mut mask: u64) -> u64 {
    let mut r = 0;
    let mut i = 0;
    while mask != 0 {
        let low = mask & mask.wrapping_neg();
        if a & low != 0 {
            r |= 1 << i;
        }
        i += 1;
        mask ^= low;
    }
    r
}

bits! {
    "lzcnt" {
        _lzcnt_u32(x: u32) -> u32 { x.leading_zeros() }
        _lzcnt_u64(x: u64) -> u64 { x.leading_zeros() as u64 }
    }
    "popcnt" {
        _popcnt32(x: i32) -> i32 { x.count_ones() as i32 }
        _popcnt64(x: i64) -> i32 { x.count_ones() as i32 }
    }
    "bmi1" {
        _bextr_u32(a: u32, start: u32, len: u32) -> u32 { extract(a as u64, start, len) as u32 }
        _bextr2_u32(a: u32, control: u32) -> u32 { extract(a as u64, control, control >> 8) as u32 }
        _bextr_u64(a: u64, start: u32, len: u32) -> u64 { extract(a, start, len) }
        _bextr2_u64(a: u64, control: u64) -> u64 { extract(a, control as u32, (control >> 8) as u32) }
        _andn_u32(a: u32, b: u32) -> u32 { !a & b }
        _andn_u64(a: u64, b: u64) -> u64 { !a & b }
        _blsi_u32(x: u32) -> u32 { x & x.wrapping_neg() }
        _blsi_u64(x: u64) -> u64 { x & x.wrapping_neg() }
        _blsmsk_u32(x: u32) -> u32 { x ^ x.wrapping_sub(1) }
        _blsmsk_u64(x: u64) -> u64 { x ^ x.wrapping_sub(1) }
        _blsr_u32(x: u32) -> u32 { x & x.wrapping_sub(1) }
        _blsr_u64(x: u64) -> u64 { x & x.wrapping_sub(1) }
        _tzcnt_u16(x: u16) -> u16 { x.trailing_zeros() as u16 }
        _tzcnt_u32(x: u32) -> u32 { x.trailing_zeros() }
        _tzcnt_u64(x: u64) -> u64 { x.trailing_zeros() as u64 }
        _mm_tzcnt_32(x: u32) -> i32 { x.trailing_zeros() as i32 }
        _mm_tzcnt_64(x: u64) -> i64 { x.trailing_zeros() as i64 }
    }
    "bmi2" {
        _bzhi_u32(a: u32, index: u32) -> u32 { extract(a as u64, 0, index) as u32 }
        _bzhi_u64(a: u64, index: u32) -> u64 { extract(a, 0, index) }
        _pdep_u32(a: u32, mask: u32) -> u32 { deposit(a as u64, mask as u64) as u32 }
        _pdep_u64(a: u64, mask: u64) -> u64 { deposit(a, mask) }
        _pext_u32(a: u32, mask: u32) -> u32 { gather_bits(a as u64, mask as u64) as u32 }
        _pext_u64(a: u64, mask: u64) -> u64 { gather_bits(a, mask) }
        _mulx_u32(a: u32, b: u32, hi: &mut u32) -> u32 {{
            let r = a as u64 * b as u64;
            *hi = (r >> 32) as u32;
            r as u32
        }}
        _mulx_u64(a: u64, b: u64, hi: &mut u64) -> u64 {{
            let r = a as u128 * b as u128;
            *hi = (r >> 64) as u64;
            r as u64
        }}
    }
    "adx" {
        _addcarryx_u32(c_in: u8, a: u32, b: u32, out: &mut u32) -> u8 { _addcarry_u32(c_in, a, b, out) }
        _addcarryx_u64(c_in: u8, a: u64, b: u64, out: &mut u64) -> u8 { _addcarry_u64(c_in, a, b, out) }
    }
    "tbm" {
        _blcfill_u32(x: u32) -> u32 { x & x.wrapping_add(1) }
        _blcfill_u64(x: u64) -> u64 { x & x.wrapping_add(1) }
        _blci_u32(x: u32) -> u32 { x | !x.wrapping_add(1) }
        _blci_u64(x: u64) -> u64 { x | !x.wrapping_add(1) }
        _blcic_u32(x: u32) -> u32 { !x & x.wrapping_add(1) }
        _blcic_u64(x: u64) -> u64 { !x & x.wrapping_add(1) }
        _blcmsk_u32(x: u32) -> u32 { x ^ x.wrapping_add(1) }
        _blcmsk_u64(x: u64) -> u64 { x ^ x.wrapping_add(1) }
        _blcs_u32(x: u32) -> u32 { x | x.wrapping_add(1) }
        _blcs_u64(x: u64) -> u64 { x | x.wrapping_add(1) }
        _blsfill_u32(x: u32) -> u32 { x | x.wrapping_sub(1) }
        _blsfill_u64(x: u64) -> u64 { x | x.wrapping_sub(1) }
        _blsic_u32(x: u32) -> u32 { !x | x.wrapping_sub(1) }
        _blsic_u64(x: u64) -> u64 { !x | x.wrapping_sub(1) }
        _t1mskc_u32(x: u32) -> u32 { !x | x.wrapping_add(1) }
        _t1mskc_u64(x: u64) -> u64 { !x | x.wrapping_add(1) }
        _tzmsk_u32(x: u32) -> u32 { !x & x.wrapping_sub(1) }
        _tzmsk_u64(x: u64) -> u64 { !x & x.wrapping_sub(1) }
    }
}

#[inline]
#[target_feature(enable = "tbm")]
#[rustc_legacy_const_generics(1)]
pub fn _bextri_u32<const CONTROL: u32>(a: u32) -> u32 {
    extract(a as u64, CONTROL, CONTROL >> 8) as u32
}

#[inline]
#[target_feature(enable = "tbm")]
#[rustc_legacy_const_generics(1)]
pub fn _bextri_u64<const CONTROL: u64>(a: u64) -> u64 {
    extract(a, CONTROL as u32, (CONTROL >> 8) as u32)
}

#[inline]
pub fn _bswap(x: i32) -> i32 {
    x.swap_bytes()
}

#[inline]
pub fn _bswap64(x: i64) -> i64 {
    x.swap_bytes()
}

/// Tests of a bit in memory, which also set, clear or change it.
macro_rules! bit_tests {
    ($($t:ident $mask:literal $shift:literal: $test:ident $set:ident $reset:ident $flip:ident;)*) => {$(
        #[inline]
        pub unsafe fn $test(p: *const $t, b: $t) -> u8 {
            ((*p.offset((b >> $shift) as isize) >> (b & $mask)) & 1) as u8
        }

        #[inline]
        pub unsafe fn $set(p: *mut $t, b: $t) -> u8 {
            let was = $test(p, b);
            *p.offset((b >> $shift) as isize) |= 1 << (b & $mask);
            was
        }

        #[inline]
        pub unsafe fn $reset(p: *mut $t, b: $t) -> u8 {
            let was = $test(p, b);
            *p.offset((b >> $shift) as isize) &= !(1 << (b & $mask));
            was
        }

        #[inline]
        pub unsafe fn $flip(p: *mut $t, b: $t) -> u8 {
            let was = $test(p, b);
            *p.offset((b >> $shift) as isize) ^= 1 << (b & $mask);
            was
        }
    )*};
}

bit_tests! {
    i32 31 5: _bittest _bittestandset _bittestandreset _bittestandcomplement;
    i64 63 6: _bittest64 _bittestandset64 _bittestandreset64 _bittestandcomplement64;
}

/// Instructions whose first operand is also the result.
macro_rules! vectors {
    ($($f:literal { $($name:ident $op:literal;)* })*) => {$($(
        #[inline]
        #[target_feature(enable = $f)]
        pub fn $name(a: __m128i, b: __m128i) -> __m128i {
            unsafe {
                let mut r = a;
                asm!($op, r = inout(xmm_reg) r, b = in(xmm_reg) b, options(pure, nomem, nostack, preserves_flags));
                r
            }
        }
    )*)*};
}

vectors! {
    "aes" {
        _mm_aesenc_si128 "aesenc {r}, {b}";
        _mm_aesenclast_si128 "aesenclast {r}, {b}";
        _mm_aesdec_si128 "aesdec {r}, {b}";
        _mm_aesdeclast_si128 "aesdeclast {r}, {b}";
    }
    "sha" {
        _mm_sha1msg1_epu32 "sha1msg1 {r}, {b}";
        _mm_sha1msg2_epu32 "sha1msg2 {r}, {b}";
        _mm_sha1nexte_epu32 "sha1nexte {r}, {b}";
        _mm_sha256msg1_epu32 "sha256msg1 {r}, {b}";
        _mm_sha256msg2_epu32 "sha256msg2 {r}, {b}";
    }
}

halves! {
    "vaes" {
        _mm256_aesenc_epi128(a: __m256i as __m128i, b: __m256i as __m128i) -> __m256i _mm_aesenc_si128;
        _mm256_aesenclast_epi128(a: __m256i as __m128i, b: __m256i as __m128i) -> __m256i _mm_aesenclast_si128;
        _mm256_aesdec_epi128(a: __m256i as __m128i, b: __m256i as __m128i) -> __m256i _mm_aesdec_si128;
        _mm256_aesdeclast_epi128(a: __m256i as __m128i, b: __m256i as __m128i) -> __m256i _mm_aesdeclast_si128;
    }
    "gfni,avx" {
        _mm256_gf2p8mul_epi8(a: __m256i as __m128i, b: __m256i as __m128i) -> __m256i _mm_gf2p8mul_epi8;
    }
}

/// The product of two polynomials over the bits, modulo `x^8 + x^4 + x^3 + x + 1`.
fn byte_product(mut x: u8, mut y: u8) -> u8 {
    let mut r = 0;
    while y != 0 {
        if y & 1 != 0 {
            r ^= x;
        }
        x = (x << 1) ^ if x & 0x80 != 0 { 0x1b } else { 0 };
        y >>= 1;
    }
    r
}

/// The byte `x` times the bit matrix `m`, with `b` added.
fn affine(x: u8, m: u64, b: i32) -> u8 {
    let mut r = b as u8;
    let mut i = 0;
    while i < 8 {
        r ^= (((m >> (56 - 8 * i)) as u8 & x).count_ones() as u8 & 1) << i;
        i += 1;
    }
    r
}

lists! {
    "gfni" {
        _mm_gf2p8mul_epi8(a: __m128i as [u8; 16], b: __m128i as [u8; 16]) -> __m128i [u8; 16] {
            let mut r = a;
            let mut i = 0;
            while i < 16 {
                r[i] = byte_product(a[i], b[i]);
                i += 1;
            }
            r
        };
    }
}

lists_imm! {
    "gfni" {
        2 _mm_gf2p8affine_epi64_epi8<B>(x: __m128i as [u8; 16], a: __m128i as [u64; 2]) -> __m128i [u8; 16] {
            let mut r = x;
            let mut i = 0;
            while i < 16 {
                r[i] = affine(x[i], a[i / 8], B);
                i += 1;
            }
            r
        };
        2 _mm_gf2p8affineinv_epi64_epi8<B>(x: __m128i as [u8; 16], a: __m128i as [u64; 2]) -> __m128i [u8; 16] {
            let mut r = x;
            let mut i = 0;
            while i < 16 {
                // The inverse is the power 254.
                let mut inverse = 1;
                let mut k = 0;
                while k < 254 {
                    inverse = byte_product(inverse, x[i]);
                    k += 1;
                }
                r[i] = affine(inverse, a[i / 8], B);
                i += 1;
            }
            r
        };
    }
}

/// The same with an immediate.
macro_rules! vectors_imm {
    ($($f:literal { $($name:ident <$k:ident> $op:literal;)* })*) => {$($(
        #[inline]
        #[target_feature(enable = $f)]
        #[rustc_legacy_const_generics(2)]
        pub fn $name<const $k: i32>(a: __m128i, b: __m128i) -> __m128i {
            unsafe {
                let mut r = a;
                asm!($op, r = inout(xmm_reg) r, b = in(xmm_reg) b, k = const $k & 255, options(pure, nomem, nostack, preserves_flags));
                r
            }
        }
    )*)*};
}

vectors_imm! {
    "sha" {
        _mm_sha1rnds4_epu32<FUNC> "sha1rnds4 {r}, {b}, {k}";
    }
}

halves_imm! {
    "gfni,avx" {
        2 _mm256_gf2p8affine_epi64_epi8(a: __m256i as __m128i, b: __m256i as __m128i) -> __m256i _mm_gf2p8affine_epi64_epi8;
        2 _mm256_gf2p8affineinv_epi64_epi8(a: __m256i as __m128i, b: __m256i as __m128i) -> __m256i _mm_gf2p8affineinv_epi64_epi8;
    }
}

#[inline]
#[target_feature(enable = "aes")]
pub fn _mm_aesimc_si128(a: __m128i) -> __m128i {
    unsafe {
        let mut r = a;
        asm!("aesimc {r}, {r}", r = inout(xmm_reg) r, options(pure, nomem, nostack, preserves_flags));
        r
    }
}

#[inline]
#[target_feature(enable = "aes")]
#[rustc_legacy_const_generics(1)]
pub fn _mm_aeskeygenassist_si128<const IMM8: i32>(a: __m128i) -> __m128i {
    unsafe {
        let mut r = a;
        asm!("aeskeygenassist {r}, {r}, {k}", r = inout(xmm_reg) r, k = const IMM8 & 255, options(pure, nomem, nostack, preserves_flags));
        r
    }
}

#[inline]
#[target_feature(enable = "sha")]
pub fn _mm_sha256rnds2_epu32(a: __m128i, b: __m128i, k: __m128i) -> __m128i {
    unsafe {
        let mut r = a;
        asm!("sha256rnds2 {r}, {b}", r = inout(xmm_reg) r, b = in(xmm_reg) b, in("xmm0") k, options(pure, nomem, nostack, preserves_flags));
        r
    }
}

/// Steps of CRC32C.
macro_rules! checksums {
    ($($name:ident $c:ident $v:ident $op:literal;)*) => {$(
        #[inline]
        #[target_feature(enable = "sse4.2")]
        pub fn $name(crc: $c, v: $v) -> $c {
            unsafe {
                let mut r = crc as u64;
                asm!($op, r = inout(reg) r, v = in(reg) v as u64, options(pure, nomem, nostack, preserves_flags));
                r as $c
            }
        }
    )*};
}

checksums! {
    _mm_crc32_u8 u32 u8 "crc32 {r:e}, {v:l}";
    _mm_crc32_u16 u32 u16 "crc32 {r:e}, {v:x}";
    _mm_crc32_u32 u32 u32 "crc32 {r:e}, {v:e}";
    _mm_crc32_u64 u64 u64 "crc32 {r}, {v}";
}

/// Random numbers. The result is 1 if there was one.
macro_rules! randoms {
    ($($f:literal { $($name:ident $t:ident $op:literal;)* })*) => {$($(
        #[inline]
        #[target_feature(enable = $f)]
        pub fn $name(val: &mut $t) -> i32 {
            unsafe {
                let mut r: u64;
                let ok: u64;
                asm!($op, "setc {ok:l}", "movzx {ok:e}, {ok:l}", r = out(reg) r, ok = out(reg) ok, options(nomem, nostack));
                *val = r as $t;
                ok as i32
            }
        }
    )*)*};
}

randoms! {
    "rdrand" {
        _rdrand16_step u16 "rdrand {r:x}";
        _rdrand32_step u32 "rdrand {r:e}";
        _rdrand64_step u64 "rdrand {r}";
    }
    "rdseed" {
        _rdseed16_step u16 "rdseed {r:x}";
        _rdseed32_step u32 "rdseed {r:e}";
        _rdseed64_step u64 "rdseed {r}";
    }
}

/// What `cpuid` returns.
#[derive(Copy, Clone, Debug, Eq, Ord, PartialEq, PartialOrd, Hash)]
#[allow(non_camel_case_types)]
pub struct CpuidResult {
    pub eax: u32,
    pub ebx: u32,
    pub ecx: u32,
    pub edx: u32,
}

pub fn __cpuid_count(leaf: u32, sub_leaf: u32) -> CpuidResult {
    let eax;
    let ebx: u64;
    let ecx;
    let edx;
    unsafe {
        asm!(
            "mov {b}, rbx",
            "cpuid",
            "xchg {b}, rbx",
            b = out(reg) ebx,
            inout("eax") leaf => eax,
            inout("ecx") sub_leaf => ecx,
            out("edx") edx,
            options(nostack, preserves_flags),
        );
    }
    CpuidResult { eax, ebx: ebx as u32, ecx, edx }
}

pub fn __cpuid(leaf: u32) -> CpuidResult {
    __cpuid_count(leaf, 0)
}

pub fn __get_cpuid_max(leaf: u32) -> (u32, u32) {
    let r = __cpuid(leaf);
    (r.eax, r.ebx)
}

#[inline]
pub unsafe fn _rdtsc() -> u64 {
    let (lo, hi): (u32, u32);
    asm!("rdtsc", out("eax") lo, out("edx") hi, options(nomem, nostack));
    (hi as u64) << 32 | lo as u64
}

#[inline]
pub unsafe fn __rdtscp(aux: *mut u32) -> u64 {
    let (lo, hi, id): (u32, u32, u32);
    asm!("rdtscp", out("eax") lo, out("edx") hi, out("ecx") id, options(nomem, nostack));
    *aux = id;
    (hi as u64) << 32 | lo as u64
}

/// The control and status register of SSE.
#[inline]
#[target_feature(enable = "sse")]
pub unsafe fn _mm_getcsr() -> u32 {
    let mut r = 0u32;
    asm!("stmxcsr [{}]", in(reg) &mut r, options(nostack, preserves_flags));
    r
}

#[inline]
#[target_feature(enable = "sse")]
pub unsafe fn _mm_setcsr(val: u32) {
    asm!("ldmxcsr [{}]", in(reg) &val, options(nostack, preserves_flags));
}

/// Parts of that register.
macro_rules! control {
    ($($get:ident $set:ident $mask:ident;)*) => {$(
        #[inline]
        #[target_feature(enable = "sse")]
        pub unsafe fn $get() -> u32 {
            _mm_getcsr() & $mask
        }

        #[inline]
        #[target_feature(enable = "sse")]
        pub unsafe fn $set(x: u32) {
            _mm_setcsr((_mm_getcsr() & !$mask) | x)
        }
    )*};
}

use super::x86_float::{_MM_EXCEPT_MASK, _MM_FLUSH_ZERO_MASK, _MM_MASK_MASK, _MM_ROUND_MASK};

control! {
    _MM_GET_EXCEPTION_MASK _MM_SET_EXCEPTION_MASK _MM_MASK_MASK;
    _MM_GET_EXCEPTION_STATE _MM_SET_EXCEPTION_STATE _MM_EXCEPT_MASK;
    _MM_GET_FLUSH_ZERO_MODE _MM_SET_FLUSH_ZERO_MODE _MM_FLUSH_ZERO_MASK;
    _MM_GET_ROUNDING_MODE _MM_SET_ROUNDING_MODE _MM_ROUND_MASK;
}

/// Brings the line of the cache at `p` closer. It changes no results, so nothing happens here.
#[inline]
#[target_feature(enable = "sse")]
#[rustc_legacy_const_generics(1)]
pub fn _mm_prefetch<const STRATEGY: i32>(p: *const i8) {
    let _ = p;
}

#[inline]
#[target_feature(enable = "sse2")]
pub unsafe fn _mm_clflush(p: *const u8) {
    asm!("clflush [{}]", in(reg) p, options(nostack, preserves_flags));
}

#[inline]
pub unsafe fn __readeflags() -> u64 {
    let r;
    asm!("pushfq", "pop {}", out(reg) r, options(nomem, preserves_flags));
    r
}

#[inline]
pub unsafe fn __writeeflags(eflags: u64) {
    asm!("push {}", "popfq", in(reg) eflags, options(nomem));
}

/// Saves and restores of the state of the registers, some with a mask of its parts.
macro_rules! states {
    ($($f:literal { $($name:ident $p:ty, $op:literal;)* } { $($masked:ident $q:ty, $mop:literal;)* })*) => {$(
        $(
            #[inline]
            #[target_feature(enable = $f)]
            pub unsafe fn $name(mem_addr: $p) {
                asm!($op, in(reg) mem_addr, options(nostack));
            }
        )*
        $(
            #[inline]
            #[target_feature(enable = $f)]
            pub unsafe fn $masked(mem_addr: $q, mask: u64) {
                asm!($mop, in(reg) mem_addr, in("eax") mask as u32, in("edx") (mask >> 32) as u32, options(nostack));
            }
        )*
    )*};
}

states! {
    "fxsr" {
        _fxsave *mut u8, "fxsave [{}]";
        _fxrstor *const u8, "fxrstor [{}]";
        _fxsave64 *mut u8, "fxsave64 [{}]";
        _fxrstor64 *const u8, "fxrstor64 [{}]";
    } {}
    "xsave" {} {
        _xsave *mut u8, "xsave [{}]";
        _xrstor *const u8, "xrstor [{}]";
        _xsave64 *mut u8, "xsave64 [{}]";
        _xrstor64 *const u8, "xrstor64 [{}]";
    }
    "xsave,xsaveopt" {} {
        _xsaveopt *mut u8, "xsaveopt [{}]";
        _xsaveopt64 *mut u8, "xsaveopt64 [{}]";
    }
}

pub const _XCR_XFEATURE_ENABLED_MASK: u32 = 0;

#[inline]
#[target_feature(enable = "xsave")]
pub unsafe fn _xgetbv(xcr_no: u32) -> u64 {
    let (lo, hi): (u32, u32);
    asm!("xgetbv", in("ecx") xcr_no, out("eax") lo, out("edx") hi, options(nomem, nostack, preserves_flags));
    (hi as u64) << 32 | lo as u64
}

/// Stores `new` at `dst` if `old` is there, and returns what was there.
#[inline]
#[target_feature(enable = "cmpxchg16b")]
pub unsafe fn cmpxchg16b(
    dst: *mut u128,
    old: u128,
    new: u128,
    _success: crate::sync::atomic::Ordering,
    _failure: crate::sync::atomic::Ordering,
) -> u128 {
    let (lo, hi): (u64, u64);
    asm!(
        "xchg {b}, rbx",
        "lock cmpxchg16b [rdi]",
        "mov rbx, {b}",
        b = inout(reg) new as u64 => _,
        in("rdi") dst,
        in("rcx") (new >> 64) as u64,
        inout("rax") old as u64 => lo,
        inout("rdx") (old >> 64) as u64 => hi,
        options(nostack),
    );
    (hi as u128) << 64 | lo as u128
}
