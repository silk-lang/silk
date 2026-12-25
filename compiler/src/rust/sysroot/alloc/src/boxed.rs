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

use crate::alloc::{alloc, alloc_zeroed, dangling_for, dealloc, handle_alloc_error, Layout};
use crate::string::String;
use crate::vec::Vec;

#[cfg_attr(silk_rustc, lang = "owned_box")]
#[repr(transparent)]
pub struct Box<T: ?Sized>(NonNull<T>);

unsafe impl<T: Send + ?Sized> Send for Box<T> {}
impl<T: ?Sized> core::marker::Unpin for Box<T> {}
unsafe impl<T: Sync + ?Sized> Sync for Box<T> {}

#[cfg(silk_rustc)]
impl<T: ?Sized + core::marker::Unsize<U>, U: ?Sized> core::ops::CoerceUnsized<Box<U>> for Box<T> {}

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
        Self(ptr)
    }

    #[inline]
    pub fn new_uninit() -> Box<MaybeUninit<T>> {
        let layout = Layout::new::<MaybeUninit<T>>();
        let ptr = alloc_layout_or_panic(layout, false).cast::<MaybeUninit<T>>();
        Box(ptr)
    }

    #[inline]
    pub fn new_zeroed() -> Box<MaybeUninit<T>> {
        let layout = Layout::new::<MaybeUninit<T>>();
        let ptr = alloc_layout_or_panic(layout, true).cast::<MaybeUninit<T>>();
        Box(ptr)
    }

    #[inline]
    pub fn pin(x: T) -> Pin<Box<T>> {
        Self::into_pin(Self::new(x))
    }

    #[inline]
    pub fn into_inner(boxed: Self) -> T {
        let boxed = ManuallyDrop::new(boxed);
        let layout = Layout::new::<T>();
        unsafe {
            let val = ptr::read(boxed.0.as_ptr());
            if layout.size() != 0 {
                dealloc(boxed.0.as_ptr() as *mut u8, layout);
            }
            val
        }
    }
}

impl<T> Box<[T]> {
    #[inline]
    pub fn new_uninit_slice(len: usize) -> Box<[MaybeUninit<T>]> {
        let layout = Layout::array::<MaybeUninit<T>>(len).expect("capacity overflow");
        let ptr = alloc_layout_or_panic(layout, false).cast::<MaybeUninit<T>>();
        let slice_ptr = NonNull::slice_from_raw_parts(ptr, len);
        Box(slice_ptr)
    }

    #[inline]
    pub fn new_zeroed_slice(len: usize) -> Box<[MaybeUninit<T>]> {
        let layout = Layout::array::<MaybeUninit<T>>(len).expect("capacity overflow");
        let ptr = alloc_layout_or_panic(layout, true).cast::<MaybeUninit<T>>();
        let slice_ptr = NonNull::slice_from_raw_parts(ptr, len);
        Box(slice_ptr)
    }
}

impl<T> Box<MaybeUninit<T>> {
    #[inline]
    pub unsafe fn assume_init(self) -> Box<T> {
        let raw = Box::into_raw(self);
        unsafe { Box::from_raw(raw as *mut T) }
    }
}

impl<T> Box<[MaybeUninit<T>]> {
    #[inline]
    pub unsafe fn assume_init(self) -> Box<[T]> {
        let raw = Box::into_raw(self);
        unsafe { Box::from_raw(raw as *mut [T]) }
    }
}

impl<T: ?Sized> Box<T> {
    #[inline]
    pub unsafe fn from_raw(raw: *mut T) -> Self {
        unsafe { Self(NonNull::new_unchecked(raw)) }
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

    #[inline]
    pub fn leak<'a>(b: Self) -> &'a mut T
    where
        T: 'a,
    {
        unsafe { &mut *Self::into_raw(b) }
    }

    #[inline]
    pub fn into_pin(boxed: Self) -> Pin<Self> {
        unsafe { Pin::new_unchecked(boxed) }
    }
}

impl Box<dyn Any> {
    #[inline]
    pub fn downcast<T: Any>(self) -> Result<Box<T>, Self> {
        if (*self).is::<T>() {
            unsafe {
                let raw: *mut dyn Any = Box::into_raw(self);
                Ok(Box::from_raw(raw as *mut T))
            }
        } else {
            Err(self)
        }
    }
}

impl Box<dyn Any + Send> {
    #[inline]
    pub fn downcast<T: Any>(self) -> Result<Box<T>, Self> {
        if (*self).is::<T>() {
            unsafe {
                let raw: *mut (dyn Any + Send) = Box::into_raw(self);
                Ok(Box::from_raw(raw as *mut T))
            }
        } else {
            Err(self)
        }
    }
}

impl Box<dyn Any + Send + Sync> {
    #[inline]
    pub fn downcast<T: Any>(self) -> Result<Box<T>, Self> {
        if (*self).is::<T>() {
            unsafe {
                let raw: *mut (dyn Any + Send + Sync) = Box::into_raw(self);
                Ok(Box::from_raw(raw as *mut T))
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
pub fn box_free<T: ?Sized>(b: Box<T>) {
    let ptr = Box::into_raw(b);
    unsafe {
        let size = mem::size_of_val(&*ptr);
        let align = mem::align_of_val(&*ptr);
        if size != 0 {
            dealloc(ptr as *mut u8, Layout::from_size_align_unchecked(size, align));
        }
    }
}

impl<#[cfg_attr(silk_rustc, may_dangle)] T: ?Sized> Drop for Box<T> {
    #[inline]
    fn drop(&mut self) {
        unsafe {
            let ptr = self.0.as_ptr();
            let size = mem::size_of_val(&*ptr);
            let align = mem::align_of_val(&*ptr);
            ptr::drop_in_place(ptr);
            if size != 0 {
                let layout = Layout::from_size_align_unchecked(size, align);
                dealloc(ptr as *mut u8, layout);
            }
        }
    }
}

impl<T: ?Sized> Deref for Box<T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        unsafe { self.0.as_ref() }
    }
}

impl<T: ?Sized> DerefMut for Box<T> {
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

impl<T: Clone> Clone for Box<T> {
    #[inline]
    fn clone(&self) -> Self {
        Self::new((**self).clone())
    }

    #[inline]
    fn clone_from(&mut self, source: &Self) {
        (**self).clone_from(&**source);
    }
}

impl<T: Clone> Clone for Box<[T]> {
    fn clone(&self) -> Self {
        Vec::from(&**self).into_boxed_slice()
    }
}

impl Clone for Box<str> {
    #[inline]
    fn clone(&self) -> Self {
        Self::from(&**self)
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
        Box(NonNull::slice_from_raw_parts(ptr, 0))
    }
}

impl Default for Box<str> {
    #[inline]
    fn default() -> Self {
        Self::from("")
    }
}

impl<T: ?Sized + PartialEq> PartialEq for Box<T> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        PartialEq::eq(&**self, &**other)
    }
}

impl<T: ?Sized + Eq> Eq for Box<T> {}

impl<T: ?Sized + PartialOrd> PartialOrd for Box<T> {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        PartialOrd::partial_cmp(&**self, &**other)
    }
}

impl<T: ?Sized + Ord> Ord for Box<T> {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        Ord::cmp(&**self, &**other)
    }
}

impl<T: ?Sized + Hash> Hash for Box<T> {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        (**self).hash(state);
    }
}

impl<T: ?Sized + fmt::Debug> fmt::Debug for Box<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, f)
    }
}

impl<T: ?Sized + fmt::Display> fmt::Display for Box<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&**self, f)
    }
}

impl<T: ?Sized> fmt::Pointer for Box<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Pointer::fmt(&self.0.as_ptr(), f)
    }
}

impl<T: ?Sized> AsRef<T> for Box<T> {
    #[inline]
    fn as_ref(&self) -> &T {
        self
    }
}

impl<T: ?Sized> AsMut<T> for Box<T> {
    #[inline]
    fn as_mut(&mut self) -> &mut T {
        self
    }
}

impl<T: ?Sized> Borrow<T> for Box<T> {
    #[inline]
    fn borrow(&self) -> &T {
        self
    }
}

impl<T: ?Sized> BorrowMut<T> for Box<T> {
    #[inline]
    fn borrow_mut(&mut self) -> &mut T {
        self
    }
}

impl<T: ?Sized> From<Box<T>> for Pin<Box<T>> {
    #[inline]
    fn from(boxed: Box<T>) -> Self {
        Box::into_pin(boxed)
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

impl From<Box<str>> for Box<[u8]> {
    #[inline]
    fn from(s: Box<str>) -> Self {
        unsafe { Self::from_raw(Box::into_raw(s) as *mut [u8]) }
    }
}

impl From<String> for Box<str> {
    #[inline]
    fn from(s: String) -> Self {
        s.into_boxed_str()
    }
}

impl<T> From<Vec<T>> for Box<[T]> {
    #[inline]
    fn from(v: Vec<T>) -> Self {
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

#[allow(deprecated)]
impl<E: core::error::Error> core::error::Error for Box<E> {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        core::error::Error::source(&**self)
    }

    fn description(&self) -> &str {
        core::error::Error::description(&**self)
    }

    fn cause(&self) -> Option<&dyn core::error::Error> {
        core::error::Error::cause(&**self)
    }
}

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

impl<T> IntoIterator for Box<[T]> {
    type Item = T;
    type IntoIter = crate::vec::IntoIter<T>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.into_vec().into_iter()
    }
}

impl<'a, T> IntoIterator for &'a mut Box<[T]> {
    type Item = &'a mut T;
    type IntoIter = core::slice::IterMut<'a, T>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}

impl<'a, T> IntoIterator for &'a Box<[T]> {
    type Item = &'a T;
    type IntoIter = core::slice::Iter<'a, T>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<I: Iterator + ?Sized> Iterator for Box<I> {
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

impl<I: DoubleEndedIterator + ?Sized> DoubleEndedIterator for Box<I> {
    #[inline]
    fn next_back(&mut self) -> Option<I::Item> {
        (**self).next_back()
    }
}

impl<I: ExactSizeIterator + ?Sized> ExactSizeIterator for Box<I> {
    #[inline]
    fn len(&self) -> usize {
        (**self).len()
    }
}

impl<I: core::iter::FusedIterator + ?Sized> core::iter::FusedIterator for Box<I> {}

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

impl<F: ?Sized + core::future::Future + core::marker::Unpin> core::future::Future for Box<F> {
    type Output = F::Output;

    fn poll(mut self: Pin<&mut Self>, cx: &mut core::task::Context<'_>) -> core::task::Poll<Self::Output> {
        F::poll(Pin::new(&mut *self), cx)
    }
}
