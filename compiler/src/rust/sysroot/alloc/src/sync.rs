use core::any::Any;
use core::borrow::Borrow;
use core::cmp::Ordering;
use core::fmt;
use core::hash::{Hash, Hasher};
use core::marker::PhantomData;
use core::mem::{self, ManuallyDrop, MaybeUninit};
use core::ops::Deref;
use core::pin::Pin;
use core::ptr::{self, NonNull};
use core::sync::atomic::{self, AtomicUsize, Ordering as AtomicOrdering};

use crate::alloc::{dealloc, Layout};
use crate::boxed::Box;
use crate::string::String;
use crate::vec::Vec;

const MAX_REFCOUNT: usize = isize::MAX as usize;

mod more;

#[repr(C)]
struct ArcInner<T: ?Sized> {
    strong: AtomicUsize,
    weak: AtomicUsize,
    data: ManuallyDrop<T>,
}

unsafe impl<T: ?Sized + Sync + Send> Send for ArcInner<T> {}
unsafe impl<T: ?Sized + Sync + Send> Sync for ArcInner<T> {}

pub struct Arc<T: ?Sized> {
    ptr: NonNull<ArcInner<T>>,
    phantom: PhantomData<ArcInner<T>>,
}

unsafe impl<T: ?Sized + Sync + Send> Send for Arc<T> {}
unsafe impl<T: ?Sized + Sync + Send> Sync for Arc<T> {}
impl<T: ?Sized> core::marker::Unpin for Arc<T> {}

pub struct Weak<T: ?Sized> {
    ptr: NonNull<ArcInner<T>>,
}

unsafe impl<T: ?Sized + Sync + Send> Send for Weak<T> {}
unsafe impl<T: ?Sized + Sync + Send> Sync for Weak<T> {}

#[cfg(silk_rustc)]
impl<T: ?Sized + core::marker::Unsize<U>, U: ?Sized> core::ops::CoerceUnsized<Arc<U>> for Arc<T> {}
#[cfg(silk_rustc)]
impl<T: ?Sized + core::marker::Unsize<U>, U: ?Sized> core::ops::DispatchFromDyn<Arc<U>> for Arc<T> {}
#[cfg(silk_rustc)]
impl<T: ?Sized + core::marker::Unsize<U>, U: ?Sized> core::ops::CoerceUnsized<Weak<U>> for Weak<T> {}

#[inline]
fn is_dangling<T: ?Sized>(ptr: *const T) -> bool {
    (ptr as *const () as usize) == usize::MAX
}

#[inline]
fn dangling_arc_inner<T>() -> NonNull<ArcInner<T>> {
    unsafe { NonNull::new_unchecked(usize::MAX as *mut ArcInner<T>) }
}

impl<T> Arc<T> {
    #[inline]
    pub fn new(data: T) -> Arc<T> {
        let x = Box::new(ArcInner {
            strong: AtomicUsize::new(1),
            weak: AtomicUsize::new(1),
            data: ManuallyDrop::new(data),
        });
        unsafe { Self::from_inner(NonNull::new_unchecked(Box::into_raw(x))) }
    }

    #[inline]
    pub fn new_uninit() -> Arc<MaybeUninit<T>> {
        let x = Box::new(ArcInner {
            strong: AtomicUsize::new(1),
            weak: AtomicUsize::new(1),
            data: ManuallyDrop::new(MaybeUninit::uninit()),
        });
        unsafe { Arc::from_inner(NonNull::new_unchecked(Box::into_raw(x))) }
    }

    #[inline]
    pub fn new_zeroed() -> Arc<MaybeUninit<T>> {
        let x = Box::new(ArcInner {
            strong: AtomicUsize::new(1),
            weak: AtomicUsize::new(1),
            data: ManuallyDrop::new(MaybeUninit::zeroed()),
        });
        unsafe { Arc::from_inner(NonNull::new_unchecked(Box::into_raw(x))) }
    }

    #[inline]
    pub fn pin(data: T) -> Pin<Arc<T>> {
        unsafe { Pin::new_unchecked(Self::new(data)) }
    }

    pub fn try_unwrap(this: Self) -> Result<T, Self> {
        if this
            .inner()
            .strong
            .compare_exchange(1, 0, AtomicOrdering::Acquire, AtomicOrdering::Relaxed)
            .is_err()
        {
            return Err(this);
        }
        let this = ManuallyDrop::new(this);
        unsafe {
            let val = ptr::read(&*this.inner().data);
            let _weak = Weak { ptr: this.ptr };
            Ok(val)
        }
    }

    #[inline]
    pub fn into_inner(this: Self) -> Option<T> {
        let this = ManuallyDrop::new(this);
        if this.inner().strong.fetch_sub(1, AtomicOrdering::Release) != 1 {
            return None;
        }
        atomic::fence(AtomicOrdering::Acquire);
        unsafe {
            let val = ptr::read(&*this.inner().data);
            let _weak = Weak { ptr: this.ptr };
            Some(val)
        }
    }
}

impl<T> Arc<MaybeUninit<T>> {
    #[inline]
    pub unsafe fn assume_init(self) -> Arc<T> {
        let raw = Arc::into_raw(self);
        unsafe { Arc::from_raw(raw as *const T) }
    }
}

impl<T: ?Sized> Arc<T> {
    #[inline]
    unsafe fn from_inner(ptr: NonNull<ArcInner<T>>) -> Self {
        Self {
            ptr,
            phantom: PhantomData,
        }
    }

    #[inline]
    fn inner(&self) -> &ArcInner<T> {
        unsafe { self.ptr.as_ref() }
    }

    #[inline]
    pub fn as_ptr(this: &Self) -> *const T {
        unsafe { &*(*this.ptr.as_ptr()).data as *const T }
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
            let dummy_ptr: *mut ArcInner<T> = *(&ptr as *const *const T as *const *mut ArcInner<T>);
            let offset = data_offset(dummy_ptr);
            let arc_ptr = set_data_ptr(dummy_ptr, (ptr as *mut u8).sub(offset));
            Self::from_inner(NonNull::new_unchecked(arc_ptr))
        }
    }

    #[inline]
    pub fn strong_count(this: &Self) -> usize {
        this.inner().strong.load(AtomicOrdering::Acquire)
    }

    #[inline]
    pub fn weak_count(this: &Self) -> usize {
        let cnt = this.inner().weak.load(AtomicOrdering::Acquire);
        if cnt == usize::MAX {
            0
        } else {
            cnt - 1
        }
    }

    pub fn downgrade(this: &Self) -> Weak<T> {
        let mut cur = this.inner().weak.load(AtomicOrdering::Relaxed);
        loop {
            if cur == usize::MAX {
                core::hint::spin_loop();
                cur = this.inner().weak.load(AtomicOrdering::Relaxed);
                continue;
            }
            if cur > MAX_REFCOUNT {
                crate::alloc::handle_alloc_error(Layout::new::<usize>());
            }
            match this.inner().weak.compare_exchange_weak(
                cur,
                cur + 1,
                AtomicOrdering::Acquire,
                AtomicOrdering::Relaxed,
            ) {
                Ok(_) => return Weak { ptr: this.ptr },
                Err(next) => cur = next,
            }
        }
    }

    fn is_unique(this: &mut Self) -> bool {
        if this
            .inner()
            .weak
            .compare_exchange(1, usize::MAX, AtomicOrdering::Acquire, AtomicOrdering::Relaxed)
            .is_ok()
        {
            let unique = this.inner().strong.load(AtomicOrdering::Acquire) == 1;
            this.inner().weak.store(1, AtomicOrdering::Release);
            unique
        } else {
            false
        }
    }

    #[inline]
    pub fn get_mut(this: &mut Self) -> Option<&mut T> {
        if Self::is_unique(this) {
            Some(unsafe { &mut *(*this.ptr.as_ptr()).data })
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
        let arc = ManuallyDrop::new(unsafe { Self::from_raw(ptr) });
        let old = arc.inner().strong.fetch_add(1, AtomicOrdering::Relaxed);
        if old > MAX_REFCOUNT {
            crate::alloc::handle_alloc_error(Layout::new::<usize>());
        }
    }

    #[inline]
    pub unsafe fn decrement_strong_count(ptr: *const T) {
        drop(unsafe { Self::from_raw(ptr) });
    }
}

impl Arc<dyn Any + Send + Sync> {
    #[inline]
    pub fn downcast<T: Any + Send + Sync>(self) -> Result<Arc<T>, Self> {
        if (*self).is::<T>() {
            unsafe {
                let ptr = Arc::into_raw(self);
                Ok(Arc::from_raw(ptr as *const T))
            }
        } else {
            Err(self)
        }
    }
}

#[inline]
unsafe fn data_offset<T: ?Sized>(ptr: *const ArcInner<T>) -> usize {
    let val_align = unsafe { mem::align_of_val(&*(*ptr).data) };
    let header = mem::size_of::<AtomicUsize>() * 2;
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

impl<#[cfg_attr(silk_rustc, may_dangle)] T: ?Sized> Drop for Arc<T> {
    fn drop(&mut self) {
        if self.inner().strong.fetch_sub(1, AtomicOrdering::Release) != 1 {
            return;
        }
        atomic::fence(AtomicOrdering::Acquire);
        unsafe {
            let inner = self.ptr.as_ptr();
            let layout = Layout::for_value(&*inner);
            ManuallyDrop::drop(&mut (*inner).data);
            if (*inner).weak.fetch_sub(1, AtomicOrdering::Release) == 1 {
                atomic::fence(AtomicOrdering::Acquire);
                if layout.size() != 0 {
                    dealloc(inner as *mut u8, layout);
                }
            }
        }
    }
}

impl<T: ?Sized> Clone for Arc<T> {
    #[inline]
    fn clone(&self) -> Self {
        let old = self.inner().strong.fetch_add(1, AtomicOrdering::Relaxed);
        if old > MAX_REFCOUNT {
            crate::alloc::handle_alloc_error(Layout::new::<usize>());
        }
        unsafe { Self::from_inner(self.ptr) }
    }
}

impl<T: ?Sized> Deref for Arc<T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        &self.inner().data
    }
}

impl<T: Default> Default for Arc<T> {
    #[inline]
    fn default() -> Self {
        Self::new(T::default())
    }
}

impl<T: ?Sized + PartialEq> PartialEq for Arc<T> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl<T: ?Sized + Eq> Eq for Arc<T> {}

impl<T: ?Sized + PartialOrd> PartialOrd for Arc<T> {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        (**self).partial_cmp(&**other)
    }
}

impl<T: ?Sized + Ord> Ord for Arc<T> {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        (**self).cmp(&**other)
    }
}

impl<T: ?Sized + Hash> Hash for Arc<T> {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        (**self).hash(state);
    }
}

impl<T: ?Sized + fmt::Display> fmt::Display for Arc<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&**self, f)
    }
}

impl<T: ?Sized + fmt::Debug> fmt::Debug for Arc<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, f)
    }
}

impl<T: ?Sized> fmt::Pointer for Arc<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Pointer::fmt(&Self::as_ptr(self), f)
    }
}

impl<T: ?Sized> AsRef<T> for Arc<T> {
    #[inline]
    fn as_ref(&self) -> &T {
        self
    }
}

impl<T: ?Sized> Borrow<T> for Arc<T> {
    #[inline]
    fn borrow(&self) -> &T {
        self
    }
}

impl<T> From<T> for Arc<T> {
    #[inline]
    fn from(v: T) -> Self {
        Self::new(v)
    }
}

fn arc_from_slice_copy<T: Clone>(s: &[T]) -> Arc<[T]> {
    let layout = Layout::new::<ArcInner<[T; 0]>>();
    let elems_layout = Layout::array::<T>(s.len()).expect("capacity overflow");
    let (total_layout, offset) = layout.extend(elems_layout).expect("capacity overflow");
    let total_layout = total_layout.pad_to_align();
    let mem = unsafe { crate::alloc::alloc(total_layout) };
    let mem_nn = NonNull::new(mem).unwrap_or_else(|| crate::alloc::handle_alloc_error(total_layout));
    let fat = NonNull::slice_from_raw_parts(mem_nn, s.len()).as_ptr() as *mut ArcInner<[T]>;
    unsafe {
        ptr::write(&mut (*fat).strong, AtomicUsize::new(1));
        ptr::write(&mut (*fat).weak, AtomicUsize::new(1));
        let dst = mem.add(offset) as *mut T;
        for (i, item) in s.iter().enumerate() {
            ptr::write(dst.add(i), item.clone());
        }
        Arc::from_inner(NonNull::new_unchecked(fat))
    }
}

impl<T: Clone> From<&[T]> for Arc<[T]> {
    #[inline]
    fn from(s: &[T]) -> Self {
        arc_from_slice_copy(s)
    }
}

impl From<&str> for Arc<str> {
    #[inline]
    fn from(s: &str) -> Self {
        let arc_bytes = Arc::<[u8]>::from(s.as_bytes());
        unsafe { Self::from_raw(Arc::into_raw(arc_bytes) as *const str) }
    }
}

impl From<String> for Arc<str> {
    #[inline]
    fn from(s: String) -> Self {
        Self::from(s.as_str())
    }
}

impl<T> From<Vec<T>> for Arc<[T]> {
    fn from(v: Vec<T>) -> Self {
        let len = v.len();
        let layout = Layout::new::<ArcInner<[T; 0]>>();
        let elems_layout = Layout::array::<T>(len).expect("capacity overflow");
        let (total_layout, offset) = layout.extend(elems_layout).expect("capacity overflow");
        let total_layout = total_layout.pad_to_align();
        let mem = unsafe { crate::alloc::alloc(total_layout) };
        let mem_nn =
            NonNull::new(mem).unwrap_or_else(|| crate::alloc::handle_alloc_error(total_layout));
        let fat = NonNull::slice_from_raw_parts(mem_nn, len).as_ptr() as *mut ArcInner<[T]>;
        let mut v = ManuallyDrop::new(v);
        unsafe {
            ptr::write(&mut (*fat).strong, AtomicUsize::new(1));
            ptr::write(&mut (*fat).weak, AtomicUsize::new(1));
            if len > 0 {
                ptr::copy_nonoverlapping(v.as_ptr(), mem.add(offset) as *mut T, len);
                v.set_len(0);
            }
            ManuallyDrop::drop(&mut v);
            Arc::from_inner(NonNull::new_unchecked(fat))
        }
    }
}

impl<T> Weak<T> {
    #[inline]
    pub const fn new() -> Self {
        Self {
            ptr: dangling_arc_inner(),
        }
    }
}

impl<T: ?Sized> Weak<T> {
    #[inline]
    pub fn as_ptr(&self) -> *const T {
        let ptr = self.ptr.as_ptr();
        if is_dangling(ptr) {
            unsafe { *(&ptr as *const *mut ArcInner<T> as *const *const T) }
        } else {
            unsafe { &*(*ptr).data as *const T }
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
            let arc_ptr = unsafe { *(&ptr as *const *const T as *const *mut ArcInner<T>) };
            Self {
                ptr: unsafe { NonNull::new_unchecked(arc_ptr) },
            }
        } else {
            let dummy_ptr: *mut ArcInner<T> =
                unsafe { *(&ptr as *const *const T as *const *mut ArcInner<T>) };
            let offset = unsafe { data_offset(dummy_ptr) };
            let arc_ptr = unsafe { set_data_ptr(dummy_ptr, (ptr as *mut u8).sub(offset)) };
            Self {
                ptr: unsafe { NonNull::new_unchecked(arc_ptr) },
            }
        }
    }

    #[inline]
    pub fn strong_count(&self) -> usize {
        if is_dangling(self.ptr.as_ptr()) {
            0
        } else {
            unsafe { self.ptr.as_ref().strong.load(AtomicOrdering::Acquire) }
        }
    }

    #[inline]
    pub fn weak_count(&self) -> usize {
        if is_dangling(self.ptr.as_ptr()) {
            0
        } else {
            let inner = unsafe { self.ptr.as_ref() };
            if inner.strong.load(AtomicOrdering::Acquire) == 0 {
                0
            } else {
                let w = inner.weak.load(AtomicOrdering::Acquire);
                if w == usize::MAX {
                    0
                } else {
                    w.saturating_sub(1)
                }
            }
        }
    }

    pub fn upgrade(&self) -> Option<Arc<T>> {
        if is_dangling(self.ptr.as_ptr()) {
            return None;
        }
        let inner = unsafe { self.ptr.as_ref() };
        let mut n = inner.strong.load(AtomicOrdering::Relaxed);
        while n != 0 {
            if n > MAX_REFCOUNT {
                crate::alloc::handle_alloc_error(Layout::new::<usize>());
            }
            match inner.strong.compare_exchange_weak(
                n,
                n + 1,
                AtomicOrdering::Acquire,
                AtomicOrdering::Relaxed,
            ) {
                Ok(_) => return Some(unsafe { Arc::from_inner(self.ptr) }),
                Err(cur) => n = cur,
            }
        }
        None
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
            let old = unsafe { self.ptr.as_ref().weak.fetch_add(1, AtomicOrdering::Relaxed) };
            if old > MAX_REFCOUNT {
                crate::alloc::handle_alloc_error(Layout::new::<usize>());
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
            if (*inner).weak.fetch_sub(1, AtomicOrdering::Release) == 1 {
                atomic::fence(AtomicOrdering::Acquire);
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

unsafe impl<T: ?Sized + crate::alloc::Allocator> crate::alloc::Allocator for Arc<T> {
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

impl<T: core::panic::RefUnwindSafe + ?Sized> core::panic::UnwindSafe for Arc<T> {}
