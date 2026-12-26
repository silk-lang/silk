//! Compiler intrinsics interface for `silk_rustc` and portable shims for `rustc` testing.

#[cfg(silk_rustc)]
extern "rust-intrinsic" {
    pub fn abort() -> !;
    pub fn unreachable() -> !;
    pub fn assume(b: bool);
    pub fn likely(b: bool) -> bool;
    pub fn unlikely(b: bool) -> bool;
    pub fn black_box<T>(dummy: T) -> T;
    /// Whether the crate that instantiates the caller checks arithmetic overflow.
    pub fn overflow_checks() -> bool;
    pub fn spin_loop_hint();
    /// Runs the instructions of an `asm!` call. `text` must be a literal, as the compiler writes it.
    /// `values` are the `const` operands and `symbols` references to what the `sym` operands name.
    pub fn inline_asm<const N: usize, S>(text: &'static str, slots: *mut u128, values: [i128; N], symbols: S);
    /// The body of a naked function.
    pub fn naked_asm<const N: usize, S>(text: &'static str, values: [i128; N], symbols: S) -> !;
    /// The variable arguments of the function that calls it, with the lifetime of a local of that function.
    pub fn va_start<'f>(frame: &'f ()) -> crate::ffi::VaList<'f>;
    pub fn caller_location() -> &'static crate::panic::Location<'static>;

    pub fn size_of<T>() -> usize;
    pub fn min_align_of<T>() -> usize;
    pub fn size_of_val<T: ?Sized>(val: *const T) -> usize;
    pub fn min_align_of_val<T: ?Sized>(val: *const T) -> usize;
    pub fn needs_drop<T: ?Sized>() -> bool;
    pub fn type_id<T: ?Sized + 'static>() -> u128;
    pub fn type_name<T: ?Sized>() -> &'static str;
    pub fn discriminant_value<T>(v: &T) -> <T as crate::marker::DiscriminantKind>::Discriminant;

    pub fn transmute<Src, Dst>(src: Src) -> Dst;
    pub fn transmute_unchecked<Src, Dst>(src: Src) -> Dst;

    pub fn copy<T>(src: *const T, dst: *mut T, count: usize);
    pub fn copy_nonoverlapping<T>(src: *const T, dst: *mut T, count: usize);
    pub fn write_bytes<T>(dst: *mut T, val: u8, count: usize);

    pub fn volatile_load<T>(src: *const T) -> T;
    pub fn volatile_store<T>(dst: *mut T, val: T);
    pub fn read_via_copy<T>(ptr: *const T) -> T;
    pub fn write_via_move<T>(ptr: *mut T, value: T);
    pub fn unaligned_volatile_load<T>(src: *const T) -> T;
    pub fn unaligned_volatile_store<T>(dst: *mut T, val: T);

    pub fn offset<Ptr, Delta>(dst: Ptr, offset: Delta) -> Ptr;
    pub fn arith_offset<T>(dst: *const T, offset: isize) -> *const T;
    pub fn ptr_offset_from<T>(ptr: *const T, base: *const T) -> isize;
    pub fn ptr_offset_from_unsigned<T>(ptr: *const T, base: *const T) -> usize;
    pub fn raw_eq<T>(a: &T, b: &T) -> bool;

    pub fn forget<T>(arg: T);
    pub fn drop_in_place<T: ?Sized>(to_drop: *mut T);

    pub fn ctpop<T>(x: T) -> T;
    pub fn ctlz<T>(x: T) -> T;
    pub fn ctlz_nonzero<T>(x: T) -> T;
    pub fn cttz<T>(x: T) -> T;
    pub fn cttz_nonzero<T>(x: T) -> T;
    pub fn bswap<T>(x: T) -> T;
    pub fn bitreverse<T>(x: T) -> T;
    pub fn rotate_left<T>(x: T, y: T) -> T;
    pub fn rotate_right<T>(x: T, y: T) -> T;

    pub fn add_with_overflow<T>(x: T, y: T) -> (T, bool);
    pub fn sub_with_overflow<T>(x: T, y: T) -> (T, bool);
    pub fn mul_with_overflow<T>(x: T, y: T) -> (T, bool);
    pub fn wrapping_add<T>(a: T, b: T) -> T;
    pub fn wrapping_sub<T>(a: T, b: T) -> T;
    pub fn wrapping_mul<T>(a: T, b: T) -> T;
    pub fn saturating_add<T>(a: T, b: T) -> T;
    pub fn saturating_sub<T>(a: T, b: T) -> T;
    pub fn unchecked_add<T>(a: T, b: T) -> T;
    pub fn unchecked_sub<T>(a: T, b: T) -> T;
    pub fn unchecked_mul<T>(a: T, b: T) -> T;
    pub fn unchecked_div<T>(a: T, b: T) -> T;
    pub fn unchecked_rem<T>(a: T, b: T) -> T;
    pub fn unchecked_shl<T>(a: T, b: T) -> T;
    pub fn unchecked_shr<T>(a: T, b: T) -> T;
    pub fn exact_div<T>(a: T, b: T) -> T;

    pub fn sqrtf32(x: f32) -> f32;
    pub fn sqrtf64(x: f64) -> f64;
    pub fn fabsf32(x: f32) -> f32;
    pub fn fabsf64(x: f64) -> f64;
    pub fn floorf32(x: f32) -> f32;
    pub fn floorf64(x: f64) -> f64;
    pub fn ceilf32(x: f32) -> f32;
    pub fn ceilf64(x: f64) -> f64;
    pub fn truncf32(x: f32) -> f32;
    pub fn truncf64(x: f64) -> f64;
    pub fn roundf32(x: f32) -> f32;
    pub fn roundf64(x: f64) -> f64;
    pub fn round_ties_even_f32(x: f32) -> f32;
    pub fn round_ties_even_f64(x: f64) -> f64;
    pub fn copysignf32(x: f32, y: f32) -> f32;
    pub fn copysignf64(x: f64, y: f64) -> f64;
    pub fn minnumf32(x: f32, y: f32) -> f32;
    pub fn minnumf64(x: f64, y: f64) -> f64;
    pub fn maxnumf32(x: f32, y: f32) -> f32;
    pub fn maxnumf64(x: f64, y: f64) -> f64;
    pub fn powif32(a: f32, x: i32) -> f32;
    pub fn powif64(a: f64, x: i32) -> f64;

    pub fn atomic_load_seqcst<T>(src: *const T) -> T;
    pub fn atomic_load_acquire<T>(src: *const T) -> T;
    pub fn atomic_load_relaxed<T>(src: *const T) -> T;
    pub fn atomic_load_unordered<T>(src: *const T) -> T;

    pub fn atomic_store_seqcst<T>(dst: *mut T, val: T);
    pub fn atomic_store_release<T>(dst: *mut T, val: T);
    pub fn atomic_store_relaxed<T>(dst: *mut T, val: T);
    pub fn atomic_store_unordered<T>(dst: *mut T, val: T);

    pub fn atomic_xchg_seqcst<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_xchg_acquire<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_xchg_release<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_xchg_acqrel<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_xchg_relaxed<T>(dst: *mut T, src: T) -> T;

    pub fn atomic_cxchg_seqcst_seqcst<T>(dst: *mut T, old: T, src: T) -> (T, bool);
    pub fn atomic_cxchg_seqcst_acquire<T>(dst: *mut T, old: T, src: T) -> (T, bool);
    pub fn atomic_cxchg_seqcst_relaxed<T>(dst: *mut T, old: T, src: T) -> (T, bool);
    pub fn atomic_cxchg_acqrel_seqcst<T>(dst: *mut T, old: T, src: T) -> (T, bool);
    pub fn atomic_cxchg_acqrel_acquire<T>(dst: *mut T, old: T, src: T) -> (T, bool);
    pub fn atomic_cxchg_acqrel_relaxed<T>(dst: *mut T, old: T, src: T) -> (T, bool);
    pub fn atomic_cxchg_release_seqcst<T>(dst: *mut T, old: T, src: T) -> (T, bool);
    pub fn atomic_cxchg_release_acquire<T>(dst: *mut T, old: T, src: T) -> (T, bool);
    pub fn atomic_cxchg_release_relaxed<T>(dst: *mut T, old: T, src: T) -> (T, bool);
    pub fn atomic_cxchg_acquire_seqcst<T>(dst: *mut T, old: T, src: T) -> (T, bool);
    pub fn atomic_cxchg_acquire_acquire<T>(dst: *mut T, old: T, src: T) -> (T, bool);
    pub fn atomic_cxchg_acquire_relaxed<T>(dst: *mut T, old: T, src: T) -> (T, bool);
    pub fn atomic_cxchg_relaxed_seqcst<T>(dst: *mut T, old: T, src: T) -> (T, bool);
    pub fn atomic_cxchg_relaxed_acquire<T>(dst: *mut T, old: T, src: T) -> (T, bool);
    pub fn atomic_cxchg_relaxed_relaxed<T>(dst: *mut T, old: T, src: T) -> (T, bool);

    pub fn atomic_cxchgweak_seqcst_seqcst<T>(dst: *mut T, old: T, src: T) -> (T, bool);
    pub fn atomic_cxchgweak_seqcst_acquire<T>(dst: *mut T, old: T, src: T) -> (T, bool);
    pub fn atomic_cxchgweak_seqcst_relaxed<T>(dst: *mut T, old: T, src: T) -> (T, bool);
    pub fn atomic_cxchgweak_acqrel_seqcst<T>(dst: *mut T, old: T, src: T) -> (T, bool);
    pub fn atomic_cxchgweak_acqrel_acquire<T>(dst: *mut T, old: T, src: T) -> (T, bool);
    pub fn atomic_cxchgweak_acqrel_relaxed<T>(dst: *mut T, old: T, src: T) -> (T, bool);
    pub fn atomic_cxchgweak_release_seqcst<T>(dst: *mut T, old: T, src: T) -> (T, bool);
    pub fn atomic_cxchgweak_release_acquire<T>(dst: *mut T, old: T, src: T) -> (T, bool);
    pub fn atomic_cxchgweak_release_relaxed<T>(dst: *mut T, old: T, src: T) -> (T, bool);
    pub fn atomic_cxchgweak_acquire_seqcst<T>(dst: *mut T, old: T, src: T) -> (T, bool);
    pub fn atomic_cxchgweak_acquire_acquire<T>(dst: *mut T, old: T, src: T) -> (T, bool);
    pub fn atomic_cxchgweak_acquire_relaxed<T>(dst: *mut T, old: T, src: T) -> (T, bool);
    pub fn atomic_cxchgweak_relaxed_seqcst<T>(dst: *mut T, old: T, src: T) -> (T, bool);
    pub fn atomic_cxchgweak_relaxed_acquire<T>(dst: *mut T, old: T, src: T) -> (T, bool);
    pub fn atomic_cxchgweak_relaxed_relaxed<T>(dst: *mut T, old: T, src: T) -> (T, bool);

    pub fn atomic_xadd_seqcst<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_xadd_acquire<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_xadd_release<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_xadd_acqrel<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_xadd_relaxed<T>(dst: *mut T, src: T) -> T;

    pub fn atomic_xsub_seqcst<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_xsub_acquire<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_xsub_release<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_xsub_acqrel<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_xsub_relaxed<T>(dst: *mut T, src: T) -> T;

    pub fn atomic_and_seqcst<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_and_acquire<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_and_release<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_and_acqrel<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_and_relaxed<T>(dst: *mut T, src: T) -> T;

    pub fn atomic_nand_seqcst<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_nand_acquire<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_nand_release<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_nand_acqrel<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_nand_relaxed<T>(dst: *mut T, src: T) -> T;

    pub fn atomic_or_seqcst<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_or_acquire<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_or_release<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_or_acqrel<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_or_relaxed<T>(dst: *mut T, src: T) -> T;

    pub fn atomic_xor_seqcst<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_xor_acquire<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_xor_release<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_xor_acqrel<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_xor_relaxed<T>(dst: *mut T, src: T) -> T;

    pub fn atomic_max_seqcst<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_max_acquire<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_max_release<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_max_acqrel<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_max_relaxed<T>(dst: *mut T, src: T) -> T;

    pub fn atomic_min_seqcst<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_min_acquire<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_min_release<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_min_acqrel<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_min_relaxed<T>(dst: *mut T, src: T) -> T;

    pub fn atomic_umax_seqcst<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_umax_acquire<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_umax_release<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_umax_acqrel<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_umax_relaxed<T>(dst: *mut T, src: T) -> T;

    pub fn atomic_umin_seqcst<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_umin_acquire<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_umin_release<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_umin_acqrel<T>(dst: *mut T, src: T) -> T;
    pub fn atomic_umin_relaxed<T>(dst: *mut T, src: T) -> T;

    pub fn atomic_fence_seqcst();
    pub fn atomic_fence_acquire();
    pub fn atomic_fence_release();
    pub fn atomic_fence_acqrel();

    pub fn atomic_singlethreadfence_seqcst();
    pub fn atomic_singlethreadfence_acquire();
    pub fn atomic_singlethreadfence_release();
    pub fn atomic_singlethreadfence_acqrel();
}

#[cfg(not(silk_rustc))]
mod shims {
    #[inline(always)]
    pub const unsafe fn unreachable() -> ! {
        ::core::hint::unreachable_unchecked()
    }

    #[inline(always)]
    pub const unsafe fn assume(b: bool) {
        ::core::hint::assert_unchecked(b);
    }

    #[inline(always)]
    pub const fn likely(b: bool) -> bool {
        b
    }

    #[inline(always)]
    pub const fn unlikely(b: bool) -> bool {
        b
    }

    #[inline(always)]
    pub fn black_box<T>(dummy: T) -> T {
        ::core::hint::black_box(dummy)
    }

    #[inline(always)]
    pub const fn overflow_checks() -> bool {
        cfg!(debug_assertions)
    }

    #[inline(always)]
    pub const fn size_of<T>() -> usize {
        ::core::mem::size_of::<T>()
    }

    #[inline(always)]
    pub const fn min_align_of<T>() -> usize {
        ::core::mem::align_of::<T>()
    }

    #[inline(always)]
    pub const unsafe fn size_of_val<T: ?Sized>(val: *const T) -> usize {
        ::core::mem::size_of_val(&*val)
    }

    #[inline(always)]
    pub unsafe fn min_align_of_val<T: ?Sized>(val: *const T) -> usize {
        ::core::mem::align_of_val(&*val)
    }

    #[inline(always)]
    pub const fn needs_drop<T: ?Sized>() -> bool {
        ::core::mem::needs_drop::<T>()
    }

    #[inline(always)]
    pub fn type_name<T: ?Sized>() -> &'static str {
        ::core::any::type_name::<T>()
    }

    #[inline(always)]
    pub const unsafe fn copy<T>(src: *const T, dst: *mut T, count: usize) {
        ::core::ptr::copy(src, dst, count);
    }

    #[inline(always)]
    pub const unsafe fn copy_nonoverlapping<T>(src: *const T, dst: *mut T, count: usize) {
        ::core::ptr::copy_nonoverlapping(src, dst, count);
    }

    #[inline(always)]
    pub const unsafe fn write_bytes<T>(dst: *mut T, val: u8, count: usize) {
        ::core::ptr::write_bytes(dst, val, count);
    }

    #[inline(always)]
    pub unsafe fn volatile_load<T>(src: *const T) -> T {
        ::core::ptr::read_volatile(src)
    }

    #[inline(always)]
    pub unsafe fn volatile_store<T>(dst: *mut T, val: T) {
        ::core::ptr::write_volatile(dst, val);
    }

    #[inline(always)]
    pub const unsafe fn arith_offset<T>(dst: *const T, offset: isize) -> *const T {
        dst.offset(offset)
    }

    #[inline(always)]
    pub const unsafe fn ptr_offset_from<T>(ptr: *const T, base: *const T) -> isize {
        ptr.offset_from(base)
    }

    #[inline(always)]
    pub const unsafe fn ptr_offset_from_unsigned<T>(ptr: *const T, base: *const T) -> usize {
        ptr.offset_from(base) as usize
    }

    #[inline(always)]
    pub const fn forget<T>(arg: T) {
        ::core::mem::forget(arg);
    }

    #[inline(always)]
    pub unsafe fn drop_in_place<T: ?Sized>(to_drop: *mut T) {
        ::core::ptr::drop_in_place(to_drop);
    }

    #[inline(always)]
    pub const unsafe fn raw_eq<T>(a: &T, b: &T) -> bool {
        let sz = ::core::mem::size_of::<T>();
        let pa = (a as *const T) as *const u8;
        let pb = (b as *const T) as *const u8;
        let mut i = 0;
        while i < sz {
            if *pa.add(i) != *pb.add(i) {
                return false;
            }
            i += 1;
        }
        true
    }

    #[inline(always)]
    pub const unsafe fn transmute<Src, Dst>(src: Src) -> Dst {
        ::core::mem::transmute_copy(&::core::mem::ManuallyDrop::new(src))
    }

    #[inline(always)]
    pub const unsafe fn transmute_unchecked<Src, Dst>(src: Src) -> Dst {
        ::core::mem::transmute_copy(&::core::mem::ManuallyDrop::new(src))
    }
}

#[cfg(not(silk_rustc))]
pub use shims::{
    arith_offset, assume, black_box, copy, copy_nonoverlapping, drop_in_place, forget, likely,
    min_align_of, min_align_of_val, needs_drop, overflow_checks, ptr_offset_from, ptr_offset_from_unsigned, raw_eq,
    size_of, size_of_val, transmute, transmute_unchecked, type_name, unlikely, unreachable,
    volatile_load, volatile_store, write_bytes,
};

#[cfg(not(silk_rustc))]
#[inline(always)]
pub unsafe fn abort() -> ! {
    ::core::panic!("intrinsic abort")
}

/// The bits of an input of `asm!`. The type checker compares `T` with the registers that `place`
/// stands for.
#[inline(always)]
pub fn asm_in<T>(value: T, place: u32) -> u128 {
    let _ = place;
    let value = crate::mem::ManuallyDrop::new(value);
    let mut bits = 0u128;
    let size = crate::mem::size_of::<T>();
    assert!(size <= 16);
    unsafe { crate::ptr::copy_nonoverlapping(&raw const value as *const u8, &raw mut bits as *mut u8, size) };
    bits
}

/// The output of `asm!` that has these bits.
#[inline(always)]
pub fn asm_out<T>(bits: u128, place: u32) -> T {
    let _ = place;
    assert!(crate::mem::size_of::<T>() <= 16);
    unsafe { crate::ptr::read(&raw const bits as *const T) }
}
