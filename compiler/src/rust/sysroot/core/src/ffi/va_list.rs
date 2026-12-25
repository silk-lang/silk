//! The variable arguments of a C function.

use crate::clone::Clone;
use crate::ffi::c_void;
use crate::fmt;
use crate::marker::{Copy, PhantomData, Sized};
use crate::ops::Drop;

#[cfg(all(target_arch = "x86_64", not(target_os = "uefi"), not(windows)))]
mod imp {
    use super::*;

    #[repr(C)]
    #[derive(Debug, Clone, Copy)]
    pub struct VaListInner {
        gp_offset: i32,
        fp_offset: i32,
        overflow_arg_area: *const c_void,
        reg_save_area: *const c_void,
    }

    /// The save area holds the 6 integer registers and then the 8 vector registers of 16 bytes.
    impl VaListInner {
        pub unsafe fn next(&mut self, class: Class) -> *const c_void {
            let (offset, end, step) = match class {
                Class::Integer => (&mut self.gp_offset, 48, 8),
                Class::Float => (&mut self.fp_offset, 176, 16),
            };
            if *offset < end {
                let at = self.reg_save_area.byte_add(*offset as usize);
                *offset += step;
                return at;
            }
            let at = self.overflow_arg_area;
            self.overflow_arg_area = at.byte_add(8);
            at
        }
    }
}

#[cfg(all(target_arch = "aarch64", not(target_vendor = "apple"), not(target_os = "uefi"), not(windows)))]
mod imp {
    use super::*;

    #[repr(C)]
    #[derive(Debug, Clone, Copy)]
    pub struct VaListInner {
        stack: *const c_void,
        gr_top: *const c_void,
        vr_top: *const c_void,
        gr_offs: i32,
        vr_offs: i32,
    }

    /// The offsets are negative while arguments are left in the save areas, which end at the tops.
    impl VaListInner {
        pub unsafe fn next(&mut self, class: Class) -> *const c_void {
            let (offset, top, step) = match class {
                Class::Integer => (&mut self.gr_offs, self.gr_top, 8),
                Class::Float => (&mut self.vr_offs, self.vr_top, 16),
            };
            if *offset < 0 {
                let at = top.byte_offset(*offset as isize);
                *offset += step;
                return at;
            }
            let at = self.stack;
            self.stack = at.byte_add(8);
            at
        }
    }
}

#[cfg(not(any(
    all(target_arch = "x86_64", not(target_os = "uefi"), not(windows)),
    all(target_arch = "aarch64", not(target_vendor = "apple"), not(target_os = "uefi"), not(windows)),
)))]
mod imp {
    use super::*;

    #[repr(transparent)]
    #[derive(Debug, Clone, Copy)]
    pub struct VaListInner {
        ptr: *const c_void,
    }

    impl VaListInner {
        pub unsafe fn next(&mut self, class: Class) -> *const c_void {
            // 64-bit targets have slots of 8 bytes, the others slots of 4 where a double is aligned.
            let size = match class {
                Class::Float => 8,
                Class::Integer => crate::mem::size_of::<usize>(),
            };
            let at = self.ptr.byte_add(self.ptr.align_offset(size));
            self.ptr = at.byte_add(size);
            at
        }
    }
}

use imp::VaListInner;

/// The registers that an argument is passed in.
#[doc(hidden)]
#[derive(Clone, Copy)]
pub enum Class {
    Integer,
    Float,
}

/// A variable argument list, compatible with `va_list` in C.
#[repr(transparent)]
#[lang = "va_list"]
pub struct VaList<'a> {
    inner: VaListInner,
    _marker: PhantomData<&'a ()>,
}

impl fmt::Debug for VaList<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("VaList").field(&self.inner).finish()
    }
}

impl<'f> Clone for VaList<'f> {
    /// A second position in the same list, like `va_copy` in C.
    #[inline]
    fn clone(&self) -> Self {
        VaList { inner: self.inner, _marker: PhantomData }
    }
}

impl<'f> Drop for VaList<'f> {
    #[inline]
    fn drop(&mut self) {}
}

/// Types that `VaList::next_arg` reads: the ones that C does not promote to a larger type.
#[lang = "va_arg_safe"]
pub unsafe trait VaArgSafe: Sized {
    #[doc(hidden)]
    const CLASS: Class;
}

macro_rules! va_arg_safe {
    ($($ty:ty)*) => {$(
        unsafe impl VaArgSafe for $ty {
            const CLASS: Class = Class::Integer;
        }
    )*};
}
va_arg_safe! { i32 i64 isize u32 u64 usize }

unsafe impl VaArgSafe for f64 {
    const CLASS: Class = Class::Float;
}
unsafe impl<T> VaArgSafe for *const T {
    const CLASS: Class = Class::Integer;
}
unsafe impl<T> VaArgSafe for *mut T {
    const CLASS: Class = Class::Integer;
}

impl<'f> VaList<'f> {
    /// Reads the next argument, like `va_arg` in C.
    ///
    /// # Safety
    ///
    /// There must be another argument, and its type must be compatible with `T`.
    #[inline]
    pub unsafe fn next_arg<T: VaArgSafe>(&mut self) -> T {
        // A 64-bit integer of a 32-bit target takes the room of a double.
        let class = if crate::mem::size_of::<T>() > crate::mem::size_of::<usize>() { Class::Float } else { T::CLASS };
        (self.inner.next(class) as *const T).read()
    }
}
