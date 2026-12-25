pub use core::arch::*;

#[cfg(all(any(target_arch = "x86", target_arch = "x86_64"), silk_rustc))]
pub use crate::is_x86_feature_detected;

/// What `is_x86_feature_detected!` asks: a bit of what `cpuid` reports, as the C library keeps it,
/// for the features that the operating system enabled. `leaf` numbers the leaves as glibc does.
#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
#[doc(hidden)]
pub fn __x86_feature(leaf: u32, register: usize, bit: u32) -> bool {
    use crate::sync::atomic::{AtomicUsize, Ordering};
    use crate::sys::unix::dlsym;

    // 1 stands for a C library without the function.
    static LOOKUP: AtomicUsize = AtomicUsize::new(0);
    let mut f = LOOKUP.load(Ordering::Relaxed);
    if f == 0 {
        f = unsafe { dlsym(core::ptr::null_mut(), c"__x86_get_cpuid_feature_leaf".as_ptr()) } as usize;
        if f == 0 {
            f = 1;
        }
        LOOKUP.store(f, Ordering::Relaxed);
    }
    if f == 1 {
        return false;
    }
    // The registers eax, ebx, ecx and edx: first what the processor has, then what is active.
    let lookup: extern "C" fn(u32) -> *const [u32; 8] = unsafe { core::mem::transmute(f) };
    let words = lookup(leaf);
    !words.is_null() && unsafe { (*words)[4 + register] } >> bit & 1 != 0
}

macro_rules! x86_features {
    ($d:tt $($name:tt $leaf:literal $register:literal $bit:literal;)*) => {
        /// Whether the processor that runs the program has a feature.
        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        #[macro_export]
        macro_rules! is_x86_feature_detected {
            $(($name $d(,)?) => {
                $crate::cfg!(target_feature = $name) || $crate::arch::__x86_feature($leaf, $register, $bit)
            };)*
            ($d t:tt $d(,)?) => {
                $crate::compile_error!($crate::concat!("unknown x86 target feature: ", $d t))
            };
        }
    };
}

x86_features! { $
    "sse3" 0 2 0;
    "pclmulqdq" 0 2 1;
    "ssse3" 0 2 9;
    "fma" 0 2 12;
    "cmpxchg16b" 0 2 13;
    "sse4.1" 0 2 19;
    "sse4.2" 0 2 20;
    "movbe" 0 2 22;
    "popcnt" 0 2 23;
    "aes" 0 2 25;
    "xsave" 0 2 26;
    "avx" 0 2 28;
    "f16c" 0 2 29;
    "rdrand" 0 2 30;
    "tsc" 0 3 4;
    "fxsr" 0 3 24;
    "sse" 0 3 25;
    "sse2" 0 3 26;
    "bmi1" 1 1 3;
    "avx2" 1 1 5;
    "bmi2" 1 1 8;
    "rtm" 1 1 11;
    "avx512f" 1 1 16;
    "avx512dq" 1 1 17;
    "rdseed" 1 1 18;
    "adx" 1 1 19;
    "avx512ifma" 1 1 21;
    "avx512cd" 1 1 28;
    "sha" 1 1 29;
    "avx512bw" 1 1 30;
    "avx512vl" 1 1 31;
    "avx512vbmi" 1 2 1;
    "avx512vbmi2" 1 2 6;
    "gfni" 1 2 8;
    "vaes" 1 2 9;
    "vpclmulqdq" 1 2 10;
    "avx512vnni" 1 2 11;
    "avx512bitalg" 1 2 12;
    "avx512vpopcntdq" 1 2 14;
    "avx512vp2intersect" 1 3 8;
    "avx512fp16" 1 3 23;
    "lahfsahf" 2 2 0;
    "lzcnt" 2 2 5;
    "abm" 2 2 5;
    "sse4a" 2 2 6;
    "tbm" 2 2 21;
    "xsaveopt" 3 0 0;
    "xsavec" 3 0 1;
    "xsaves" 3 0 3;
    "avxvnni" 6 0 4;
    "avx512bf16" 6 0 5;
}
