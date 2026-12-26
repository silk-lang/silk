use core::any::Any;
use core::borrow::Borrow;
use core::cell::Cell;
use core::cmp::Ordering;
use core::fmt;
use core::hash::{Hash, Hasher};
use core::marker::PhantomData;
use core::mem::{self, ManuallyDrop, MaybeUninit};
use core::ops::Deref;
use core::pin::Pin;
use core::ptr::{self, NonNull};

use crate::alloc::{dealloc, Layout};
use crate::boxed::Box;
use crate::string::String;
use crate::vec::Vec;

mod more;

#[repr(C)]
struct RcBox<T: ?Sized> {
    strong: Cell<usize>,
    weak: Cell<usize>,
    value: ManuallyDrop<T>,
}

pub struct Rc<T: ?Sized> {
    ptr: NonNull<RcBox<T>>,
    phantom: PhantomData<RcBox<T>>,
}

pub struct Weak<T: ?Sized> {
    ptr: NonNull<RcBox<T>>,
}

#[cfg(silk_rustc)]
impl<T: ?Sized + core::marker::Unsize<U>, U: ?Sized> core::ops::CoerceUnsized<Rc<U>> for Rc<T> {}
#[cfg(silk_rustc)]
impl<T: ?Sized + core::marker::Unsize<U>, U: ?Sized> core::ops::DispatchFromDyn<Rc<U>> for Rc<T> {}
#[cfg(silk_rustc)]
impl<T: ?Sized + core::marker::Unsize<U>, U: ?Sized> core::ops::CoerceUnsized<Weak<U>> for Weak<T> {}

#[inline]
fn is_dangling<T: ?Sized>(ptr: *const T) -> bool {
    (ptr as *const () as usize) == usize::MAX
}

#[inline]
fn dangling_rc_box<T>() -> NonNull<RcBox<T>> {
    unsafe { NonNull::new_unchecked(usize::MAX as *mut RcBox<T>) }
}

impl<T: ?Sized> RcBox<T> {
    #[inline]
    fn inc_strong(&self) {
        let strong = self.strong.get();
        if strong == 0 || strong == usize::MAX {
            crate::alloc::handle_alloc_error(Layout::new::<usize>());
        }
        self.strong.set(strong + 1);
    }

    #[inline]
    fn dec_strong(&self) {
        self.strong.set(self.strong.get() - 1);
    }

    #[inline]
    fn inc_weak(&self) {
        let weak = self.weak.get();
        if weak == usize::MAX {
            crate::alloc::handle_alloc_error(Layout::new::<usize>());
        }
        self.weak.set(weak + 1);
    }

    #[inline]
    fn dec_weak(&self) {
        self.weak.set(self.weak.get() - 1);
    }
}

impl<T> Rc<T> {
    #[inline]
    pub fn new(value: T) -> Rc<T> {
        let boxed = Box::new(RcBox {
            strong: Cell::new(1),
            weak: Cell::new(1),
            value: ManuallyDrop::new(value),
        });
        unsafe { Self::from_inner(NonNull::new_unchecked(Box::into_raw(boxed))) }
    }

    #[inline]
    pub fn new_uninit() -> Rc<MaybeUninit<T>> {
        let boxed = Box::new(RcBox {
            strong: Cell::new(1),
            weak: Cell::new(1),
            value: ManuallyDrop::new(MaybeUninit::uninit()),
        });
        unsafe { Rc::from_inner(NonNull::new_unchecked(Box::into_raw(boxed))) }
    }

    #[inline]
    pub fn new_zeroed() -> Rc<MaybeUninit<T>> {
        let boxed = Box::new(RcBox {
            strong: Cell::new(1),
            weak: Cell::new(1),
            value: ManuallyDrop::new(MaybeUninit::zeroed()),
        });
        unsafe { Rc::from_inner(NonNull::new_unchecked(Box::into_raw(boxed))) }
    }

    #[inline]
    pub fn pin(value: T) -> Pin<Rc<T>> {
        unsafe { Pin::new_unchecked(Self::new(value)) }
    }

    #[inline]
    pub fn try_unwrap(this: Self) -> Result<T, Self> {
        if Self::strong_count(&this) == 1 {
            let this = ManuallyDrop::new(this);
            unsafe {
                let val = ptr::read(&*this.inner().value);
                this.inner().strong.set(0);
                let _weak = Weak { ptr: this.ptr };
                Ok(val)
            }
        } else {
            Err(this)
        }
    }

    #[inline]
    pub fn into_inner(this: Self) -> Option<T> {
        Self::try_unwrap(this).ok()
    }
}

impl<T> Rc<MaybeUninit<T>> {
    #[inline]
    pub unsafe fn assume_init(self) -> Rc<T> {
        let raw = Rc::into_raw(self);
        unsafe { Rc::from_raw(raw as *const T) }
    }
}

impl<T: ?Sized> Rc<T> {
    #[inline]
    unsafe fn from_inner(ptr: NonNull<RcBox<T>>) -> Self {
        Self {
            ptr,
            phantom: PhantomData,
        }
    }

    #[inline]
    fn inner(&self) -> &RcBox<T> {
        unsafe { self.ptr.as_ref() }
    }

    #[inline]
    pub fn as_ptr(this: &Self) -> *const T {
        unsafe { &*(*this.ptr.as_ptr()).value as *const T }
    }

    #[inline]
    pub fn into_raw(this: Self) -> *const T {
        let ptr = Self::as_ptr(&this);
        mem::forget(this);
        ptr
    }

    #[inline]
    pub unsafe fn from_raw(ptr: *const T) -> Self {
        unsafe {
            let dummy_ptr: *mut RcBox<T> = *(&ptr as *const *const T as *const *mut RcBox<T>);
            let offset = data_offset(dummy_ptr);
            let rc_ptr = set_data_ptr(dummy_ptr, (ptr as *mut u8).sub(offset));
            Self::from_inner(NonNull::new_unchecked(rc_ptr))
        }
    }

    #[inline]
    pub fn strong_count(this: &Self) -> usize {
        this.inner().strong.get()
    }

    #[inline]
    pub fn weak_count(this: &Self) -> usize {
        this.inner().weak.get() - 1
    }

    #[inline]
    pub fn downgrade(this: &Self) -> Weak<T> {
        this.inner().inc_weak();
        Weak { ptr: this.ptr }
    }

    #[inline]
    pub fn get_mut(this: &mut Self) -> Option<&mut T> {
        if Self::strong_count(this) == 1 && Self::weak_count(this) == 0 {
            Some(unsafe { &mut *(*this.ptr.as_ptr()).value })
        } else {
            None
        }
    }

    #[inline]
    pub fn ptr_eq(this: &Self, other: &Self) -> bool {
        ptr::addr_eq(this.ptr.as_ptr(), other.ptr.as_ptr())
    }

    #[inline]
    pub unsafe fn increment_strong_count(ptr: *const T) {
        let rc = ManuallyDrop::new(unsafe { Self::from_raw(ptr) });
        rc.inner().inc_strong();
    }

    #[inline]
    pub unsafe fn decrement_strong_count(ptr: *const T) {
        drop(unsafe { Self::from_raw(ptr) });
    }
}

impl Rc<dyn Any> {
    #[inline]
    pub fn downcast<T: Any>(self) -> Result<Rc<T>, Self> {
        if (*self).is::<T>() {
            unsafe {
                let ptr = Rc::into_raw(self);
                Ok(Rc::from_raw(ptr as *const T))
            }
        } else {
            Err(self)
        }
    }
}

#[inline]
unsafe fn data_offset<T: ?Sized>(ptr: *const RcBox<T>) -> usize {
    let val_align = unsafe { mem::align_of_val(&*(*ptr).value) };
    let header = mem::size_of::<Cell<usize>>() * 2;
    let mask = val_align - 1;
    (header + mask) & !mask
}

#[inline]
unsafe fn set_data_ptr<T: ?Sized, U>(mut ptr: *mut T, data: *mut U) -> *mut T {
    let ptr_bytes = &mut ptr as *mut *mut T as *mut *mut U;
    unsafe {
        *ptr_bytes = data;
    }
    ptr
}

impl<T: ?Sized> core::marker::Unpin for Rc<T> {}

impl<#[cfg_attr(silk_rustc, may_dangle)] T: ?Sized> Drop for Rc<T> {
    fn drop(&mut self) {
        unsafe {
            let inner = self.ptr.as_ptr();
            (*inner).dec_strong();
            if (*inner).strong.get() == 0 {
                let layout = Layout::for_value(&*inner);
                ManuallyDrop::drop(&mut (*inner).value);
                (*inner).dec_weak();
                if (*inner).weak.get() == 0 && layout.size() != 0 {
                    dealloc(inner as *mut u8, layout);
                }
            }
        }
    }
}

impl<T: ?Sized> Clone for Rc<T> {
    #[inline]
    fn clone(&self) -> Self {
        self.inner().inc_strong();
        unsafe { Self::from_inner(self.ptr) }
    }
}

impl<T: ?Sized> Deref for Rc<T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        &self.inner().value
    }
}

impl<T: Default> Default for Rc<T> {
    #[inline]
    fn default() -> Self {
        Self::new(T::default())
    }
}

impl<T: ?Sized + PartialEq> PartialEq for Rc<T> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl<T: ?Sized + Eq> Eq for Rc<T> {}

impl<T: ?Sized + PartialOrd> PartialOrd for Rc<T> {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        (**self).partial_cmp(&**other)
    }
}

impl<T: ?Sized + Ord> Ord for Rc<T> {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        (**self).cmp(&**other)
    }
}

impl<T: ?Sized + Hash> Hash for Rc<T> {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        (**self).hash(state);
    }
}

impl<T: ?Sized + fmt::Display> fmt::Display for Rc<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&**self, f)
    }
}

impl<T: ?Sized + fmt::Debug> fmt::Debug for Rc<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, f)
    }
}

impl<T: ?Sized> fmt::Pointer for Rc<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Pointer::fmt(&Self::as_ptr(self), f)
    }
}

impl<T: ?Sized> AsRef<T> for Rc<T> {
    #[inline]
    fn as_ref(&self) -> &T {
        self
    }
}

impl<T: ?Sized> Borrow<T> for Rc<T> {
    #[inline]
    fn borrow(&self) -> &T {
        self
    }
}

impl<T> From<T> for Rc<T> {
    #[inline]
    fn from(v: T) -> Self {
        Self::new(v)
    }
}

fn rc_from_slice_copy<T: Clone>(s: &[T]) -> Rc<[T]> {
    let layout = Layout::new::<RcBox<[T; 0]>>();
    let elems_layout = Layout::array::<T>(s.len()).expect("capacity overflow");
    let (total_layout, offset) = layout.extend(elems_layout).expect("capacity overflow");
    let total_layout = total_layout.pad_to_align();
    let mem = unsafe { crate::alloc::alloc(total_layout) };
    let mem_nn = NonNull::new(mem).unwrap_or_else(|| crate::alloc::handle_alloc_error(total_layout));
    let fat = NonNull::slice_from_raw_parts(mem_nn, s.len()).as_ptr() as *mut RcBox<[T]>;
    unsafe {
        ptr::write(&mut (*fat).strong, Cell::new(1));
        ptr::write(&mut (*fat).weak, Cell::new(1));
        let dst = mem.add(offset) as *mut T;
        for (i, item) in s.iter().enumerate() {
            ptr::write(dst.add(i), item.clone());
        }
        Rc::from_inner(NonNull::new_unchecked(fat))
    }
}

impl<T: Clone> From<&[T]> for Rc<[T]> {
    #[inline]
    fn from(s: &[T]) -> Self {
        rc_from_slice_copy(s)
    }
}

impl From<&str> for Rc<str> {
    #[inline]
    fn from(s: &str) -> Self {
        let rc_bytes = Rc::<[u8]>::from(s.as_bytes());
        unsafe { Self::from_raw(Rc::into_raw(rc_bytes) as *const str) }
    }
}

impl From<String> for Rc<str> {
    #[inline]
    fn from(s: String) -> Self {
        Self::from(s.as_str())
    }
}

impl<T> From<Vec<T>> for Rc<[T]> {
    fn from(v: Vec<T>) -> Self {
        let len = v.len();
        let layout = Layout::new::<RcBox<[T; 0]>>();
        let elems_layout = Layout::array::<T>(len).expect("capacity overflow");
        let (total_layout, offset) = layout.extend(elems_layout).expect("capacity overflow");
        let total_layout = total_layout.pad_to_align();
        let mem = unsafe { crate::alloc::alloc(total_layout) };
        let mem_nn =
            NonNull::new(mem).unwrap_or_else(|| crate::alloc::handle_alloc_error(total_layout));
        let fat = NonNull::slice_from_raw_parts(mem_nn, len).as_ptr() as *mut RcBox<[T]>;
        let mut v = ManuallyDrop::new(v);
        unsafe {
            ptr::write(&mut (*fat).strong, Cell::new(1));
            ptr::write(&mut (*fat).weak, Cell::new(1));
            if len > 0 {
                ptr::copy_nonoverlapping(v.as_ptr(), mem.add(offset) as *mut T, len);
                v.set_len(0);
            }
            ManuallyDrop::drop(&mut v);
            Rc::from_inner(NonNull::new_unchecked(fat))
        }
    }
}

impl<T> Weak<T> {
    #[inline]
    pub const fn new() -> Self {
        Self {
            ptr: dangling_rc_box(),
        }
    }
}

impl<T: ?Sized> Weak<T> {
    #[inline]
    pub fn as_ptr(&self) -> *const T {
        let ptr = self.ptr.as_ptr();
        if is_dangling(ptr) {
            unsafe { *(&ptr as *const *mut RcBox<T> as *const *const T) }
        } else {
            unsafe { &*(*ptr).value as *const T }
        }
    }

    #[inline]
    pub fn into_raw(self) -> *const T {
        let p = self.as_ptr();
        mem::forget(self);
        p
    }

    #[inline]
    pub unsafe fn from_raw(ptr: *const T) -> Self {
        if is_dangling(ptr) {
            let rc_ptr = unsafe { *(&ptr as *const *const T as *const *mut RcBox<T>) };
            Self {
                ptr: unsafe { NonNull::new_unchecked(rc_ptr) },
            }
        } else {
            let dummy_ptr: *mut RcBox<T> = unsafe { *(&ptr as *const *const T as *const *mut RcBox<T>) };
            let offset = unsafe { data_offset(dummy_ptr) };
            let rc_ptr = unsafe { set_data_ptr(dummy_ptr, (ptr as *mut u8).sub(offset)) };
            Self {
                ptr: unsafe { NonNull::new_unchecked(rc_ptr) },
            }
        }
    }

    #[inline]
    pub fn strong_count(&self) -> usize {
        if is_dangling(self.ptr.as_ptr()) {
            0
        } else {
            unsafe { self.ptr.as_ref().strong.get() }
        }
    }

    #[inline]
    pub fn weak_count(&self) -> usize {
        if is_dangling(self.ptr.as_ptr()) {
            0
        } else {
            let inner = unsafe { self.ptr.as_ref() };
            if inner.strong.get() == 0 {
                0
            } else {
                inner.weak.get() - 1
            }
        }
    }

    #[inline]
    pub fn upgrade(&self) -> Option<Rc<T>> {
        let n = self.strong_count();
        if n == 0 {
            None
        } else {
            unsafe {
                self.ptr.as_ref().inc_strong();
                Some(Rc::from_inner(self.ptr))
            }
        }
    }

    #[inline]
    pub fn ptr_eq(&self, other: &Self) -> bool {
        ptr::addr_eq(self.ptr.as_ptr(), other.ptr.as_ptr())
    }
}

impl<T: ?Sized> Clone for Weak<T> {
    #[inline]
    fn clone(&self) -> Self {
        if !is_dangling(self.ptr.as_ptr()) {
            unsafe {
                self.ptr.as_ref().inc_weak();
            }
        }
        Self { ptr: self.ptr }
    }
}

impl<T> Default for Weak<T> {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl<#[cfg_attr(silk_rustc, may_dangle)] T: ?Sized> Drop for Weak<T> {
    fn drop(&mut self) {
        let inner = self.ptr.as_ptr();
        if is_dangling(inner) {
            return;
        }
        unsafe {
            (*inner).dec_weak();
            if (*inner).weak.get() == 0 {
                let layout = Layout::for_value(&*inner);
                if layout.size() != 0 {
                    dealloc(inner as *mut u8, layout);
                }
            }
        }
    }
}

impl<T: ?Sized> fmt::Debug for Weak<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "(Weak)")
    }
}

unsafe impl<T: ?Sized + crate::alloc::Allocator> crate::alloc::Allocator for Rc<T> {
    fn allocate(&self, layout: Layout) -> Result<NonNull<[u8]>, crate::alloc::AllocError> {
        (**self).allocate(layout)
    }
    fn allocate_zeroed(&self, layout: Layout) -> Result<NonNull<[u8]>, crate::alloc::AllocError> {
        (**self).allocate_zeroed(layout)
    }
    unsafe fn deallocate(&self, ptr: NonNull<u8>, layout: Layout) {
        unsafe { (**self).deallocate(ptr, layout) }
    }
    unsafe fn grow(
        &self,
        ptr: NonNull<u8>,
        old: Layout,
        new: Layout,
    ) -> Result<NonNull<[u8]>, crate::alloc::AllocError> {
        unsafe { (**self).grow(ptr, old, new) }
    }
    unsafe fn grow_zeroed(
        &self,
        ptr: NonNull<u8>,
        old: Layout,
        new: Layout,
    ) -> Result<NonNull<[u8]>, crate::alloc::AllocError> {
        unsafe { (**self).grow_zeroed(ptr, old, new) }
    }
    unsafe fn shrink(
        &self,
        ptr: NonNull<u8>,
        old: Layout,
        new: Layout,
    ) -> Result<NonNull<[u8]>, crate::alloc::AllocError> {
        unsafe { (**self).shrink(ptr, old, new) }
    }
}

impl<T: core::panic::RefUnwindSafe + ?Sized> core::panic::UnwindSafe for Rc<T> {}
impl<T: core::panic::RefUnwindSafe + ?Sized> core::panic::RefUnwindSafe for Rc<T> {}
