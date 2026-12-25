//! `Rc` functions and conversions that build on the basic ones.

use core::cell::Cell;
use core::clone::CloneToUninit;
use core::ffi::CStr;
use core::iter::FromIterator;
use core::mem::{ManuallyDrop, MaybeUninit};
use core::pin::Pin;
use core::ptr::{self, NonNull};

use super::{Rc, RcBox, Weak};
use crate::alloc::{handle_alloc_error, Layout};
use crate::borrow::{Cow, ToOwned};
use crate::boxed::Box;
use crate::vec::Vec;

/// Memory for the counts and `len` values, with both counts at one.
unsafe fn allocate_slice<T>(len: usize, zeroed: bool) -> Rc<[MaybeUninit<T>]> {
    let header = Layout::new::<RcBox<[T; 0]>>();
    let values = Layout::array::<T>(len).expect("capacity overflow");
    let layout = header.extend(values).expect("capacity overflow").0.pad_to_align();
    let memory = if zeroed { crate::alloc::alloc_zeroed(layout) } else { crate::alloc::alloc(layout) };
    let memory = NonNull::new(memory).unwrap_or_else(|| handle_alloc_error(layout));
    let inner = NonNull::slice_from_raw_parts(memory, len).as_ptr() as *mut RcBox<[MaybeUninit<T>]>;
    ptr::write(&raw mut (*inner).strong, Cell::new(1));
    ptr::write(&raw mut (*inner).weak, Cell::new(1));
    Rc::from_inner(NonNull::new_unchecked(inner))
}

impl<T> Rc<T> {
    /// A value that `data_fn` makes with a weak pointer to its own place, which cannot be upgraded yet.
    pub fn new_cyclic<F: FnOnce(&Weak<T>) -> T>(data_fn: F) -> Rc<T> {
        let inner = Box::new(RcBox {
            strong: Cell::new(0),
            weak: Cell::new(1),
            value: ManuallyDrop::new(MaybeUninit::<T>::uninit()),
        });
        let inner = unsafe { NonNull::new_unchecked(Box::into_raw(inner) as *mut RcBox<T>) };
        let weak = Weak { ptr: inner };
        let value = data_fn(&weak);
        unsafe {
            ptr::write(&raw mut (*inner.as_ptr()).value, ManuallyDrop::new(value));
            (*inner.as_ptr()).strong.set(1);
            // The strong pointers together own this weak one.
            core::mem::forget(weak);
            Rc::from_inner(inner)
        }
    }

    /// The result of `f` for the value.
    pub fn map<U>(this: Self, f: impl FnOnce(&T) -> U) -> Rc<U> {
        Rc::new(f(&this))
    }
}

impl<T: Clone> Rc<T> {
    /// The value if this is the only pointer to it, else a copy.
    #[inline]
    pub fn unwrap_or_clone(this: Self) -> T {
        Rc::try_unwrap(this).unwrap_or_else(|this| (*this).clone())
    }
}

impl<T> Rc<[T]> {
    /// Memory for `len` values.
    pub fn new_uninit_slice(len: usize) -> Rc<[MaybeUninit<T>]> {
        unsafe { allocate_slice(len, false) }
    }

    /// Memory for `len` values, filled with zero bytes.
    pub fn new_zeroed_slice(len: usize) -> Rc<[MaybeUninit<T>]> {
        unsafe { allocate_slice(len, true) }
    }
}

impl<T> Rc<[MaybeUninit<T>]> {
    /// The same slice, whose values must all have been written.
    #[inline]
    pub unsafe fn assume_init(self) -> Rc<[T]> {
        Rc::from_raw(Rc::into_raw(self) as *const [T])
    }
}

impl<T: ?Sized> Rc<T> {
    /// The value for writing, whatever other pointers there are.
    #[inline]
    unsafe fn value_mut(this: &mut Self) -> &mut T {
        &mut *(&raw mut (*this.ptr.as_ptr()).value as *mut T)
    }
}

/// Memory for a value of the size of `value` with new counts, both at one.
unsafe fn allocate_for<T: ?Sized>(value: *const T) -> *mut RcBox<T> {
    let header = Layout::new::<RcBox<()>>();
    let layout = header.extend(Layout::for_value(&*value)).expect("capacity overflow").0.pad_to_align();
    let memory = crate::alloc::alloc(layout);
    if memory.is_null() {
        handle_alloc_error(layout);
    }
    // The new pointer keeps the length or the vtable of the old one.
    let inner = super::set_data_ptr(value as *mut RcBox<T>, memory);
    ptr::write(&raw mut (*inner).strong, Cell::new(1));
    ptr::write(&raw mut (*inner).weak, Cell::new(1));
    inner
}

impl<T: ?Sized + CloneToUninit> Rc<T> {
    /// The value for writing, copied first unless this is the only pointer to it.
    pub fn make_mut(this: &mut Self) -> &mut T {
        if Rc::strong_count(this) != 1 {
            unsafe {
                let inner = allocate_for(&**this);
                (**this).clone_to_uninit(&raw mut (*inner).value as *mut u8);
                *this = Rc::from_inner(NonNull::new_unchecked(inner));
            }
        } else if Rc::weak_count(this) != 0 {
            // The weak pointers keep the counts, the value moves.
            unsafe {
                let inner = allocate_for(&**this);
                let size = core::mem::size_of_val(&**this);
                ptr::copy_nonoverlapping(Rc::as_ptr(this) as *const u8, &raw mut (*inner).value as *mut u8, size);
                let old = this.ptr;
                (*old.as_ptr()).strong.set(0);
                drop(Weak { ptr: old });
                ptr::write(this, Rc::from_inner(NonNull::new_unchecked(inner)));
            }
        }
        unsafe { Rc::value_mut(this) }
    }
}

impl<T: Default> Default for Pin<Rc<T>> {
    #[inline]
    fn default() -> Self {
        Rc::pin(T::default())
    }
}

impl Default for Rc<str> {
    #[inline]
    fn default() -> Self {
        Rc::from("")
    }
}

impl<T> Default for Rc<[T]> {
    #[inline]
    fn default() -> Self {
        Rc::from([])
    }
}

impl Default for Rc<CStr> {
    #[inline]
    fn default() -> Self {
        Rc::from(<&CStr>::default())
    }
}

impl<T, const N: usize> From<[T; N]> for Rc<[T]> {
    #[inline]
    fn from(v: [T; N]) -> Self {
        Rc::<[T; N]>::new(v)
    }
}

impl<T: Clone> From<&mut [T]> for Rc<[T]> {
    #[inline]
    fn from(v: &mut [T]) -> Self {
        Rc::from(&*v)
    }
}

impl From<&mut str> for Rc<str> {
    #[inline]
    fn from(v: &mut str) -> Self {
        Rc::from(&*v)
    }
}

impl<T: ?Sized> From<Box<T>> for Rc<T> {
    fn from(v: Box<T>) -> Self {
        unsafe {
            let size = core::mem::size_of_val(&*v);
            let inner = allocate_for(&*v);
            let value = Box::into_raw(v);
            ptr::copy_nonoverlapping(value as *const u8, &raw mut (*inner).value as *mut u8, size);
            drop(Box::from_raw(value as *mut ManuallyDrop<T>));
            Rc::from_inner(NonNull::new_unchecked(inner))
        }
    }
}

impl<'a, B: ?Sized + ToOwned> From<Cow<'a, B>> for Rc<B>
where
    Rc<B>: From<&'a B> + From<B::Owned>,
{
    #[inline]
    fn from(cow: Cow<'a, B>) -> Rc<B> {
        match cow {
            Cow::Borrowed(s) => Rc::from(s),
            Cow::Owned(s) => Rc::from(s),
        }
    }
}

impl From<Rc<str>> for Rc<[u8]> {
    #[inline]
    fn from(s: Rc<str>) -> Self {
        unsafe { Rc::from_raw(Rc::into_raw(s) as *const [u8]) }
    }
}

impl<T, const N: usize> TryFrom<Rc<[T]>> for Rc<[T; N]> {
    type Error = Rc<[T]>;

    /// The same values as an array, if there are exactly `N`.
    fn try_from(boxed: Rc<[T]>) -> Result<Self, Rc<[T]>> {
        if boxed.len() == N {
            Ok(unsafe { Rc::from_raw(Rc::into_raw(boxed) as *const [T; N]) })
        } else {
            Err(boxed)
        }
    }
}

impl<T> FromIterator<T> for Rc<[T]> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        Rc::from(iter.into_iter().collect::<Vec<T>>())
    }
}
