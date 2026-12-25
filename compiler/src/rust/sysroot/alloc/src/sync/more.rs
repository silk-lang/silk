//! `Arc` functions and conversions that build on the basic ones.

use core::clone::CloneToUninit;
use core::ffi::CStr;
use core::iter::FromIterator;
use core::mem::{ManuallyDrop, MaybeUninit};
use core::pin::Pin;
use core::ptr::{self, NonNull};
use core::sync::atomic::{AtomicUsize, Ordering};

use super::{Arc, ArcInner, Weak};
use crate::alloc::{handle_alloc_error, Layout};
use crate::borrow::{Cow, ToOwned};
use crate::boxed::Box;
use crate::vec::Vec;

/// Memory for the counts and `len` values, with both counts at one.
unsafe fn allocate_slice<T>(len: usize, zeroed: bool) -> Arc<[MaybeUninit<T>]> {
    let header = Layout::new::<ArcInner<[T; 0]>>();
    let values = Layout::array::<T>(len).expect("capacity overflow");
    let layout = header.extend(values).expect("capacity overflow").0.pad_to_align();
    let memory = if zeroed { crate::alloc::alloc_zeroed(layout) } else { crate::alloc::alloc(layout) };
    let memory = NonNull::new(memory).unwrap_or_else(|| handle_alloc_error(layout));
    let inner = NonNull::slice_from_raw_parts(memory, len).as_ptr() as *mut ArcInner<[MaybeUninit<T>]>;
    ptr::write(&raw mut (*inner).strong, AtomicUsize::new(1));
    ptr::write(&raw mut (*inner).weak, AtomicUsize::new(1));
    Arc::from_inner(NonNull::new_unchecked(inner))
}

impl<T> Arc<T> {
    /// A value that `data_fn` makes with a weak pointer to its own place, which cannot be upgraded yet.
    pub fn new_cyclic<F: FnOnce(&Weak<T>) -> T>(data_fn: F) -> Arc<T> {
        let inner = Box::new(ArcInner {
            strong: AtomicUsize::new(0),
            weak: AtomicUsize::new(1),
            data: ManuallyDrop::new(MaybeUninit::<T>::uninit()),
        });
        let inner = unsafe { NonNull::new_unchecked(Box::into_raw(inner) as *mut ArcInner<T>) };
        let weak = Weak { ptr: inner };
        let value = data_fn(&weak);
        unsafe {
            ptr::write(&raw mut (*inner.as_ptr()).data, ManuallyDrop::new(value));
            (*inner.as_ptr()).strong.fetch_add(1, Ordering::Release);
            // The strong pointers together own this weak one.
            core::mem::forget(weak);
            Arc::from_inner(inner)
        }
    }

    /// The result of `f` for the value.
    pub fn map<U>(this: Self, f: impl FnOnce(&T) -> U) -> Arc<U> {
        Arc::new(f(&this))
    }
}

impl<T: Clone> Arc<T> {
    /// The value if this is the only pointer to it, else a copy.
    #[inline]
    pub fn unwrap_or_clone(this: Self) -> T {
        Arc::try_unwrap(this).unwrap_or_else(|this| (*this).clone())
    }
}

impl<T> Arc<[T]> {
    /// Memory for `len` values.
    pub fn new_uninit_slice(len: usize) -> Arc<[MaybeUninit<T>]> {
        unsafe { allocate_slice(len, false) }
    }

    /// Memory for `len` values, filled with zero bytes.
    pub fn new_zeroed_slice(len: usize) -> Arc<[MaybeUninit<T>]> {
        unsafe { allocate_slice(len, true) }
    }
}

impl<T> Arc<[MaybeUninit<T>]> {
    /// The same slice, whose values must all have been written.
    #[inline]
    pub unsafe fn assume_init(self) -> Arc<[T]> {
        Arc::from_raw(Arc::into_raw(self) as *const [T])
    }
}

impl<T: ?Sized> Arc<T> {
    /// The value for writing, whatever other pointers there are.
    #[inline]
    unsafe fn value_mut(this: &mut Self) -> &mut T {
        &mut *(&raw mut (*this.ptr.as_ptr()).data as *mut T)
    }
}

/// Memory for a value of the size of `value` with new counts, both at one.
unsafe fn allocate_for<T: ?Sized>(value: *const T) -> *mut ArcInner<T> {
    let header = Layout::new::<ArcInner<()>>();
    let layout = header.extend(Layout::for_value(&*value)).expect("capacity overflow").0.pad_to_align();
    let memory = crate::alloc::alloc(layout);
    if memory.is_null() {
        handle_alloc_error(layout);
    }
    // The new pointer keeps the length or the vtable of the old one.
    let inner = super::set_data_ptr(value as *mut ArcInner<T>, memory);
    ptr::write(&raw mut (*inner).strong, AtomicUsize::new(1));
    ptr::write(&raw mut (*inner).weak, AtomicUsize::new(1));
    inner
}

impl<T: ?Sized + CloneToUninit> Arc<T> {
    /// The value for writing, copied first unless this is the only pointer to it.
    pub fn make_mut(this: &mut Self) -> &mut T {
        if this.inner().strong.compare_exchange(1, 0, Ordering::Acquire, Ordering::Relaxed).is_err() {
            unsafe {
                let inner = allocate_for(&**this);
                (**this).clone_to_uninit(&raw mut (*inner).data as *mut u8);
                *this = Arc::from_inner(NonNull::new_unchecked(inner));
            }
        } else if this.inner().weak.load(Ordering::Relaxed) != 1 {
            // The weak pointers keep the counts, the value moves.
            unsafe {
                let weak = Weak { ptr: this.ptr };
                let inner = allocate_for(&**this);
                let size = core::mem::size_of_val(&**this);
                ptr::copy_nonoverlapping(Arc::as_ptr(this) as *const u8, &raw mut (*inner).data as *mut u8, size);
                ptr::write(this, Arc::from_inner(NonNull::new_unchecked(inner)));
                drop(weak);
            }
        } else {
            this.inner().strong.store(1, Ordering::Release);
        }
        unsafe { Arc::value_mut(this) }
    }
}

impl<T: Default> Default for Pin<Arc<T>> {
    #[inline]
    fn default() -> Self {
        Arc::pin(T::default())
    }
}

impl Default for Arc<str> {
    #[inline]
    fn default() -> Self {
        Arc::from("")
    }
}

impl<T> Default for Arc<[T]> {
    #[inline]
    fn default() -> Self {
        Arc::from([])
    }
}

impl Default for Arc<CStr> {
    #[inline]
    fn default() -> Self {
        Arc::from(<&CStr>::default())
    }
}

impl<T, const N: usize> From<[T; N]> for Arc<[T]> {
    #[inline]
    fn from(v: [T; N]) -> Self {
        Arc::<[T; N]>::new(v)
    }
}

impl<T: Clone> From<&mut [T]> for Arc<[T]> {
    #[inline]
    fn from(v: &mut [T]) -> Self {
        Arc::from(&*v)
    }
}

impl From<&mut str> for Arc<str> {
    #[inline]
    fn from(v: &mut str) -> Self {
        Arc::from(&*v)
    }
}

impl<T: ?Sized> From<Box<T>> for Arc<T> {
    fn from(v: Box<T>) -> Self {
        unsafe {
            let size = core::mem::size_of_val(&*v);
            let inner = allocate_for(&*v);
            let value = Box::into_raw(v);
            ptr::copy_nonoverlapping(value as *const u8, &raw mut (*inner).data as *mut u8, size);
            drop(Box::from_raw(value as *mut ManuallyDrop<T>));
            Arc::from_inner(NonNull::new_unchecked(inner))
        }
    }
}

impl<'a, B: ?Sized + ToOwned> From<Cow<'a, B>> for Arc<B>
where
    Arc<B>: From<&'a B> + From<B::Owned>,
{
    #[inline]
    fn from(cow: Cow<'a, B>) -> Arc<B> {
        match cow {
            Cow::Borrowed(s) => Arc::from(s),
            Cow::Owned(s) => Arc::from(s),
        }
    }
}

impl From<Arc<str>> for Arc<[u8]> {
    #[inline]
    fn from(s: Arc<str>) -> Self {
        unsafe { Arc::from_raw(Arc::into_raw(s) as *const [u8]) }
    }
}

impl<T, const N: usize> TryFrom<Arc<[T]>> for Arc<[T; N]> {
    type Error = Arc<[T]>;

    /// The same values as an array, if there are exactly `N`.
    fn try_from(boxed: Arc<[T]>) -> Result<Self, Arc<[T]>> {
        if boxed.len() == N {
            Ok(unsafe { Arc::from_raw(Arc::into_raw(boxed) as *const [T; N]) })
        } else {
            Err(boxed)
        }
    }
}

impl<T> FromIterator<T> for Arc<[T]> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        Arc::from(iter.into_iter().collect::<Vec<T>>())
    }
}

impl<T: core::error::Error + ?Sized> core::error::Error for Arc<T> {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        (**self).source()
    }
    #[allow(deprecated)]
    fn description(&self) -> &str {
        (**self).description()
    }
    #[allow(deprecated)]
    fn cause(&self) -> Option<&dyn core::error::Error> {
        (**self).cause()
    }
}
