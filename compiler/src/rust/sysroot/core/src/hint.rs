//! Compiler optimization and execution hints.

/// Informs the optimizer that this point in execution is unreachable,
/// invoking undefined behavior if it is ever reached.
#[inline(always)]
pub const unsafe fn unreachable_unchecked() -> ! {
    crate::intrinsics::unreachable()
}

/// Signals to the processor that it is inside a busy-wait spin-loop.
#[inline(always)]
pub fn spin_loop() {
    #[cfg(silk_rustc)]
    {
        crate::intrinsics::spin_loop_hint();
    }
    #[cfg(not(silk_rustc))]
    {
        ::core::hint::spin_loop();
    }
}

/// An identity function that hints to the compiler to be maximally pessimistic
/// about what `black_box` could do.
#[inline(always)]
pub const fn black_box<T>(dummy: T) -> T {
    crate::intrinsics::black_box(dummy)
}

/// Marks the path that calls it as unlikely.
#[inline(always)]
pub const fn cold_path() {}

/// Returns `true_val` or `false_val` by `condition`, which is hard to predict.
#[inline(always)]
pub fn select_unpredictable<T>(condition: bool, true_val: T, false_val: T) -> T {
    if condition {
        true_val
    } else {
        false_val
    }
}

/// Makes a soundness-critical assumption visible to the optimizer.
#[inline(always)]
pub const unsafe fn assert_unchecked(cond: bool) {
    if !cond {
        unreachable_unchecked();
    }
}
