use core::any::Any;
use core::borrow::{Borrow, BorrowMut};
use core::cmp::Ordering;
use core::fmt;
use core::hash::{Hash, Hasher};
use core::iter::FromIterator;
use core::mem::{self, ManuallyDrop, MaybeUninit};
use core::ops::{Deref, DerefMut};
use core::pin::Pin;
use core::ptr::{self, NonNull};

use crate::alloc::{alloc, alloc_zeroed, dangling_for, dealloc, handle_alloc_error, Allocator, Global, Layout};
use crate::string::String;
use crate::vec::Vec;

mod more;

pub use more::BoxedArrayIntoIter;

#[cfg_attr(silk_rustc, lang = "owned_box")]
pub struct Box<T: ?Sized, A: Allocator = Global>(NonNull<T>, A);

unsafe impl<T: Send + ?Sized, A: Allocator + Send> Send for Box<T, A> {}
impl<T: ?Sized, A: Allocator> core::marker::Unpin for Box<T, A> {}
unsafe impl<T: Sync + ?Sized, A: Allocator + Sync> Sync for Box<T, A> {}

#[cfg(silk_rustc)]
impl<T: ?Sized + core::marker::Unsize<U>, U: ?Sized, A: Allocator> core::ops::CoerceUnsized<Box<U, A>> for Box<T, A> {}

#[cfg(silk_rustc)]
impl<T: ?Sized + core::marker::Unsize<U>, U: ?Sized> core::ops::DispatchFromDyn<Box<U>> for Box<T> {}

#[inline]
fn alloc_layout_or_panic(layout: Layout, zeroed: bool) -> NonNull<u8> {
    if layout.size() == 0 {
        return dangling_for(layout);
    }
    let ptr = unsafe {
        if zeroed {
            alloc_zeroed(layout)
        } else {
            alloc(layout)
        }
    };
    match NonNull::new(ptr) {
        Some(p) => p,
        None => handle_alloc_error(layout),
    }
}

impl<T> Box<T> {
    #[inline]
    pub fn new(x: T) -> Self {
        let layout = Layout::new::<T>();
        let ptr = alloc_layout_or_panic(layout, false).cast::<T>();
        unsafe {
            ptr::write(ptr.as_ptr(), x);
        }
        Self(ptr, Global)
    }

    #[inline]
    pub fn new_uninit() -> Box<MaybeUninit<T>> {
        let layout = Layout::new::<MaybeUninit<T>>();
        let ptr = alloc_layout_or_panic(layout, false).cast::<MaybeUninit<T>>();
        Box(ptr, Global)
    }

    #[inline]
    pub fn new_zeroed() -> Box<MaybeUninit<T>> {
        let layout = Layout::new::<MaybeUninit<T>>();
        let ptr = alloc_layout_or_panic(layout, true).cast::<MaybeUninit<T>>();
        Box(ptr, Global)
    }

    #[inline]
    pub fn pin(x: T) -> Pin<Box<T>> {
        Self::into_pin(Self::new(x))
    }
}

impl<T> Box<[T]> {
    #[inline]
    pub fn new_uninit_slice(len: usize) -> Box<[MaybeUninit<T>]> {
        let layout = Layout::array::<MaybeUninit<T>>(len).expect("capacity overflow");
        let ptr = alloc_layout_or_panic(layout, false).cast::<MaybeUninit<T>>();
        let slice_ptr = NonNull::slice_from_raw_parts(ptr, len);
        Box(slice_ptr, Global)
    }

    #[inline]
    pub fn new_zeroed_slice(len: usize) -> Box<[MaybeUninit<T>]> {
        let layout = Layout::array::<MaybeUninit<T>>(len).expect("capacity overflow");
        let ptr = alloc_layout_or_panic(layout, true).cast::<MaybeUninit<T>>();
        let slice_ptr = NonNull::slice_from_raw_parts(ptr, len);
        Box(slice_ptr, Global)
    }
}

impl<T, A: Allocator> Box<MaybeUninit<T>, A> {
    #[inline]
    pub unsafe fn assume_init(self) -> Box<T, A> {
        let (raw, alloc) = Box::into_non_null_with_allocator(self);
        Box(raw.cast(), alloc)
    }
}

impl<T, A: Allocator> Box<[MaybeUninit<T>], A> {
    #[inline]
    pub unsafe fn assume_init(self) -> Box<[T], A> {
        let (raw, alloc) = Box::into_raw_with_allocator(self);
        unsafe { Box::from_raw_in(raw as *mut [T], alloc) }
    }
}

impl<T, A: Allocator> Box<T, A> {
    /// Moves `x` into memory of `alloc`.
    #[inline]
    pub fn new_in(x: T, alloc: A) -> Self {
        let layout = Layout::new::<T>();
        let ptr = if layout.size() == 0 {
            dangling_for(layout)
        } else {
            match alloc.allocate(layout) {
                Ok(ptr) => ptr.cast(),
                Err(_) => handle_alloc_error(layout),
            }
        };
        let ptr = ptr.cast::<T>();
        unsafe { ptr.write(x) };
        Self(ptr, alloc)
    }

    #[inline]
    pub fn into_inner(boxed: Self) -> T {
        let (raw, alloc) = Self::into_non_null_with_allocator(boxed);
        let layout = Layout::new::<T>();
        unsafe {
            let val = raw.read();
            if layout.size() != 0 {
                alloc.deallocate(raw.cast(), layout);
            }
            val
        }
    }
}

impl<T: ?Sized, A: Allocator> Box<T, A> {
    /// The box that owns the value at `raw`, which `alloc` allocated.
    #[inline]
    pub unsafe fn from_raw_in(raw: *mut T, alloc: A) -> Self {
        unsafe { Self(NonNull::new_unchecked(raw), alloc) }
    }

    /// The box that owns the value at `raw`, which `alloc` allocated.
    #[inline]
    pub unsafe fn from_non_null_in(raw: NonNull<T>, alloc: A) -> Self {
        Self(raw, alloc)
    }

    /// Where the value is, and its allocator.
    #[must_use = "losing the pointer will leak memory"]
    #[inline]
    pub fn into_raw_with_allocator(b: Self) -> (*mut T, A) {
        let (ptr, alloc) = Self::into_non_null_with_allocator(b);
        (ptr.as_ptr(), alloc)
    }

    /// Where the value is, and its allocator.
    #[must_use = "losing the pointer will leak memory"]
    #[inline]
    pub fn into_non_null_with_allocator(b: Self) -> (NonNull<T>, A) {
        let b = ManuallyDrop::new(b);
        (b.0, unsafe { ptr::read(&b.1) })
    }

    /// The allocator.
    #[inline]
    pub fn allocator(b: &Self) -> &A {
        &b.1
    }

    #[inline]
    pub fn leak<'a>(b: Self) -> &'a mut T
    where
        A: 'a,
    {
        let (ptr, alloc) = Self::into_non_null_with_allocator(b);
        mem::forget(alloc);
        unsafe { &mut *ptr.as_ptr() }
    }

    #[inline]
    pub fn into_pin(boxed: Self) -> Pin<Self>
    where
        A: 'static,
    {
        unsafe { Pin::new_unchecked(boxed) }
    }
}

impl<T: ?Sized> Box<T> {
    #[inline]
    pub unsafe fn from_raw(raw: *mut T) -> Self {
        unsafe { Self(NonNull::new_unchecked(raw), Global) }
    }

    #[inline]
    pub fn into_raw(b: Self) -> *mut T {
        let b = ManuallyDrop::new(b);
        b.0.as_ptr()
    }

    #[inline]
    pub fn into_non_null(b: Self) -> NonNull<T> {
        let b = ManuallyDrop::new(b);
        b.0
    }
}

impl<A: Allocator> Box<dyn Any, A> {
    #[inline]
    pub fn downcast<T: Any>(self) -> Result<Box<T, A>, Self> {
        if (*self).is::<T>() {
            unsafe {
                let (raw, alloc) = Box::into_non_null_with_allocator(self);
                Ok(Box(raw.cast(), alloc))
            }
        } else {
            Err(self)
        }
    }
}

impl<A: Allocator> Box<dyn Any + Send, A> {
    #[inline]
    pub fn downcast<T: Any>(self) -> Result<Box<T, A>, Self> {
        if (*self).is::<T>() {
            unsafe {
                let (raw, alloc) = Box::into_non_null_with_allocator(self);
                Ok(Box(raw.cast(), alloc))
            }
        } else {
            Err(self)
        }
    }
}

impl<A: Allocator> Box<dyn Any + Send + Sync, A> {
    #[inline]
    pub fn downcast<T: Any>(self) -> Result<Box<T, A>, Self> {
        if (*self).is::<T>() {
            unsafe {
                let (raw, alloc) = Box::into_non_null_with_allocator(self);
                Ok(Box(raw.cast(), alloc))
            }
        } else {
            Err(self)
        }
    }
}

/// Frees the allocation of `b` without dropping its contents. Drop elaboration calls this for a
/// box whose contents were moved out, after dropping the parts that are still initialized.
#[cfg_attr(silk_rustc, lang = "box_free")]
#[doc(hidden)]
pub fn box_free<T: ?Sized, A: Allocator>(b: Box<T, A>) {
    let (ptr, alloc) = Box::into_non_null_with_allocator(b);
    unsafe {
        let layout = Layout::for_value(ptr.as_ref());
        if layout.size() != 0 {
            alloc.deallocate(ptr.cast(), layout);
        }
    }
}

impl<#[cfg_attr(silk_rustc, may_dangle)] T: ?Sized, A: Allocator> Drop for Box<T, A> {
    #[inline]
    fn drop(&mut self) {
        unsafe {
            let ptr = self.0;
            let layout = Layout::for_value(ptr.as_ref());
            ptr::drop_in_place(ptr.as_ptr());
            if layout.size() != 0 {
                self.1.deallocate(ptr.cast(), layout);
            }
        }
    }
}

impl<T: ?Sized, A: Allocator> Deref for Box<T, A> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        unsafe { self.0.as_ref() }
    }
}

impl<T: ?Sized, A: Allocator> DerefMut for Box<T, A> {
    #[inline]
    fn deref_mut(&mut self) -> &mut T {
        unsafe { self.0.as_mut() }
    }
}

// The `Fn` traits of a `Box` of something sized; that of a trait object is called through its vtable.
#[cfg(silk_rustc)]
#[lang = "box_call_once"]
fn box_call_once<F: FnOnce<Args>, Args>(f: Box<F>, args: Args) -> F::Output {
    (*f).call_once(args)
}

#[cfg(silk_rustc)]
#[lang = "box_call_mut"]
fn box_call_mut<F: FnMut<Args>, Args>(f: &mut Box<F>, args: Args) -> F::Output {
    (**f).call_mut(args)
}

#[cfg(silk_rustc)]
#[lang = "box_call"]
fn box_call<F: Fn<Args>, Args>(f: &Box<F>, args: Args) -> F::Output {
    (**f).call(args)
}

impl<Args, F: AsyncFnOnce<Args>> AsyncFnOnce<Args> for Box<F> {
    type Output = F::Output;
    type CallOnceFuture = F::CallOnceFuture;
    extern "rust-call" fn async_call_once(self, args: Args) -> F::CallOnceFuture {
        (*self).async_call_once(args)
    }
}

impl<Args, F: AsyncFnMut<Args>> AsyncFnMut<Args> for Box<F> {
    type CallRefFuture<'a> = F::CallRefFuture<'a> where Self: 'a;
    extern "rust-call" fn async_call_mut(&mut self, args: Args) -> F::CallRefFuture<'_> {
        (**self).async_call_mut(args)
    }
}

impl<Args, F: AsyncFn<Args>> AsyncFn<Args> for Box<F> {
    extern "rust-call" fn async_call(&self, args: Args) -> F::CallRefFuture<'_> {
        (**self).async_call(args)
    }
}

impl<T: Clone, A: Allocator + Clone> Clone for Box<T, A> {
    #[inline]
    fn clone(&self) -> Self {
        Self::new_in((**self).clone(), self.1.clone())
    }

    #[inline]
    fn clone_from(&mut self, source: &Self) {
        (**self).clone_from(&**source);
    }
}

impl<T: Clone, A: Allocator + Clone> Clone for Box<[T], A> {
    fn clone(&self) -> Self {
        let mut copy = Vec::with_capacity_in(self.len(), self.1.clone());
        copy.extend_from_slice(self);
        copy.into_boxed_slice()
    }
}

impl<A: Allocator + Clone> Clone for Box<str, A> {
    #[inline]
    fn clone(&self) -> Self {
        let mut copy = Vec::with_capacity_in(self.len(), self.1.clone());
        copy.extend_from_slice(self.as_bytes());
        let (raw, alloc) = Box::into_raw_with_allocator(copy.into_boxed_slice());
        unsafe { Self::from_raw_in(raw as *mut str, alloc) }
    }
}

impl<T: Default> Default for Box<T> {
    #[inline]
    fn default() -> Self {
        Self::new(T::default())
    }
}

impl<T> Default for Box<[T]> {
    #[inline]
    fn default() -> Self {
        let ptr = NonNull::<T>::dangling();
        Box(NonNull::slice_from_raw_parts(ptr, 0), Global)
    }
}

impl Default for Box<str> {
    #[inline]
    fn default() -> Self {
        Self::from("")
    }
}

impl<T: ?Sized + PartialEq, A: Allocator> PartialEq for Box<T, A> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        PartialEq::eq(&**self, &**other)
    }
}

impl<T: ?Sized + Eq, A: Allocator> Eq for Box<T, A> {}

impl<T: ?Sized + PartialOrd, A: Allocator> PartialOrd for Box<T, A> {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        PartialOrd::partial_cmp(&**self, &**other)
    }
}

impl<T: ?Sized + Ord, A: Allocator> Ord for Box<T, A> {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        Ord::cmp(&**self, &**other)
    }
}

impl<T: ?Sized + Hash, A: Allocator> Hash for Box<T, A> {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        (**self).hash(state);
    }
}

impl<T: ?Sized + fmt::Debug, A: Allocator> fmt::Debug for Box<T, A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, f)
    }
}

impl<T: ?Sized + fmt::Display, A: Allocator> fmt::Display for Box<T, A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&**self, f)
    }
}

impl<T: ?Sized, A: Allocator> fmt::Pointer for Box<T, A> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Pointer::fmt(&self.0.as_ptr(), f)
    }
}

impl<T: ?Sized, A: Allocator> AsRef<T> for Box<T, A> {
    #[inline]
    fn as_ref(&self) -> &T {
        self
    }
}

impl<T: ?Sized, A: Allocator> AsMut<T> for Box<T, A> {
    #[inline]
    fn as_mut(&mut self) -> &mut T {
        self
    }
}

impl<T: ?Sized, A: Allocator> Borrow<T> for Box<T, A> {
    #[inline]
    fn borrow(&self) -> &T {
        self
    }
}

impl<T: ?Sized, A: Allocator> BorrowMut<T> for Box<T, A> {
    #[inline]
    fn borrow_mut(&mut self) -> &mut T {
        self
    }
}

impl<T> From<T> for Box<T> {
    #[inline]
    fn from(t: T) -> Self {
        Self::new(t)
    }
}

impl<T: Clone> From<&[T]> for Box<[T]> {
    #[inline]
    fn from(slice: &[T]) -> Self {
        Vec::from(slice).into_boxed_slice()
    }
}

impl<T: Clone> From<&mut [T]> for Box<[T]> {
    #[inline]
    fn from(slice: &mut [T]) -> Self {
        Self::from(&*slice)
    }
}

impl<T, const N: usize> From<[T; N]> for Box<[T]> {
    #[inline]
    fn from(array: [T; N]) -> Self {
        Vec::from(array).into_boxed_slice()
    }
}

impl From<&str> for Box<str> {
    #[inline]
    fn from(s: &str) -> Self {
        let bytes = Box::<[u8]>::from(s.as_bytes());
        unsafe { Self::from_raw(Box::into_raw(bytes) as *mut str) }
    }
}

impl From<&mut str> for Box<str> {
    #[inline]
    fn from(s: &mut str) -> Self {
        Self::from(&*s)
    }
}

impl<A: Allocator> From<Box<str, A>> for Box<[u8], A> {
    #[inline]
    fn from(s: Box<str, A>) -> Self {
        let (raw, alloc) = Box::into_raw_with_allocator(s);
        unsafe { Self::from_raw_in(raw as *mut [u8], alloc) }
    }
}

impl From<String> for Box<str> {
    #[inline]
    fn from(s: String) -> Self {
        s.into_boxed_str()
    }
}

impl<T, A: Allocator> From<Vec<T, A>> for Box<[T], A> {
    #[inline]
    fn from(v: Vec<T, A>) -> Self {
        v.into_boxed_slice()
    }
}

impl<'a, E: core::error::Error + 'a> From<E> for Box<dyn core::error::Error + 'a> {
    #[inline]
    fn from(err: E) -> Box<dyn core::error::Error + 'a> {
        let raw = Box::into_raw(Box::new(err));
        unsafe { Box::from_raw(raw as *mut (dyn core::error::Error + 'a)) }
    }
}

impl<E: core::error::Error + Send + Sync + 'static> From<E>
    for Box<dyn core::error::Error + Send + Sync + 'static>
{
    #[inline]
    fn from(err: E) -> Box<dyn core::error::Error + Send + Sync + 'static> {
        let raw = Box::into_raw(Box::new(err));
        unsafe { Box::from_raw(raw as *mut (dyn core::error::Error + Send + Sync + 'static)) }
    }
}

/// The error a `String`, `&str` or `Cow<str>` converts into, shown as the message itself.
struct StringError(crate::string::String);

impl fmt::Debug for StringError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.0, f)
    }
}

impl fmt::Display for StringError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

impl core::error::Error for StringError {}

impl<'a> From<crate::string::String> for Box<dyn core::error::Error + Send + Sync + 'a> {
    #[inline]
    fn from(err: crate::string::String) -> Box<dyn core::error::Error + Send + Sync + 'a> {
        let raw = Box::into_raw(Box::new(StringError(err)));
        unsafe { Box::from_raw(raw as *mut (dyn core::error::Error + Send + Sync + 'a)) }
    }
}

impl<'a> From<crate::string::String> for Box<dyn core::error::Error + 'a> {
    #[inline]
    fn from(err: crate::string::String) -> Box<dyn core::error::Error + 'a> {
        let raw = Box::into_raw(Box::new(StringError(err)));
        unsafe { Box::from_raw(raw as *mut (dyn core::error::Error + 'a)) }
    }
}

// `std` keeps these apart from `From<E: Error>` with core's unstable `impl !Error for &str`.
#[cfg(silk_rustc)]
impl<'a> From<&str> for Box<dyn core::error::Error + Send + Sync + 'a> {
    #[inline]
    fn from(err: &str) -> Box<dyn core::error::Error + Send + Sync + 'a> {
        let raw = Box::into_raw(Box::new(StringError(crate::string::String::from(err))));
        unsafe { Box::from_raw(raw as *mut (dyn core::error::Error + Send + Sync + 'a)) }
    }
}

// `std` keeps these apart from `From<E: Error>` with core's unstable `impl !Error for &str`.
#[cfg(silk_rustc)]
impl<'a> From<&str> for Box<dyn core::error::Error + 'a> {
    #[inline]
    fn from(err: &str) -> Box<dyn core::error::Error + 'a> {
        let raw = Box::into_raw(Box::new(StringError(crate::string::String::from(err))));
        unsafe { Box::from_raw(raw as *mut (dyn core::error::Error + 'a)) }
    }
}

impl<'a, 'b> From<crate::borrow::Cow<'b, str>> for Box<dyn core::error::Error + Send + Sync + 'a> {
    #[inline]
    fn from(err: crate::borrow::Cow<'b, str>) -> Box<dyn core::error::Error + Send + Sync + 'a> {
        let raw = Box::into_raw(Box::new(StringError(crate::string::String::from(err))));
        unsafe { Box::from_raw(raw as *mut (dyn core::error::Error + Send + Sync + 'a)) }
    }
}

impl<'a, 'b> From<crate::borrow::Cow<'b, str>> for Box<dyn core::error::Error + 'a> {
    #[inline]
    fn from(err: crate::borrow::Cow<'b, str>) -> Box<dyn core::error::Error + 'a> {
        let raw = Box::into_raw(Box::new(StringError(crate::string::String::from(err))));
        unsafe { Box::from_raw(raw as *mut (dyn core::error::Error + 'a)) }
    }
}

impl<T> FromIterator<T> for Box<[T]> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        iter.into_iter().collect::<Vec<T>>().into_boxed_slice()
    }
}

impl<'a, T, A: Allocator> IntoIterator for &'a Box<[T], A> {
    type Item = &'a T;
    type IntoIter = core::slice::Iter<'a, T>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<I: Iterator + ?Sized, A: Allocator> Iterator for Box<I, A> {
    type Item = I::Item;

    #[inline]
    fn next(&mut self) -> Option<I::Item> {
        (**self).next()
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        (**self).size_hint()
    }
}

impl<I: DoubleEndedIterator + ?Sized, A: Allocator> DoubleEndedIterator for Box<I, A> {
    #[inline]
    fn next_back(&mut self) -> Option<I::Item> {
        (**self).next_back()
    }
}

impl<I: ExactSizeIterator + ?Sized, A: Allocator> ExactSizeIterator for Box<I, A> {
    #[inline]
    fn len(&self) -> usize {
        (**self).len()
    }
}

impl<I: core::iter::FusedIterator + ?Sized, A: Allocator> core::iter::FusedIterator for Box<I, A> {}

impl fmt::Write for Box<dyn fmt::Write + '_> {
    #[inline]
    fn write_str(&mut self, s: &str) -> fmt::Result {
        (**self).write_str(s)
    }

    #[inline]
    fn write_char(&mut self, c: char) -> fmt::Result {
        (**self).write_char(c)
    }

    #[inline]
    fn write_fmt(&mut self, args: fmt::Arguments<'_>) -> fmt::Result {
        (**self).write_fmt(args)
    }
}

impl<F: ?Sized + core::future::Future + core::marker::Unpin, A: Allocator> core::future::Future for Box<F, A> {
    type Output = F::Output;

    fn poll(mut self: Pin<&mut Self>, cx: &mut core::task::Context<'_>) -> core::task::Poll<Self::Output> {
        F::poll(Pin::new(&mut *self), cx)
    }
}
