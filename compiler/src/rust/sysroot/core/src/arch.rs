//! Architecture-specific intrinsics and SIMD/target stubs (`core::arch`).

// The vector operations are written lane by lane: the code generator joins the lanes again.
#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
mod x86_simd {
    use crate::clone::Clone;
    use crate::fmt;
    use crate::marker::Copy;
    use crate::mem;
    use crate::ptr;

    macro_rules! vectors {
        ($($name:ident $align:literal $lane:ident $n:literal;)*) => {$(
            #[allow(non_camel_case_types)]
            #[repr(C, align($align))]
            pub struct $name([$lane; $n]);

            impl Clone for $name {
                #[inline]
                fn clone(&self) -> Self {
                    *self
                }
            }

            impl Copy for $name {}

            impl fmt::Debug for $name {
                fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                    let mut t = f.debug_tuple(stringify!($name));
                    let mut i = 0;
                    while i < $n {
                        t.field(&self.0[i]);
                        i += 1;
                    }
                    t.finish()
                }
            }
        )*};
    }

    vectors! {
        __m128i 16 i64 2;
        __m128 16 f32 4;
        __m128d 16 f64 2;
        __m128bh 16 u16 8;
        __m256i 32 i64 4;
        __m256 32 f32 8;
        __m256d 32 f64 4;
        __m256bh 32 u16 16;
        __m512i 64 i64 8;
        __m512 64 f32 16;
        __m512d 64 f64 8;
        __m512bh 64 u16 32;
    }

    pub type __mmask8 = u8;
    pub type __mmask16 = u16;
    pub type __mmask32 = u32;
    pub type __mmask64 = u64;

    /// Operations on each pair of lanes.
    macro_rules! pairs {
        ($($name:ident $f:literal $v:ident [$lane:ident; $n:literal] $x:ident $y:ident => $e:expr;)*) => {$(
            #[inline]
            #[target_feature(enable = $f)]
            pub fn $name(a: $v, b: $v) -> $v {
                unsafe {
                    let a: [$lane; $n] = mem::transmute(a);
                    let b: [$lane; $n] = mem::transmute(b);
                    let mut r: [$lane; $n] = [0; $n];
                    let mut i = 0;
                    while i < $n {
                        let $x = a[i];
                        let $y = b[i];
                        r[i] = $e;
                        i += 1;
                    }
                    mem::transmute(r)
                }
            }
        )*};
    }

    /// Operations on each lane.
    macro_rules! lanes {
        ($($name:ident $f:literal $v:ident [$lane:ident; $n:literal] $x:ident => $e:expr;)*) => {$(
            #[inline]
            #[target_feature(enable = $f)]
            pub fn $name(a: $v) -> $v {
                unsafe {
                    let mut r: [$lane; $n] = mem::transmute(a);
                    let mut i = 0;
                    while i < $n {
                        let $x = r[i];
                        r[i] = $e;
                        i += 1;
                    }
                    mem::transmute(r)
                }
            }
        )*};
    }

    /// Shifts of each lane by an immediate.
    macro_rules! shifts {
        ($($name:ident $f:literal $v:ident [$lane:ident; $n:literal] $x:ident $k:ident => $e:expr;)*) => {$(
            #[inline]
            #[target_feature(enable = $f)]
            #[rustc_legacy_const_generics(1)]
            pub fn $name<const IMM8: i32>(a: $v) -> $v {
                unsafe {
                    let mut r: [$lane; $n] = mem::transmute(a);
                    let $k = IMM8 as u8 as u32;
                    let mut i = 0;
                    while i < $n {
                        let $x = r[i];
                        r[i] = $e;
                        i += 1;
                    }
                    mem::transmute(r)
                }
            }
        )*};
    }

    /// One value in every lane.
    macro_rules! splats {
        ($($name:ident $f:literal $v:ident [$lane:ident; $n:literal];)*) => {$(
            #[inline]
            #[target_feature(enable = $f)]
            pub fn $name(a: $lane) -> $v {
                unsafe {
                    mem::transmute([a; $n])
                }
            }
        )*};
    }

    macro_rules! zeros {
        ($($name:ident $f:literal $v:ident;)*) => {$(
            #[inline]
            #[target_feature(enable = $f)]
            pub fn $name() -> $v {
                unsafe {
                    mem::zeroed()
                }
            }
        )*};
    }

    /// Loads and stores, aligned or not.
    macro_rules! memory {
        ($($load:ident $f:literal $loadu:ident $store:ident $storeu:ident $v:ident $p:ty;)*) => {$(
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
        )*};
    }

    /// The highest bit of every lane.
    macro_rules! movemasks {
        ($($name:ident $f:literal $v:ident [$lane:ident; $n:literal];)*) => {$(
            #[inline]
            #[target_feature(enable = $f)]
            pub fn $name(a: $v) -> i32 {
                unsafe {
                    let a: [$lane; $n] = mem::transmute(a);
                    let mut mask = 0u32;
                    let mut i = 0;
                    while i < $n {
                        if a[i] < 0 {
                            mask |= 1 << i;
                        }
                        i += 1;
                    }
                    mask as i32
                }
            }
        )*};
    }

    /// Operations of 256 and 512 bits that work on each 128-bit part.
    macro_rules! parts {
        ($($name:ident $f:literal $v:ident $n:literal $part:ident ($($a:ident),*);)*) => {$(
            #[inline]
            #[target_feature(enable = $f)]
            pub fn $name($($a: $v),*) -> $v {
                unsafe {
                    $(let $a: [__m128i; $n] = mem::transmute($a);)*
                    let mut r = [_mm_setzero_si128(); $n];
                    let mut i = 0;
                    while i < $n {
                        r[i] = $part($($a[i]),*);
                        i += 1;
                    }
                    mem::transmute(r)
                }
            }
        )*};
    }

    macro_rules! parts_imm {
        ($($name:ident $f:literal $v:ident $n:literal $part:ident ($($a:ident),*) $at:literal;)*) => {$(
            #[inline]
            #[target_feature(enable = $f)]
            #[rustc_legacy_const_generics($at)]
            pub fn $name<const IMM8: i32>($($a: $v),*) -> $v {
                unsafe {
                    $(let $a: [__m128i; $n] = mem::transmute($a);)*
                    let mut r = [_mm_setzero_si128(); $n];
                    let mut i = 0;
                    while i < $n {
                        r[i] = $part::<IMM8>($($a[i]),*);
                        i += 1;
                    }
                    mem::transmute(r)
                }
            }
        )*};
    }

    /// Conversions that keep the bits: the low part, or the value with other high bits unset.
    macro_rules! casts {
        ($($name:ident $f:literal $from:ident => $to:ident;)*) => {$(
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
        )*};
    }

    pairs! {
        _mm_add_epi8 "sse2" __m128i [i8; 16] x y => x.wrapping_add(y);
        _mm_sub_epi8 "sse2" __m128i [i8; 16] x y => x.wrapping_sub(y);
        _mm_add_epi16 "sse2" __m128i [i16; 8] x y => x.wrapping_add(y);
        _mm_sub_epi16 "sse2" __m128i [i16; 8] x y => x.wrapping_sub(y);
        _mm_add_epi32 "sse2" __m128i [i32; 4] x y => x.wrapping_add(y);
        _mm_sub_epi32 "sse2" __m128i [i32; 4] x y => x.wrapping_sub(y);
        _mm_add_epi64 "sse2" __m128i [i64; 2] x y => x.wrapping_add(y);
        _mm_sub_epi64 "sse2" __m128i [i64; 2] x y => x.wrapping_sub(y);
        _mm_adds_epi8 "sse2" __m128i [i8; 16] x y => x.saturating_add(y);
        _mm_adds_epu8 "sse2" __m128i [u8; 16] x y => x.saturating_add(y);
        _mm_subs_epi8 "sse2" __m128i [i8; 16] x y => x.saturating_sub(y);
        _mm_subs_epu8 "sse2" __m128i [u8; 16] x y => x.saturating_sub(y);
        _mm_avg_epu8 "sse2" __m128i [u8; 16] x y => ((x as u32 + y as u32 + 1) >> 1) as u8;
        _mm_adds_epi16 "sse2" __m128i [i16; 8] x y => x.saturating_add(y);
        _mm_adds_epu16 "sse2" __m128i [u16; 8] x y => x.saturating_add(y);
        _mm_subs_epi16 "sse2" __m128i [i16; 8] x y => x.saturating_sub(y);
        _mm_subs_epu16 "sse2" __m128i [u16; 8] x y => x.saturating_sub(y);
        _mm_avg_epu16 "sse2" __m128i [u16; 8] x y => ((x as u32 + y as u32 + 1) >> 1) as u16;
        _mm_min_epi8 "sse4.1" __m128i [i8; 16] x y => if x < y { x } else { y };
        _mm_max_epi8 "sse4.1" __m128i [i8; 16] x y => if x > y { x } else { y };
        _mm_min_epu8 "sse2" __m128i [u8; 16] x y => if x < y { x } else { y };
        _mm_max_epu8 "sse2" __m128i [u8; 16] x y => if x > y { x } else { y };
        _mm_min_epi16 "sse2" __m128i [i16; 8] x y => if x < y { x } else { y };
        _mm_max_epi16 "sse2" __m128i [i16; 8] x y => if x > y { x } else { y };
        _mm_min_epu16 "sse4.1" __m128i [u16; 8] x y => if x < y { x } else { y };
        _mm_max_epu16 "sse4.1" __m128i [u16; 8] x y => if x > y { x } else { y };
        _mm_min_epi32 "sse4.1" __m128i [i32; 4] x y => if x < y { x } else { y };
        _mm_max_epi32 "sse4.1" __m128i [i32; 4] x y => if x > y { x } else { y };
        _mm_min_epu32 "sse4.1" __m128i [u32; 4] x y => if x < y { x } else { y };
        _mm_max_epu32 "sse4.1" __m128i [u32; 4] x y => if x > y { x } else { y };
        _mm_mullo_epi16 "sse2" __m128i [i16; 8] x y => x.wrapping_mul(y);
        _mm_mullo_epi32 "sse4.1" __m128i [i32; 4] x y => x.wrapping_mul(y);
        _mm_mulhi_epi16 "sse2" __m128i [i16; 8] x y => ((x as i32 * y as i32) >> 16) as i16;
        _mm_mulhi_epu16 "sse2" __m128i [u16; 8] x y => ((x as u32 * y as u32) >> 16) as u16;
        _mm_mul_epu32 "sse2" __m128i [u64; 2] x y => (x & 0xffff_ffff) * (y & 0xffff_ffff);
        _mm_mul_epi32 "sse4.1" __m128i [i64; 2] x y => (x as i32 as i64) * (y as i32 as i64);
        _mm_cmpeq_epi8 "sse2" __m128i [i8; 16] x y => if x == y { -1 } else { 0 };
        _mm_cmpgt_epi8 "sse2" __m128i [i8; 16] x y => if x > y { -1 } else { 0 };
        _mm_cmplt_epi8 "sse2" __m128i [i8; 16] x y => if x < y { -1 } else { 0 };
        _mm_cmpeq_epi16 "sse2" __m128i [i16; 8] x y => if x == y { -1 } else { 0 };
        _mm_cmpgt_epi16 "sse2" __m128i [i16; 8] x y => if x > y { -1 } else { 0 };
        _mm_cmplt_epi16 "sse2" __m128i [i16; 8] x y => if x < y { -1 } else { 0 };
        _mm_cmpeq_epi32 "sse2" __m128i [i32; 4] x y => if x == y { -1 } else { 0 };
        _mm_cmpgt_epi32 "sse2" __m128i [i32; 4] x y => if x > y { -1 } else { 0 };
        _mm_cmplt_epi32 "sse2" __m128i [i32; 4] x y => if x < y { -1 } else { 0 };
        _mm_cmpeq_epi64 "sse4.1" __m128i [i64; 2] x y => if x == y { -1 } else { 0 };
        _mm_cmpgt_epi64 "sse4.2" __m128i [i64; 2] x y => if x > y { -1 } else { 0 };
        _mm_and_si128 "sse2" __m128i [u64; 2] x y => x & y;
        _mm_or_si128 "sse2" __m128i [u64; 2] x y => x | y;
        _mm_xor_si128 "sse2" __m128i [u64; 2] x y => x ^ y;
        _mm_andnot_si128 "sse2" __m128i [u64; 2] x y => !x & y;
        _mm256_add_epi8 "avx2" __m256i [i8; 32] x y => x.wrapping_add(y);
        _mm256_sub_epi8 "avx2" __m256i [i8; 32] x y => x.wrapping_sub(y);
        _mm256_add_epi16 "avx2" __m256i [i16; 16] x y => x.wrapping_add(y);
        _mm256_sub_epi16 "avx2" __m256i [i16; 16] x y => x.wrapping_sub(y);
        _mm256_add_epi32 "avx2" __m256i [i32; 8] x y => x.wrapping_add(y);
        _mm256_sub_epi32 "avx2" __m256i [i32; 8] x y => x.wrapping_sub(y);
        _mm256_add_epi64 "avx2" __m256i [i64; 4] x y => x.wrapping_add(y);
        _mm256_sub_epi64 "avx2" __m256i [i64; 4] x y => x.wrapping_sub(y);
        _mm256_adds_epi8 "avx2" __m256i [i8; 32] x y => x.saturating_add(y);
        _mm256_adds_epu8 "avx2" __m256i [u8; 32] x y => x.saturating_add(y);
        _mm256_subs_epi8 "avx2" __m256i [i8; 32] x y => x.saturating_sub(y);
        _mm256_subs_epu8 "avx2" __m256i [u8; 32] x y => x.saturating_sub(y);
        _mm256_avg_epu8 "avx2" __m256i [u8; 32] x y => ((x as u32 + y as u32 + 1) >> 1) as u8;
        _mm256_adds_epi16 "avx2" __m256i [i16; 16] x y => x.saturating_add(y);
        _mm256_adds_epu16 "avx2" __m256i [u16; 16] x y => x.saturating_add(y);
        _mm256_subs_epi16 "avx2" __m256i [i16; 16] x y => x.saturating_sub(y);
        _mm256_subs_epu16 "avx2" __m256i [u16; 16] x y => x.saturating_sub(y);
        _mm256_avg_epu16 "avx2" __m256i [u16; 16] x y => ((x as u32 + y as u32 + 1) >> 1) as u16;
        _mm256_min_epi8 "avx2" __m256i [i8; 32] x y => if x < y { x } else { y };
        _mm256_max_epi8 "avx2" __m256i [i8; 32] x y => if x > y { x } else { y };
        _mm256_min_epu8 "avx2" __m256i [u8; 32] x y => if x < y { x } else { y };
        _mm256_max_epu8 "avx2" __m256i [u8; 32] x y => if x > y { x } else { y };
        _mm256_min_epi16 "avx2" __m256i [i16; 16] x y => if x < y { x } else { y };
        _mm256_max_epi16 "avx2" __m256i [i16; 16] x y => if x > y { x } else { y };
        _mm256_min_epu16 "avx2" __m256i [u16; 16] x y => if x < y { x } else { y };
        _mm256_max_epu16 "avx2" __m256i [u16; 16] x y => if x > y { x } else { y };
        _mm256_min_epi32 "avx2" __m256i [i32; 8] x y => if x < y { x } else { y };
        _mm256_max_epi32 "avx2" __m256i [i32; 8] x y => if x > y { x } else { y };
        _mm256_min_epu32 "avx2" __m256i [u32; 8] x y => if x < y { x } else { y };
        _mm256_max_epu32 "avx2" __m256i [u32; 8] x y => if x > y { x } else { y };
        _mm256_mullo_epi16 "avx2" __m256i [i16; 16] x y => x.wrapping_mul(y);
        _mm256_mullo_epi32 "avx2" __m256i [i32; 8] x y => x.wrapping_mul(y);
        _mm256_mulhi_epi16 "avx2" __m256i [i16; 16] x y => ((x as i32 * y as i32) >> 16) as i16;
        _mm256_mulhi_epu16 "avx2" __m256i [u16; 16] x y => ((x as u32 * y as u32) >> 16) as u16;
        _mm256_mul_epu32 "avx2" __m256i [u64; 4] x y => (x & 0xffff_ffff) * (y & 0xffff_ffff);
        _mm256_mul_epi32 "avx2" __m256i [i64; 4] x y => (x as i32 as i64) * (y as i32 as i64);
        _mm256_cmpeq_epi8 "avx2" __m256i [i8; 32] x y => if x == y { -1 } else { 0 };
        _mm256_cmpgt_epi8 "avx2" __m256i [i8; 32] x y => if x > y { -1 } else { 0 };
        _mm256_cmpeq_epi16 "avx2" __m256i [i16; 16] x y => if x == y { -1 } else { 0 };
        _mm256_cmpgt_epi16 "avx2" __m256i [i16; 16] x y => if x > y { -1 } else { 0 };
        _mm256_cmpeq_epi32 "avx2" __m256i [i32; 8] x y => if x == y { -1 } else { 0 };
        _mm256_cmpgt_epi32 "avx2" __m256i [i32; 8] x y => if x > y { -1 } else { 0 };
        _mm256_cmpeq_epi64 "avx2" __m256i [i64; 4] x y => if x == y { -1 } else { 0 };
        _mm256_cmpgt_epi64 "avx2" __m256i [i64; 4] x y => if x > y { -1 } else { 0 };
        _mm256_and_si256 "avx2" __m256i [u64; 4] x y => x & y;
        _mm256_or_si256 "avx2" __m256i [u64; 4] x y => x | y;
        _mm256_xor_si256 "avx2" __m256i [u64; 4] x y => x ^ y;
        _mm256_andnot_si256 "avx2" __m256i [u64; 4] x y => !x & y;
        _mm512_add_epi8 "avx512bw" __m512i [i8; 64] x y => x.wrapping_add(y);
        _mm512_sub_epi8 "avx512bw" __m512i [i8; 64] x y => x.wrapping_sub(y);
        _mm512_add_epi16 "avx512bw" __m512i [i16; 32] x y => x.wrapping_add(y);
        _mm512_sub_epi16 "avx512bw" __m512i [i16; 32] x y => x.wrapping_sub(y);
        _mm512_add_epi32 "avx512f" __m512i [i32; 16] x y => x.wrapping_add(y);
        _mm512_sub_epi32 "avx512f" __m512i [i32; 16] x y => x.wrapping_sub(y);
        _mm512_add_epi64 "avx512f" __m512i [i64; 8] x y => x.wrapping_add(y);
        _mm512_sub_epi64 "avx512f" __m512i [i64; 8] x y => x.wrapping_sub(y);
        _mm512_adds_epi8 "avx512bw" __m512i [i8; 64] x y => x.saturating_add(y);
        _mm512_adds_epu8 "avx512bw" __m512i [u8; 64] x y => x.saturating_add(y);
        _mm512_subs_epi8 "avx512bw" __m512i [i8; 64] x y => x.saturating_sub(y);
        _mm512_subs_epu8 "avx512bw" __m512i [u8; 64] x y => x.saturating_sub(y);
        _mm512_avg_epu8 "avx512bw" __m512i [u8; 64] x y => ((x as u32 + y as u32 + 1) >> 1) as u8;
        _mm512_adds_epi16 "avx512bw" __m512i [i16; 32] x y => x.saturating_add(y);
        _mm512_adds_epu16 "avx512bw" __m512i [u16; 32] x y => x.saturating_add(y);
        _mm512_subs_epi16 "avx512bw" __m512i [i16; 32] x y => x.saturating_sub(y);
        _mm512_subs_epu16 "avx512bw" __m512i [u16; 32] x y => x.saturating_sub(y);
        _mm512_avg_epu16 "avx512bw" __m512i [u16; 32] x y => ((x as u32 + y as u32 + 1) >> 1) as u16;
        _mm512_min_epi8 "avx512bw" __m512i [i8; 64] x y => if x < y { x } else { y };
        _mm512_max_epi8 "avx512bw" __m512i [i8; 64] x y => if x > y { x } else { y };
        _mm512_min_epu8 "avx512bw" __m512i [u8; 64] x y => if x < y { x } else { y };
        _mm512_max_epu8 "avx512bw" __m512i [u8; 64] x y => if x > y { x } else { y };
        _mm512_min_epi16 "avx512bw" __m512i [i16; 32] x y => if x < y { x } else { y };
        _mm512_max_epi16 "avx512bw" __m512i [i16; 32] x y => if x > y { x } else { y };
        _mm512_min_epu16 "avx512bw" __m512i [u16; 32] x y => if x < y { x } else { y };
        _mm512_max_epu16 "avx512bw" __m512i [u16; 32] x y => if x > y { x } else { y };
        _mm512_min_epi32 "avx512f" __m512i [i32; 16] x y => if x < y { x } else { y };
        _mm512_max_epi32 "avx512f" __m512i [i32; 16] x y => if x > y { x } else { y };
        _mm512_min_epu32 "avx512f" __m512i [u32; 16] x y => if x < y { x } else { y };
        _mm512_max_epu32 "avx512f" __m512i [u32; 16] x y => if x > y { x } else { y };
        _mm512_mullo_epi16 "avx512bw" __m512i [i16; 32] x y => x.wrapping_mul(y);
        _mm512_mullo_epi32 "avx512f" __m512i [i32; 16] x y => x.wrapping_mul(y);
        _mm512_mulhi_epi16 "avx512bw" __m512i [i16; 32] x y => ((x as i32 * y as i32) >> 16) as i16;
        _mm512_mulhi_epu16 "avx512bw" __m512i [u16; 32] x y => ((x as u32 * y as u32) >> 16) as u16;
        _mm512_mul_epu32 "avx512f" __m512i [u64; 8] x y => (x & 0xffff_ffff) * (y & 0xffff_ffff);
        _mm512_mul_epi32 "avx512f" __m512i [i64; 8] x y => (x as i32 as i64) * (y as i32 as i64);
        _mm512_and_si512 "avx512f" __m512i [u64; 8] x y => x & y;
        _mm512_or_si512 "avx512f" __m512i [u64; 8] x y => x | y;
        _mm512_xor_si512 "avx512f" __m512i [u64; 8] x y => x ^ y;
        _mm512_andnot_si512 "avx512f" __m512i [u64; 8] x y => !x & y;
    }

    lanes! {
        _mm_abs_epi8 "ssse3" __m128i [i8; 16] x => x.wrapping_abs();
        _mm_abs_epi16 "ssse3" __m128i [i16; 8] x => x.wrapping_abs();
        _mm_abs_epi32 "ssse3" __m128i [i32; 4] x => x.wrapping_abs();
        _mm256_abs_epi8 "avx2" __m256i [i8; 32] x => x.wrapping_abs();
        _mm256_abs_epi16 "avx2" __m256i [i16; 16] x => x.wrapping_abs();
        _mm256_abs_epi32 "avx2" __m256i [i32; 8] x => x.wrapping_abs();
        _mm512_abs_epi8 "avx512bw" __m512i [i8; 64] x => x.wrapping_abs();
        _mm512_abs_epi16 "avx512bw" __m512i [i16; 32] x => x.wrapping_abs();
        _mm512_abs_epi32 "avx512f" __m512i [i32; 16] x => x.wrapping_abs();
    }

    shifts! {
        _mm_slli_epi16 "sse2" __m128i [u16; 8] x k => if k < 16 { x << k } else { 0 };
        _mm_srli_epi16 "sse2" __m128i [u16; 8] x k => if k < 16 { x >> k } else { 0 };
        _mm_srai_epi16 "sse2" __m128i [i16; 8] x k => x >> (if k < 16 { k } else { 15 });
        _mm_slli_epi32 "sse2" __m128i [u32; 4] x k => if k < 32 { x << k } else { 0 };
        _mm_srli_epi32 "sse2" __m128i [u32; 4] x k => if k < 32 { x >> k } else { 0 };
        _mm_srai_epi32 "sse2" __m128i [i32; 4] x k => x >> (if k < 32 { k } else { 31 });
        _mm_slli_epi64 "sse2" __m128i [u64; 2] x k => if k < 64 { x << k } else { 0 };
        _mm_srli_epi64 "sse2" __m128i [u64; 2] x k => if k < 64 { x >> k } else { 0 };
        _mm256_slli_epi16 "avx2" __m256i [u16; 16] x k => if k < 16 { x << k } else { 0 };
        _mm256_srli_epi16 "avx2" __m256i [u16; 16] x k => if k < 16 { x >> k } else { 0 };
        _mm256_srai_epi16 "avx2" __m256i [i16; 16] x k => x >> (if k < 16 { k } else { 15 });
        _mm256_slli_epi32 "avx2" __m256i [u32; 8] x k => if k < 32 { x << k } else { 0 };
        _mm256_srli_epi32 "avx2" __m256i [u32; 8] x k => if k < 32 { x >> k } else { 0 };
        _mm256_srai_epi32 "avx2" __m256i [i32; 8] x k => x >> (if k < 32 { k } else { 31 });
        _mm256_slli_epi64 "avx2" __m256i [u64; 4] x k => if k < 64 { x << k } else { 0 };
        _mm256_srli_epi64 "avx2" __m256i [u64; 4] x k => if k < 64 { x >> k } else { 0 };
        _mm512_slli_epi16 "avx512bw" __m512i [u16; 32] x k => if k < 16 { x << k } else { 0 };
        _mm512_srli_epi16 "avx512bw" __m512i [u16; 32] x k => if k < 16 { x >> k } else { 0 };
        _mm512_srai_epi16 "avx512bw" __m512i [i16; 32] x k => x >> (if k < 16 { k } else { 15 });
        _mm512_slli_epi32 "avx512f" __m512i [u32; 16] x k => if k < 32 { x << k } else { 0 };
        _mm512_srli_epi32 "avx512f" __m512i [u32; 16] x k => if k < 32 { x >> k } else { 0 };
        _mm512_srai_epi32 "avx512f" __m512i [i32; 16] x k => x >> (if k < 32 { k } else { 31 });
        _mm512_slli_epi64 "avx512f" __m512i [u64; 8] x k => if k < 64 { x << k } else { 0 };
        _mm512_srli_epi64 "avx512f" __m512i [u64; 8] x k => if k < 64 { x >> k } else { 0 };
        _mm512_srai_epi64 "avx512f" __m512i [i64; 8] x k => x >> (if k < 64 { k } else { 63 });
    }

    splats! {
        _mm_set1_epi8 "sse2" __m128i [i8; 16];
        _mm_set1_epi16 "sse2" __m128i [i16; 8];
        _mm_set1_epi32 "sse2" __m128i [i32; 4];
        _mm_set1_epi64x "sse2" __m128i [i64; 2];
        _mm256_set1_epi8 "avx" __m256i [i8; 32];
        _mm256_set1_epi16 "avx" __m256i [i16; 16];
        _mm256_set1_epi32 "avx" __m256i [i32; 8];
        _mm256_set1_epi64x "avx" __m256i [i64; 4];
        _mm512_set1_epi8 "avx512f" __m512i [i8; 64];
        _mm512_set1_epi16 "avx512f" __m512i [i16; 32];
        _mm512_set1_epi32 "avx512f" __m512i [i32; 16];
        _mm512_set1_epi64 "avx512f" __m512i [i64; 8];
    }

    zeros! {
        _mm_setzero_si128 "sse2" __m128i;
        _mm256_setzero_si256 "avx" __m256i;
        _mm512_setzero_si512 "avx512f" __m512i;
        _mm_undefined_si128 "sse2" __m128i;
        _mm256_undefined_si256 "avx" __m256i;
    }

    memory! {
        _mm_load_si128 "" _mm_loadu_si128 _mm_store_si128 _mm_storeu_si128 __m128i __m128i;
        _mm256_load_si256 "" _mm256_loadu_si256 _mm256_store_si256 _mm256_storeu_si256 __m256i __m256i;
        _mm512_load_si512 "" _mm512_loadu_si512 _mm512_store_si512 _mm512_storeu_si512 __m512i __m512i;
    }

    movemasks! {
        _mm_movemask_epi8 "sse2" __m128i [i8; 16];
        _mm256_movemask_epi8 "avx2" __m256i [i8; 32];
        _mm_movemask_ps "sse" __m128 [i32; 4];
        _mm_movemask_pd "sse2" __m128d [i64; 2];
    }

    #[inline]
    #[target_feature(enable = "sse2")]
    pub fn _mm_set_epi8(
        e15: i8,
        e14: i8,
        e13: i8,
        e12: i8,
        e11: i8,
        e10: i8,
        e9: i8,
        e8: i8,
        e7: i8,
        e6: i8,
        e5: i8,
        e4: i8,
        e3: i8,
        e2: i8,
        e1: i8,
        e0: i8,
    ) -> __m128i {
        unsafe {
            mem::transmute([e0, e1, e2, e3, e4, e5, e6, e7, e8, e9, e10, e11, e12, e13, e14, e15])
        }
    }

    #[inline]
    #[target_feature(enable = "sse2")]
    pub fn _mm_setr_epi8(
        e0: i8,
        e1: i8,
        e2: i8,
        e3: i8,
        e4: i8,
        e5: i8,
        e6: i8,
        e7: i8,
        e8: i8,
        e9: i8,
        e10: i8,
        e11: i8,
        e12: i8,
        e13: i8,
        e14: i8,
        e15: i8,
    ) -> __m128i {
        unsafe {
            mem::transmute([e0, e1, e2, e3, e4, e5, e6, e7, e8, e9, e10, e11, e12, e13, e14, e15])
        }
    }

    #[inline]
    #[target_feature(enable = "sse2")]
    pub fn _mm_set_epi16(
        e7: i16,
        e6: i16,
        e5: i16,
        e4: i16,
        e3: i16,
        e2: i16,
        e1: i16,
        e0: i16,
    ) -> __m128i {
        unsafe {
            mem::transmute([e0, e1, e2, e3, e4, e5, e6, e7])
        }
    }

    #[inline]
    #[target_feature(enable = "sse2")]
    pub fn _mm_setr_epi16(
        e0: i16,
        e1: i16,
        e2: i16,
        e3: i16,
        e4: i16,
        e5: i16,
        e6: i16,
        e7: i16,
    ) -> __m128i {
        unsafe {
            mem::transmute([e0, e1, e2, e3, e4, e5, e6, e7])
        }
    }

    #[inline]
    #[target_feature(enable = "sse2")]
    pub fn _mm_set_epi32(
        e3: i32,
        e2: i32,
        e1: i32,
        e0: i32,
    ) -> __m128i {
        unsafe {
            mem::transmute([e0, e1, e2, e3])
        }
    }

    #[inline]
    #[target_feature(enable = "sse2")]
    pub fn _mm_setr_epi32(
        e0: i32,
        e1: i32,
        e2: i32,
        e3: i32,
    ) -> __m128i {
        unsafe {
            mem::transmute([e0, e1, e2, e3])
        }
    }

    #[inline]
    #[target_feature(enable = "sse2")]
    pub fn _mm_set_epi64x(
        e1: i64,
        e0: i64,
    ) -> __m128i {
        unsafe {
            mem::transmute([e0, e1])
        }
    }

    #[inline]
    #[target_feature(enable = "avx")]
    pub fn _mm256_set_epi8(
        e31: i8,
        e30: i8,
        e29: i8,
        e28: i8,
        e27: i8,
        e26: i8,
        e25: i8,
        e24: i8,
        e23: i8,
        e22: i8,
        e21: i8,
        e20: i8,
        e19: i8,
        e18: i8,
        e17: i8,
        e16: i8,
        e15: i8,
        e14: i8,
        e13: i8,
        e12: i8,
        e11: i8,
        e10: i8,
        e9: i8,
        e8: i8,
        e7: i8,
        e6: i8,
        e5: i8,
        e4: i8,
        e3: i8,
        e2: i8,
        e1: i8,
        e0: i8,
    ) -> __m256i {
        unsafe {
            mem::transmute([
                e0, e1, e2, e3, e4, e5, e6, e7, e8, e9, e10, e11, e12, e13, e14, e15,
                e16, e17, e18, e19, e20, e21, e22, e23, e24, e25, e26, e27, e28, e29, e30, e31,
            ])
        }
    }

    #[inline]
    #[target_feature(enable = "avx")]
    pub fn _mm256_setr_epi8(
        e0: i8,
        e1: i8,
        e2: i8,
        e3: i8,
        e4: i8,
        e5: i8,
        e6: i8,
        e7: i8,
        e8: i8,
        e9: i8,
        e10: i8,
        e11: i8,
        e12: i8,
        e13: i8,
        e14: i8,
        e15: i8,
        e16: i8,
        e17: i8,
        e18: i8,
        e19: i8,
        e20: i8,
        e21: i8,
        e22: i8,
        e23: i8,
        e24: i8,
        e25: i8,
        e26: i8,
        e27: i8,
        e28: i8,
        e29: i8,
        e30: i8,
        e31: i8,
    ) -> __m256i {
        unsafe {
            mem::transmute([
                e0, e1, e2, e3, e4, e5, e6, e7, e8, e9, e10, e11, e12, e13, e14, e15,
                e16, e17, e18, e19, e20, e21, e22, e23, e24, e25, e26, e27, e28, e29, e30, e31,
            ])
        }
    }

    #[inline]
    #[target_feature(enable = "avx")]
    pub fn _mm256_set_epi16(
        e15: i16,
        e14: i16,
        e13: i16,
        e12: i16,
        e11: i16,
        e10: i16,
        e9: i16,
        e8: i16,
        e7: i16,
        e6: i16,
        e5: i16,
        e4: i16,
        e3: i16,
        e2: i16,
        e1: i16,
        e0: i16,
    ) -> __m256i {
        unsafe {
            mem::transmute([e0, e1, e2, e3, e4, e5, e6, e7, e8, e9, e10, e11, e12, e13, e14, e15])
        }
    }

    #[inline]
    #[target_feature(enable = "avx")]
    pub fn _mm256_setr_epi16(
        e0: i16,
        e1: i16,
        e2: i16,
        e3: i16,
        e4: i16,
        e5: i16,
        e6: i16,
        e7: i16,
        e8: i16,
        e9: i16,
        e10: i16,
        e11: i16,
        e12: i16,
        e13: i16,
        e14: i16,
        e15: i16,
    ) -> __m256i {
        unsafe {
            mem::transmute([e0, e1, e2, e3, e4, e5, e6, e7, e8, e9, e10, e11, e12, e13, e14, e15])
        }
    }

    #[inline]
    #[target_feature(enable = "avx")]
    pub fn _mm256_set_epi32(
        e7: i32,
        e6: i32,
        e5: i32,
        e4: i32,
        e3: i32,
        e2: i32,
        e1: i32,
        e0: i32,
    ) -> __m256i {
        unsafe {
            mem::transmute([e0, e1, e2, e3, e4, e5, e6, e7])
        }
    }

    #[inline]
    #[target_feature(enable = "avx")]
    pub fn _mm256_setr_epi32(
        e0: i32,
        e1: i32,
        e2: i32,
        e3: i32,
        e4: i32,
        e5: i32,
        e6: i32,
        e7: i32,
    ) -> __m256i {
        unsafe {
            mem::transmute([e0, e1, e2, e3, e4, e5, e6, e7])
        }
    }

    #[inline]
    #[target_feature(enable = "avx")]
    pub fn _mm256_set_epi64x(
        e3: i64,
        e2: i64,
        e1: i64,
        e0: i64,
    ) -> __m256i {
        unsafe {
            mem::transmute([e0, e1, e2, e3])
        }
    }

    #[inline]
    #[target_feature(enable = "avx")]
    pub fn _mm256_setr_epi64x(
        e0: i64,
        e1: i64,
        e2: i64,
        e3: i64,
    ) -> __m256i {
        unsafe {
            mem::transmute([e0, e1, e2, e3])
        }
    }

    #[inline]
    #[target_feature(enable = "avx512f")]
    pub fn _mm512_set_epi64(
        e7: i64,
        e6: i64,
        e5: i64,
        e4: i64,
        e3: i64,
        e2: i64,
        e1: i64,
        e0: i64,
    ) -> __m512i {
        unsafe {
            mem::transmute([e0, e1, e2, e3, e4, e5, e6, e7])
        }
    }

    #[inline]
    #[target_feature(enable = "avx512f")]
    pub fn _mm512_setr_epi64(
        e0: i64,
        e1: i64,
        e2: i64,
        e3: i64,
        e4: i64,
        e5: i64,
        e6: i64,
        e7: i64,
    ) -> __m512i {
        unsafe {
            mem::transmute([e0, e1, e2, e3, e4, e5, e6, e7])
        }
    }

    #[inline]
    #[target_feature(enable = "avx512f")]
    pub fn _mm512_set_epi32(
        e15: i32,
        e14: i32,
        e13: i32,
        e12: i32,
        e11: i32,
        e10: i32,
        e9: i32,
        e8: i32,
        e7: i32,
        e6: i32,
        e5: i32,
        e4: i32,
        e3: i32,
        e2: i32,
        e1: i32,
        e0: i32,
    ) -> __m512i {
        unsafe {
            mem::transmute([e0, e1, e2, e3, e4, e5, e6, e7, e8, e9, e10, e11, e12, e13, e14, e15])
        }
    }

    /// The byte of `a` that each byte of `b` selects, or zero if its highest bit is set.
    #[inline]
    #[target_feature(enable = "ssse3")]
    pub fn _mm_shuffle_epi8(a: __m128i, b: __m128i) -> __m128i {
        unsafe {
            let a: [u8; 16] = mem::transmute(a);
            let b: [u8; 16] = mem::transmute(b);
            let mut r = [0u8; 16];
            let mut i = 0;
            while i < 16 {
                if b[i] < 0x80 {
                    r[i] = a[(b[i] & 15) as usize];
                }
                i += 1;
            }
            mem::transmute(r)
        }
    }

    #[inline]
    #[target_feature(enable = "sse2")]
    #[rustc_legacy_const_generics(1)]
    pub fn _mm_shuffle_epi32<const IMM8: i32>(a: __m128i) -> __m128i {
        unsafe {
            let a: [i32; 4] = mem::transmute(a);
            mem::transmute([
                a[(IMM8 & 3) as usize],
                a[((IMM8 >> 2) & 3) as usize],
                a[((IMM8 >> 4) & 3) as usize],
                a[((IMM8 >> 6) & 3) as usize],
            ])
        }
    }

    #[inline]
    #[target_feature(enable = "sse2")]
    #[rustc_legacy_const_generics(1)]
    pub fn _mm_shufflelo_epi16<const IMM8: i32>(a: __m128i) -> __m128i {
        unsafe {
            let a: [i16; 8] = mem::transmute(a);
            let mut r = a;
            let mut i = 0;
            while i < 4 {
                r[i] = a[((IMM8 >> (2 * i)) & 3) as usize];
                i += 1;
            }
            mem::transmute(r)
        }
    }

    #[inline]
    #[target_feature(enable = "sse2")]
    #[rustc_legacy_const_generics(1)]
    pub fn _mm_shufflehi_epi16<const IMM8: i32>(a: __m128i) -> __m128i {
        unsafe {
            let a: [i16; 8] = mem::transmute(a);
            let mut r = a;
            let mut i = 0;
            while i < 4 {
                r[4 + i] = a[4 + ((IMM8 >> (2 * i)) & 3) as usize];
                i += 1;
            }
            mem::transmute(r)
        }
    }

    /// The bytes of `a` after those of `b`, shifted right by `IMM8` bytes.
    #[inline]
    #[target_feature(enable = "ssse3")]
    #[rustc_legacy_const_generics(2)]
    pub fn _mm_alignr_epi8<const IMM8: i32>(a: __m128i, b: __m128i) -> __m128i {
        unsafe {
            let all: [u8; 32] = mem::transmute([b, a]);
            let mut r = [0u8; 16];
            let mut i = 0;
            while i < 16 {
                let k = i + IMM8 as u8 as usize;
                if k < 32 {
                    r[i] = all[k];
                }
                i += 1;
            }
            mem::transmute(r)
        }
    }

    #[inline]
    #[target_feature(enable = "sse2")]
    #[rustc_legacy_const_generics(1)]
    pub fn _mm_slli_si128<const IMM8: i32>(a: __m128i) -> __m128i {
        unsafe {
            let n = IMM8 as u8 as u32;
            let a: u128 = mem::transmute(a);
            mem::transmute(if n < 16 { a << (8 * n) } else { 0 })
        }
    }

    #[inline]
    #[target_feature(enable = "sse2")]
    #[rustc_legacy_const_generics(1)]
    pub fn _mm_srli_si128<const IMM8: i32>(a: __m128i) -> __m128i {
        unsafe {
            let n = IMM8 as u8 as u32;
            let a: u128 = mem::transmute(a);
            mem::transmute(if n < 16 { a >> (8 * n) } else { 0 })
        }
    }

    #[inline]
    #[target_feature(enable = "sse2")]
    #[rustc_legacy_const_generics(1)]
    pub fn _mm_bslli_si128<const IMM8: i32>(a: __m128i) -> __m128i {
        unsafe {
            _mm_slli_si128::<IMM8>(a)
        }
    }

    #[inline]
    #[target_feature(enable = "sse2")]
    #[rustc_legacy_const_generics(1)]
    pub fn _mm_bsrli_si128<const IMM8: i32>(a: __m128i) -> __m128i {
        unsafe {
            _mm_srli_si128::<IMM8>(a)
        }
    }

    /// The lanes of the low or high halves of two vectors in turn.
    macro_rules! unpacks {
        ($($name:ident $f:literal [$lane:ident; $n:literal] $from:literal;)*) => {$(
            #[inline]
            #[target_feature(enable = $f)]
            pub fn $name(a: __m128i, b: __m128i) -> __m128i {
                unsafe {
                    let a: [$lane; $n] = mem::transmute(a);
                    let b: [$lane; $n] = mem::transmute(b);
                    let mut r: [$lane; $n] = [0; $n];
                    let mut i = 0;
                    while i < $n / 2 {
                        r[2 * i] = a[$from + i];
                        r[2 * i + 1] = b[$from + i];
                        i += 1;
                    }
                    mem::transmute(r)
                }
            }
        )*};
    }

    unpacks! {
        _mm_unpacklo_epi8 "sse2" [i8; 16] 0;
        _mm_unpackhi_epi8 "sse2" [i8; 16] 8;
        _mm_unpacklo_epi16 "sse2" [i16; 8] 0;
        _mm_unpackhi_epi16 "sse2" [i16; 8] 4;
        _mm_unpacklo_epi32 "sse2" [i32; 4] 0;
        _mm_unpackhi_epi32 "sse2" [i32; 4] 2;
        _mm_unpacklo_epi64 "sse2" [i64; 2] 0;
        _mm_unpackhi_epi64 "sse2" [i64; 2] 1;
    }

    /// The lanes of two vectors narrowed to the nearest value.
    macro_rules! packs {
        ($($name:ident $f:literal [$lane:ident; $n:literal] => $to:ident;)*) => {$(
            #[inline]
            #[target_feature(enable = $f)]
            pub fn $name(a: __m128i, b: __m128i) -> __m128i {
                unsafe {
                    let all: [$lane; $n] = mem::transmute([a, b]);
                    let mut r: [$to; $n] = [0; $n];
                    let mut i = 0;
                    while i < $n {
                        let x = all[i];
                        r[i] = if x < $to::MIN as $lane {
                            $to::MIN
                        } else if x > $to::MAX as $lane {
                            $to::MAX
                        } else {
                            x as $to
                        };
                        i += 1;
                    }
                    mem::transmute(r)
                }
            }
        )*};
    }

    packs! {
        _mm_packs_epi16 "sse2" [i16; 16] => i8;
        _mm_packus_epi16 "sse2" [i16; 16] => u8;
        _mm_packs_epi32 "sse2" [i32; 8] => i16;
        _mm_packus_epi32 "sse4.1" [i32; 8] => u16;
    }

    #[inline]
    #[target_feature(enable = "sse2")]
    pub fn _mm_sad_epu8(a: __m128i, b: __m128i) -> __m128i {
        unsafe {
            let a: [u8; 16] = mem::transmute(a);
            let b: [u8; 16] = mem::transmute(b);
            let mut r = [0u64; 2];
            let mut i = 0;
            while i < 16 {
                r[i / 8] += a[i].abs_diff(b[i]) as u64;
                i += 1;
            }
            mem::transmute(r)
        }
    }

    #[inline]
    #[target_feature(enable = "sse2")]
    pub fn _mm_madd_epi16(a: __m128i, b: __m128i) -> __m128i {
        unsafe {
            let a: [i16; 8] = mem::transmute(a);
            let b: [i16; 8] = mem::transmute(b);
            let mut r = [0i32; 4];
            let mut i = 0;
            while i < 8 {
                r[i / 2] = r[i / 2].wrapping_add(a[i] as i32 * b[i] as i32);
                i += 1;
            }
            mem::transmute(r)
        }
    }

    #[inline]
    #[target_feature(enable = "ssse3")]
    pub fn _mm_maddubs_epi16(a: __m128i, b: __m128i) -> __m128i {
        unsafe {
            let a: [u8; 16] = mem::transmute(a);
            let b: [i8; 16] = mem::transmute(b);
            let mut r = [0i16; 8];
            let mut i = 0;
            while i < 16 {
                r[i / 2] = r[i / 2].saturating_add(a[i] as i16 * b[i] as i16);
                i += 1;
            }
            mem::transmute(r)
        }
    }

    /// The bytes of `b` where the highest bit of `mask` is set, else those of `a`.
    #[inline]
    #[target_feature(enable = "sse4.1")]
    pub fn _mm_blendv_epi8(a: __m128i, b: __m128i, mask: __m128i) -> __m128i {
        unsafe {
            let mut r: [i8; 16] = mem::transmute(a);
            let b: [i8; 16] = mem::transmute(b);
            let mask: [i8; 16] = mem::transmute(mask);
            let mut i = 0;
            while i < 16 {
                if mask[i] < 0 {
                    r[i] = b[i];
                }
                i += 1;
            }
            mem::transmute(r)
        }
    }

    #[inline]
    #[target_feature(enable = "sse4.1")]
    pub fn _mm_testz_si128(a: __m128i, mask: __m128i) -> i32 {
        unsafe {
            let r: u128 = mem::transmute(_mm_and_si128(a, mask));
            (r == 0) as i32
        }
    }

    /// The product without carries of a half of `a` and a half of `b`, chosen by bits 0 and 4.
    #[inline]
    #[target_feature(enable = "pclmulqdq")]
    #[rustc_legacy_const_generics(2)]
    pub fn _mm_clmulepi64_si128<const IMM8: i32>(a: __m128i, b: __m128i) -> __m128i {
        unsafe {
            let a: [u64; 2] = mem::transmute(a);
            let b: [u64; 2] = mem::transmute(b);
            let x = a[(IMM8 & 1) as usize] as u128;
            let y = b[((IMM8 >> 4) & 1) as usize];
            let mut r = 0u128;
            let mut i = 0;
            while i < 64 {
                if (y >> i) & 1 != 0 {
                    r ^= x << i;
                }
                i += 1;
            }
            mem::transmute(r)
        }
    }

    #[inline]
    #[target_feature(enable = "sse2")]
    pub fn _mm_cvtsi32_si128(a: i32) -> __m128i {
        unsafe {
            mem::transmute([a, 0, 0, 0])
        }
    }

    #[inline]
    #[target_feature(enable = "sse2")]
    pub fn _mm_cvtsi128_si32(a: __m128i) -> i32 {
        unsafe {
            let a: [i32; 4] = mem::transmute(a);
            a[0]
        }
    }

    #[inline]
    #[target_feature(enable = "sse2")]
    pub fn _mm_move_epi64(a: __m128i) -> __m128i {
        unsafe {
            let a: [i64; 2] = mem::transmute(a);
            mem::transmute([a[0], 0])
        }
    }

    #[inline]
    #[target_feature(enable = "sse2")]
    pub unsafe fn _mm_loadl_epi64(mem_addr: *const __m128i) -> __m128i {
        mem::transmute([ptr::read_unaligned(mem_addr as *const i64), 0])
    }

    #[inline]
    #[target_feature(enable = "sse2")]
    pub unsafe fn _mm_storel_epi64(mem_addr: *mut __m128i, a: __m128i) {
        let a: [i64; 2] = mem::transmute(a);
        ptr::write_unaligned(mem_addr as *mut i64, a[0]);
    }

    #[inline]
    #[target_feature(enable = "sse4.1")]
    #[rustc_legacy_const_generics(1)]
    pub fn _mm_extract_epi8<const IMM8: i32>(a: __m128i) -> i32 {
        unsafe {
            let a: [u8; 16] = mem::transmute(a);
            a[(IMM8 & 15) as usize] as i32
        }
    }

    #[inline]
    #[target_feature(enable = "sse2")]
    #[rustc_legacy_const_generics(1)]
    pub fn _mm_extract_epi16<const IMM8: i32>(a: __m128i) -> i32 {
        unsafe {
            let a: [u16; 8] = mem::transmute(a);
            a[(IMM8 & 7) as usize] as i32
        }
    }

    #[inline]
    #[target_feature(enable = "sse4.1")]
    #[rustc_legacy_const_generics(1)]
    pub fn _mm_extract_epi32<const IMM8: i32>(a: __m128i) -> i32 {
        unsafe {
            let a: [i32; 4] = mem::transmute(a);
            a[(IMM8 & 3) as usize]
        }
    }

    #[inline]
    #[target_feature(enable = "sse4.1")]
    #[rustc_legacy_const_generics(2)]
    pub fn _mm_insert_epi8<const IMM8: i32>(a: __m128i, i: i32) -> __m128i {
        unsafe {
            let mut a: [i8; 16] = mem::transmute(a);
            a[(IMM8 & 15) as usize] = i as i8;
            mem::transmute(a)
        }
    }

    #[inline]
    #[target_feature(enable = "sse2")]
    #[rustc_legacy_const_generics(2)]
    pub fn _mm_insert_epi16<const IMM8: i32>(a: __m128i, i: i32) -> __m128i {
        unsafe {
            let mut a: [i16; 8] = mem::transmute(a);
            a[(IMM8 & 7) as usize] = i as i16;
            mem::transmute(a)
        }
    }

    #[inline]
    #[target_feature(enable = "sse4.1")]
    #[rustc_legacy_const_generics(2)]
    pub fn _mm_insert_epi32<const IMM8: i32>(a: __m128i, i: i32) -> __m128i {
        unsafe {
            let mut a: [i32; 4] = mem::transmute(a);
            a[(IMM8 & 3) as usize] = i;
            mem::transmute(a)
        }
    }

    parts! {
        _mm256_shuffle_epi8 "avx2" __m256i 2 _mm_shuffle_epi8 (a, b);
        _mm256_unpacklo_epi8 "avx2" __m256i 2 _mm_unpacklo_epi8 (a, b);
        _mm256_unpackhi_epi8 "avx2" __m256i 2 _mm_unpackhi_epi8 (a, b);
        _mm256_unpacklo_epi16 "avx2" __m256i 2 _mm_unpacklo_epi16 (a, b);
        _mm256_unpackhi_epi16 "avx2" __m256i 2 _mm_unpackhi_epi16 (a, b);
        _mm256_unpacklo_epi32 "avx2" __m256i 2 _mm_unpacklo_epi32 (a, b);
        _mm256_unpackhi_epi32 "avx2" __m256i 2 _mm_unpackhi_epi32 (a, b);
        _mm256_unpacklo_epi64 "avx2" __m256i 2 _mm_unpacklo_epi64 (a, b);
        _mm256_unpackhi_epi64 "avx2" __m256i 2 _mm_unpackhi_epi64 (a, b);
        _mm256_packs_epi16 "avx2" __m256i 2 _mm_packs_epi16 (a, b);
        _mm256_packus_epi16 "avx2" __m256i 2 _mm_packus_epi16 (a, b);
        _mm256_packs_epi32 "avx2" __m256i 2 _mm_packs_epi32 (a, b);
        _mm256_packus_epi32 "avx2" __m256i 2 _mm_packus_epi32 (a, b);
        _mm256_sad_epu8 "avx2" __m256i 2 _mm_sad_epu8 (a, b);
        _mm256_madd_epi16 "avx2" __m256i 2 _mm_madd_epi16 (a, b);
        _mm256_maddubs_epi16 "avx2" __m256i 2 _mm_maddubs_epi16 (a, b);
        _mm256_blendv_epi8 "avx2" __m256i 2 _mm_blendv_epi8 (a, b, mask);
        _mm512_shuffle_epi8 "avx512bw" __m512i 4 _mm_shuffle_epi8 (a, b);
    }

    parts_imm! {
        _mm256_shuffle_epi32 "avx2" __m256i 2 _mm_shuffle_epi32 (a) 1;
        _mm256_slli_si256 "avx2" __m256i 2 _mm_slli_si128 (a) 1;
        _mm256_srli_si256 "avx2" __m256i 2 _mm_srli_si128 (a) 1;
        _mm256_bslli_epi128 "avx2" __m256i 2 _mm_slli_si128 (a) 1;
        _mm256_bsrli_epi128 "avx2" __m256i 2 _mm_srli_si128 (a) 1;
        _mm256_alignr_epi8 "avx2" __m256i 2 _mm_alignr_epi8 (a, b) 2;
        _mm256_clmulepi64_epi128 "vpclmulqdq" __m256i 2 _mm_clmulepi64_si128 (a, b) 2;
        _mm512_clmulepi64_epi128 "vpclmulqdq,avx512f" __m512i 4 _mm_clmulepi64_si128 (a, b) 2;
    }

    casts! {
        _mm256_castsi256_si128 "avx" __m256i => __m128i;
        _mm256_castsi128_si256 "avx" __m128i => __m256i;
        _mm256_zextsi128_si256 "avx" __m128i => __m256i;
        _mm512_castsi512_si128 "avx512f" __m512i => __m128i;
        _mm512_castsi512_si256 "avx512f" __m512i => __m256i;
        _mm512_castsi128_si512 "avx512f" __m128i => __m512i;
        _mm512_castsi256_si512 "avx512f" __m256i => __m512i;
        _mm_castsi128_ps "sse2" __m128i => __m128;
        _mm_castps_si128 "sse2" __m128 => __m128i;
        _mm_castsi128_pd "sse2" __m128i => __m128d;
        _mm_castpd_si128 "sse2" __m128d => __m128i;
    }

    #[inline]
    #[target_feature(enable = "avx")]
    pub fn _mm256_testz_si256(a: __m256i, b: __m256i) -> i32 {
        unsafe {
            let r: [u128; 2] = mem::transmute(_mm256_and_si256(a, b));
            (r[0] == 0 && r[1] == 0) as i32
        }
    }

    #[inline]
    #[target_feature(enable = "avx2")]
    pub fn _mm256_broadcastsi128_si256(a: __m128i) -> __m256i {
        unsafe {
            mem::transmute([a, a])
        }
    }

    #[inline]
    #[target_feature(enable = "avx")]
    pub fn _mm256_set_m128i(hi: __m128i, lo: __m128i) -> __m256i {
        unsafe {
            mem::transmute([lo, hi])
        }
    }

    #[inline]
    #[target_feature(enable = "avx")]
    pub fn _mm256_setr_m128i(lo: __m128i, hi: __m128i) -> __m256i {
        unsafe {
            mem::transmute([lo, hi])
        }
    }

    #[inline]
    #[target_feature(enable = "avx2")]
    #[rustc_legacy_const_generics(1)]
    pub fn _mm256_extracti128_si256<const IMM1: i32>(a: __m256i) -> __m128i {
        unsafe {
            let a: [__m128i; 2] = mem::transmute(a);
            a[(IMM1 & 1) as usize]
        }
    }

    #[inline]
    #[target_feature(enable = "avx2")]
    #[rustc_legacy_const_generics(2)]
    pub fn _mm256_inserti128_si256<const IMM1: i32>(a: __m256i, b: __m128i) -> __m256i {
        unsafe {
            let mut a: [__m128i; 2] = mem::transmute(a);
            a[(IMM1 & 1) as usize] = b;
            mem::transmute(a)
        }
    }

    #[inline]
    #[target_feature(enable = "avx2")]
    #[rustc_legacy_const_generics(2)]
    pub fn _mm256_permute2x128_si256<const IMM8: i32>(a: __m256i, b: __m256i) -> __m256i {
        unsafe {
            let all: [__m128i; 4] = mem::transmute([a, b]);
            let pick = |c: i32| if c & 8 != 0 { _mm_setzero_si128() } else { all[(c & 3) as usize] };
            mem::transmute([pick(IMM8), pick(IMM8 >> 4)])
        }
    }

    #[inline]
    #[target_feature(enable = "avx2")]
    #[rustc_legacy_const_generics(1)]
    pub fn _mm256_permute4x64_epi64<const IMM8: i32>(a: __m256i) -> __m256i {
        unsafe {
            let a: [i64; 4] = mem::transmute(a);
            mem::transmute([
                a[(IMM8 & 3) as usize],
                a[((IMM8 >> 2) & 3) as usize],
                a[((IMM8 >> 4) & 3) as usize],
                a[((IMM8 >> 6) & 3) as usize],
            ])
        }
    }

    #[inline]
    #[target_feature(enable = "avx2")]
    #[rustc_legacy_const_generics(1)]
    pub fn _mm256_extract_epi8<const INDEX: i32>(a: __m256i) -> i32 {
        unsafe {
            let a: [u8; 32] = mem::transmute(a);
            a[(INDEX & 31) as usize] as i32
        }
    }

    #[inline]
    #[target_feature(enable = "avx")]
    #[rustc_legacy_const_generics(1)]
    pub fn _mm256_extract_epi32<const INDEX: i32>(a: __m256i) -> i32 {
        unsafe {
            let a: [i32; 8] = mem::transmute(a);
            a[(INDEX & 7) as usize]
        }
    }

    #[inline]
    #[target_feature(enable = "avx512f")]
    #[rustc_legacy_const_generics(1)]
    pub fn _mm512_extracti32x4_epi32<const IMM2: i32>(a: __m512i) -> __m128i {
        unsafe {
            let a: [__m128i; 4] = mem::transmute(a);
            a[(IMM2 & 3) as usize]
        }
    }

    #[inline]
    #[target_feature(enable = "avx")]
    pub fn _mm256_zeroupper() {}

    #[inline]
    #[target_feature(enable = "avx")]
    pub fn _mm256_zeroall() {}

    #[inline]
    pub fn _mm_pause() {
        crate::hint::spin_loop();
    }

    #[inline]
    #[target_feature(enable = "sse2")]
    pub fn _mm_mfence() {
        unsafe {
            crate::sync::atomic::fence(crate::sync::atomic::Ordering::SeqCst);
        }
    }

    #[inline]
    #[target_feature(enable = "sse")]
    pub fn _mm_sfence() {
        unsafe {
            crate::sync::atomic::fence(crate::sync::atomic::Ordering::Release);
        }
    }

    #[inline]
    #[target_feature(enable = "sse2")]
    pub fn _mm_lfence() {
        unsafe {
            crate::sync::atomic::fence(crate::sync::atomic::Ordering::Acquire);
        }
    }

    /// Additions and subtractions with a carry in and out.
    macro_rules! carries {
        ($($add:ident $sub:ident $t:ident;)*) => {$(
            #[inline]
            pub fn $add(c_in: u8, a: $t, b: $t, out: &mut $t) -> u8 {
                let (x, c) = a.overflowing_add(b);
                let (y, d) = x.overflowing_add((c_in != 0) as $t);
                *out = y;
                (c || d) as u8
            }

            #[inline]
            pub fn $sub(c_in: u8, a: $t, b: $t, out: &mut $t) -> u8 {
                let (x, c) = a.overflowing_sub(b);
                let (y, d) = x.overflowing_sub((c_in != 0) as $t);
                *out = y;
                (c || d) as u8
            }
        )*};
    }

    carries! {
        _addcarry_u32 _subborrow_u32 u32;
        _addcarry_u64 _subborrow_u64 u64;
    }

    // These need 64-bit registers.
    #[cfg(target_arch = "x86_64")]
    mod x64 {
        use super::*;

        #[inline]
        #[target_feature(enable = "sse2")]
        pub fn _mm_cvtsi64_si128(a: i64) -> __m128i {
            unsafe {
                mem::transmute([a, 0])
            }
        }

        #[inline]
        #[target_feature(enable = "sse2")]
        pub fn _mm_cvtsi128_si64(a: __m128i) -> i64 {
            unsafe {
                let a: [i64; 2] = mem::transmute(a);
                a[0]
            }
        }

        #[inline]
        #[target_feature(enable = "sse4.1")]
        #[rustc_legacy_const_generics(1)]
        pub fn _mm_extract_epi64<const IMM1: i32>(a: __m128i) -> i64 {
            unsafe {
                let a: [i64; 2] = mem::transmute(a);
                a[(IMM1 & 1) as usize]
            }
        }

        #[inline]
        #[target_feature(enable = "sse4.1")]
        #[rustc_legacy_const_generics(2)]
        pub fn _mm_insert_epi64<const IMM1: i32>(a: __m128i, i: i64) -> __m128i {
            unsafe {
                let mut a: [i64; 2] = mem::transmute(a);
                a[(IMM1 & 1) as usize] = i;
                mem::transmute(a)
            }
        }

        #[inline]
        #[target_feature(enable = "avx")]
        #[rustc_legacy_const_generics(1)]
        pub fn _mm256_extract_epi64<const INDEX: i32>(a: __m256i) -> i64 {
            unsafe {
                let a: [i64; 4] = mem::transmute(a);
                a[(INDEX & 3) as usize]
            }
        }
    }

    #[cfg(target_arch = "x86_64")]
    pub use x64::*;
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
#[macro_use]
mod x86_float;
#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
mod x86_int;
#[cfg(target_arch = "x86_64")]
mod x86_misc;

#[cfg(target_arch = "x86")]
pub mod x86 {
    pub use super::x86_float::*;
    pub use super::x86_int::*;
    pub use super::x86_simd::*;
}

#[cfg(target_arch = "x86_64")]
pub mod x86_64 {
    pub use super::x86_float::*;
    pub use super::x86_int::*;
    pub use super::x86_misc::*;
    pub use super::x86_simd::*;
}

#[cfg(target_arch = "aarch64")]
pub mod aarch64 {
    #[inline]
    pub fn __yield() {
        crate::hint::spin_loop();
    }

    #[inline]
    pub unsafe fn __dmb(_opt: i32) {
        crate::sync::atomic::fence(crate::sync::atomic::Ordering::SeqCst);
    }
}

#[cfg(target_arch = "wasm32")]
pub mod wasm32 {
    #[inline]
    pub const fn unreachable() -> ! {
        unsafe { crate::hint::unreachable_unchecked() }
    }
}
