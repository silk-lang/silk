//! Architecture-specific intrinsics and SIMD/target stubs (`core::arch`).

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
mod x86_simd {
    use crate::clone::Clone;
    use crate::fmt;
    use crate::marker::Copy;
    use crate::mem;
    use crate::ptr;

    /// 128-bit integer vector type (`__m128i`), aligned to 16 bytes.
    #[repr(C, align(16))]
    pub struct __m128i([u8; 16]);

    impl Clone for __m128i {
        #[inline]
        fn clone(&self) -> Self {
            *self
        }
    }

    impl Copy for __m128i {}

    impl fmt::Debug for __m128i {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            let lanes: [i64; 2] = unsafe { mem::transmute(*self) };
            f.debug_tuple("__m128i")
                .field(&lanes[0])
                .field(&lanes[1])
                .finish()
        }
    }

    /// 256-bit integer vector type (`__m256i`), aligned to 32 bytes.
    #[repr(C, align(32))]
    pub struct __m256i([u8; 32]);

    impl Clone for __m256i {
        #[inline]
        fn clone(&self) -> Self {
            *self
        }
    }

    impl Copy for __m256i {}

    impl fmt::Debug for __m256i {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            let lanes: [i64; 4] = unsafe { mem::transmute(*self) };
            f.debug_tuple("__m256i")
                .field(&lanes[0])
                .field(&lanes[1])
                .field(&lanes[2])
                .field(&lanes[3])
                .finish()
        }
    }

    #[inline]
    pub fn _mm_pause() {
        crate::hint::spin_loop();
    }

    #[inline]
    pub unsafe fn _mm_mfence() {
        crate::sync::atomic::fence(crate::sync::atomic::Ordering::SeqCst);
    }

    #[inline]
    pub unsafe fn _mm_sfence() {
        crate::sync::atomic::fence(crate::sync::atomic::Ordering::Release);
    }

    #[inline]
    pub unsafe fn _mm_lfence() {
        crate::sync::atomic::fence(crate::sync::atomic::Ordering::Acquire);
    }

    #[inline]
    pub unsafe fn _mm_setzero_si128() -> __m128i {
        __m128i([0u8; 16])
    }

    #[inline]
    pub unsafe fn _mm_set1_epi8(a: i8) -> __m128i {
        __m128i([a as u8; 16])
    }

    #[inline]
    pub unsafe fn _mm_set1_epi16(a: i16) -> __m128i {
        mem::transmute([a; 8])
    }

    #[inline]
    pub unsafe fn _mm_set1_epi32(a: i32) -> __m128i {
        mem::transmute([a; 4])
    }

    #[inline]
    pub unsafe fn _mm_set1_epi64x(a: i64) -> __m128i {
        mem::transmute([a; 2])
    }

    #[inline]
    pub unsafe fn _mm_load_si128(mem_addr: *const __m128i) -> __m128i {
        ptr::read(mem_addr)
    }

    #[inline]
    pub unsafe fn _mm_loadu_si128(mem_addr: *const __m128i) -> __m128i {
        ptr::read_unaligned(mem_addr)
    }

    #[inline]
    pub unsafe fn _mm_store_si128(mem_addr: *mut __m128i, a: __m128i) {
        ptr::write(mem_addr, a);
    }

    #[inline]
    pub unsafe fn _mm_storeu_si128(mem_addr: *mut __m128i, a: __m128i) {
        ptr::write_unaligned(mem_addr, a);
    }

    #[inline]
    pub unsafe fn _mm_cmpeq_epi8(a: __m128i, b: __m128i) -> __m128i {
        let mut out = [0u8; 16];
        let mut i = 0;
        while i < 16 {
            if a.0[i] == b.0[i] {
                out[i] = 0xff;
            }
            i += 1;
        }
        __m128i(out)
    }

    #[inline]
    pub unsafe fn _mm_cmpgt_epi8(a: __m128i, b: __m128i) -> __m128i {
        let mut out = [0u8; 16];
        let mut i = 0;
        while i < 16 {
            if (a.0[i] as i8) > (b.0[i] as i8) {
                out[i] = 0xff;
            }
            i += 1;
        }
        __m128i(out)
    }

    #[inline]
    pub unsafe fn _mm_cmplt_epi8(a: __m128i, b: __m128i) -> __m128i {
        _mm_cmpgt_epi8(b, a)
    }

    #[inline]
    pub unsafe fn _mm_movemask_epi8(a: __m128i) -> i32 {
        let mut mask = 0u32;
        let mut i = 0;
        while i < 16 {
            if (a.0[i] & 0x80) != 0 {
                mask |= 1u32 << i;
            }
            i += 1;
        }
        mask as i32
    }

    #[inline]
    pub unsafe fn _mm_and_si128(a: __m128i, b: __m128i) -> __m128i {
        let mut out = [0u8; 16];
        let mut i = 0;
        while i < 16 {
            out[i] = a.0[i] & b.0[i];
            i += 1;
        }
        __m128i(out)
    }

    #[inline]
    pub unsafe fn _mm_or_si128(a: __m128i, b: __m128i) -> __m128i {
        let mut out = [0u8; 16];
        let mut i = 0;
        while i < 16 {
            out[i] = a.0[i] | b.0[i];
            i += 1;
        }
        __m128i(out)
    }

    #[inline]
    pub unsafe fn _mm_xor_si128(a: __m128i, b: __m128i) -> __m128i {
        let mut out = [0u8; 16];
        let mut i = 0;
        while i < 16 {
            out[i] = a.0[i] ^ b.0[i];
            i += 1;
        }
        __m128i(out)
    }

    #[inline]
    pub unsafe fn _mm_andnot_si128(a: __m128i, b: __m128i) -> __m128i {
        let mut out = [0u8; 16];
        let mut i = 0;
        while i < 16 {
            out[i] = (!a.0[i]) & b.0[i];
            i += 1;
        }
        __m128i(out)
    }

    #[inline]
    pub unsafe fn _mm_add_epi8(a: __m128i, b: __m128i) -> __m128i {
        let mut out = [0u8; 16];
        let mut i = 0;
        while i < 16 {
            out[i] = a.0[i].wrapping_add(b.0[i]);
            i += 1;
        }
        __m128i(out)
    }

    #[inline]
    pub unsafe fn _mm_sub_epi8(a: __m128i, b: __m128i) -> __m128i {
        let mut out = [0u8; 16];
        let mut i = 0;
        while i < 16 {
            out[i] = a.0[i].wrapping_sub(b.0[i]);
            i += 1;
        }
        __m128i(out)
    }

    #[inline]
    pub unsafe fn _mm256_setzero_si256() -> __m256i {
        __m256i([0u8; 32])
    }

    #[inline]
    pub unsafe fn _mm256_set1_epi8(a: i8) -> __m256i {
        __m256i([a as u8; 32])
    }

    #[inline]
    pub unsafe fn _mm256_set1_epi32(a: i32) -> __m256i {
        mem::transmute([a; 8])
    }

    #[inline]
    pub unsafe fn _mm256_set1_epi64x(a: i64) -> __m256i {
        mem::transmute([a; 4])
    }

    #[inline]
    pub unsafe fn _mm256_load_si256(mem_addr: *const __m256i) -> __m256i {
        ptr::read(mem_addr)
    }

    #[inline]
    pub unsafe fn _mm256_loadu_si256(mem_addr: *const __m256i) -> __m256i {
        ptr::read_unaligned(mem_addr)
    }

    #[inline]
    pub unsafe fn _mm256_store_si256(mem_addr: *mut __m256i, a: __m256i) {
        ptr::write(mem_addr, a);
    }

    #[inline]
    pub unsafe fn _mm256_storeu_si256(mem_addr: *mut __m256i, a: __m256i) {
        ptr::write_unaligned(mem_addr, a);
    }

    #[inline]
    pub unsafe fn _mm256_cmpeq_epi8(a: __m256i, b: __m256i) -> __m256i {
        let mut out = [0u8; 32];
        let mut i = 0;
        while i < 32 {
            if a.0[i] == b.0[i] {
                out[i] = 0xff;
            }
            i += 1;
        }
        __m256i(out)
    }

    #[inline]
    pub unsafe fn _mm256_cmpgt_epi8(a: __m256i, b: __m256i) -> __m256i {
        let mut out = [0u8; 32];
        let mut i = 0;
        while i < 32 {
            if (a.0[i] as i8) > (b.0[i] as i8) {
                out[i] = 0xff;
            }
            i += 1;
        }
        __m256i(out)
    }

    #[inline]
    pub unsafe fn _mm256_movemask_epi8(a: __m256i) -> i32 {
        let mut mask = 0u32;
        let mut i = 0;
        while i < 32 {
            if (a.0[i] & 0x80) != 0 {
                mask |= 1u32 << i;
            }
            i += 1;
        }
        mask as i32
    }

    #[inline]
    pub unsafe fn _mm256_and_si256(a: __m256i, b: __m256i) -> __m256i {
        let mut out = [0u8; 32];
        let mut i = 0;
        while i < 32 {
            out[i] = a.0[i] & b.0[i];
            i += 1;
        }
        __m256i(out)
    }

    #[inline]
    pub unsafe fn _mm256_or_si256(a: __m256i, b: __m256i) -> __m256i {
        let mut out = [0u8; 32];
        let mut i = 0;
        while i < 32 {
            out[i] = a.0[i] | b.0[i];
            i += 1;
        }
        __m256i(out)
    }

    #[inline]
    pub unsafe fn _mm256_xor_si256(a: __m256i, b: __m256i) -> __m256i {
        let mut out = [0u8; 32];
        let mut i = 0;
        while i < 32 {
            out[i] = a.0[i] ^ b.0[i];
            i += 1;
        }
        __m256i(out)
    }

    #[inline]
    pub unsafe fn _mm256_andnot_si256(a: __m256i, b: __m256i) -> __m256i {
        let mut out = [0u8; 32];
        let mut i = 0;
        while i < 32 {
            out[i] = (!a.0[i]) & b.0[i];
            i += 1;
        }
        __m256i(out)
    }

    #[inline]
    pub unsafe fn _mm256_add_epi8(a: __m256i, b: __m256i) -> __m256i {
        let mut out = [0u8; 32];
        let mut i = 0;
        while i < 32 {
            out[i] = a.0[i].wrapping_add(b.0[i]);
            i += 1;
        }
        __m256i(out)
    }

    #[inline]
    pub unsafe fn _mm256_sub_epi8(a: __m256i, b: __m256i) -> __m256i {
        let mut out = [0u8; 32];
        let mut i = 0;
        while i < 32 {
            out[i] = a.0[i].wrapping_sub(b.0[i]);
            i += 1;
        }
        __m256i(out)
    }

    #[inline]
    pub unsafe fn _mm256_castsi256_si128(a: __m256i) -> __m128i {
        let mut out = [0u8; 16];
        let mut i = 0;
        while i < 16 {
            out[i] = a.0[i];
            i += 1;
        }
        __m128i(out)
    }

    #[inline]
    pub unsafe fn _mm256_castsi128_si256(a: __m128i) -> __m256i {
        let mut out = [0u8; 32];
        let mut i = 0;
        while i < 16 {
            out[i] = a.0[i];
            i += 1;
        }
        __m256i(out)
    }
}

#[cfg(target_arch = "x86")]
pub mod x86 {
    pub use super::x86_simd::*;
}

#[cfg(target_arch = "x86_64")]
pub mod x86_64 {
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
    pub fn unreachable() -> ! {
        unsafe { crate::hint::unreachable_unchecked() }
    }
}
