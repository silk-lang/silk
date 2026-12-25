//! Shareable mutable containers (`UnsafeCell`, `Cell`, `RefCell`, `OnceCell`, `LazyCell`).

use crate::clone::Clone;
use crate::cmp::{Eq, Ord, Ordering, PartialEq, PartialOrd};
use crate::convert::From;
use crate::default::Default;
use crate::fmt;
use crate::marker::{Copy, Send, Sync, Unsize};
use crate::mem;
use crate::ops::{CoerceUnsized, Deref, DerefMut, Drop, FnOnce};
use crate::option::Option::{self, None, Some};
use crate::ptr::NonNull;
use crate::result::Result::{self, Err, Ok};

/// The core primitive for interior mutability in Rust.
#[cfg_attr(silk_rustc, lang = "unsafe_cell")]
#[repr(transparent)]
pub struct UnsafeCell<T: ?Sized> {
    #[cfg(silk_rustc)]
    value: T,
    #[cfg(not(silk_rustc))]
    value: ::core::cell::UnsafeCell<T>,
}

#[cfg(silk_rustc)]
impl<T: ?Sized + Unsize<U>, U: ?Sized> CoerceUnsized<UnsafeCell<U>> for UnsafeCell<T> {}

unsafe impl<T: ?Sized + Send> Send for UnsafeCell<T> {}

impl<T> UnsafeCell<T> {
    /// Constructs a new instance of `UnsafeCell` which will wrap the specified value.
    #[inline(always)]
    pub const fn new(value: T) -> UnsafeCell<T> {
        #[cfg(silk_rustc)]
        {
            UnsafeCell { value }
        }
        #[cfg(not(silk_rustc))]
        {
            UnsafeCell {
                value: ::core::cell::UnsafeCell::new(value),
            }
        }
    }

    /// Replaces the value and returns the old one.
    #[inline]
    pub const unsafe fn replace(&self, value: T) -> T {
        crate::ptr::replace(self.get(), value)
    }

    /// Unwraps the value, consuming the cell.
    #[inline(always)]
    pub const fn into_inner(self) -> T {
        #[cfg(silk_rustc)]
        {
            self.value
        }
        #[cfg(not(silk_rustc))]
        {
            self.value.into_inner()
        }
    }
}

impl<T: ?Sized> UnsafeCell<T> {
    /// Gets a mutable pointer to the wrapped value.
    #[inline(always)]
    pub const fn get(&self) -> *mut T {
        #[cfg(silk_rustc)]
        {
            self as *const UnsafeCell<T> as *const T as *mut T
        }
        #[cfg(not(silk_rustc))]
        {
            self.value.get()
        }
    }

    /// Returns a mutable reference to the underlying data.
    #[inline(always)]
    pub const fn get_mut(&mut self) -> &mut T {
        #[cfg(silk_rustc)]
        {
            &mut self.value
        }
        #[cfg(not(silk_rustc))]
        {
            self.value.get_mut()
        }
    }

    /// Makes a cell reference of a mutable reference.
    #[inline(always)]
    pub const fn from_mut(value: &mut T) -> &mut UnsafeCell<T> {
        unsafe { &mut *(value as *mut T as *mut UnsafeCell<T>) }
    }

    /// Gets a shared reference to the value, which nothing may write to meanwhile.
    #[inline(always)]
    pub const unsafe fn as_ref_unchecked(&self) -> &T {
        &*self.get()
    }

    /// Gets an exclusive reference to the value, which nothing may access meanwhile.
    #[inline(always)]
    pub const unsafe fn as_mut_unchecked(&self) -> &mut T {
        &mut *self.get()
    }

    /// Gets a mutable pointer to the wrapped value from a raw pointer to `UnsafeCell<T>`.
    #[inline(always)]
    pub const fn raw_get(this: *const Self) -> *mut T {
        this as *const T as *mut T
    }
}

impl<T: Default> Default for UnsafeCell<T> {
    #[inline]
    fn default() -> Self {
        UnsafeCell::new(T::default())
    }
}

impl<T: ?Sized> fmt::Debug for UnsafeCell<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UnsafeCell").finish_non_exhaustive()
    }
}

/// A mutable memory location.
#[repr(transparent)]
pub struct Cell<T: ?Sized> {
    value: UnsafeCell<T>,
}

unsafe impl<T: ?Sized> Send for Cell<T> where T: Send {}

#[cfg(silk_rustc)]
impl<T: ?Sized + Unsize<U>, U: ?Sized> CoerceUnsized<Cell<U>> for Cell<T> {}

impl<T> Cell<T> {
    /// Creates a new `Cell` containing the given value.
    #[inline(always)]
    pub const fn new(value: T) -> Cell<T> {
        Cell {
            value: UnsafeCell::new(value),
        }
    }

    /// Sets the contained value.
    #[inline]
    pub fn set(&self, val: T) {
        let old = self.replace(val);
        drop(old);
    }

    /// Swaps the values of two `Cell`s.
    #[inline]
    pub fn swap(&self, other: &Self) {
        if crate::ptr::eq(self, other) {
            return;
        }
        unsafe {
            crate::ptr::swap_nonoverlapping(self.value.get(), other.value.get(), 1);
        }
    }

    /// Replaces the contained value with `val`, and returns the old contained value.
    #[inline]
    pub const fn replace(&self, val: T) -> T {
        mem::replace(unsafe { &mut *self.value.get() }, val)
    }

    /// Unwraps the value, consuming the cell.
    #[inline]
    pub const fn into_inner(self) -> T {
        self.value.into_inner()
    }

    /// Takes the value of the cell, leaving `Default::default()` in its place.
    #[inline]
    pub fn take(&self) -> T
    where
        T: Default,
    {
        self.replace(T::default())
    }
}

impl<T: Copy> Cell<T> {
    /// Returns a copy of the contained value.
    #[inline(always)]
    pub const fn get(&self) -> T {
        unsafe { *self.value.get() }
    }

    /// Updates the contained value using a function.
    #[inline]
    pub fn update(&self, f: impl FnOnce(T) -> T) {
        self.set(f(self.get()));
    }
}

impl<T: ?Sized> Cell<T> {
    /// Returns a raw pointer to the underlying data in this cell.
    #[inline(always)]
    pub const fn as_ptr(&self) -> *mut T {
        self.value.get()
    }

    /// Returns a mutable reference to the underlying data.
    #[inline(always)]
    pub const fn get_mut(&mut self) -> &mut T {
        self.value.get_mut()
    }

    /// Returns a `&Cell<T>` from a `&mut T`.
    #[inline(always)]
    pub const fn from_mut(t: &mut T) -> &Cell<T> {
        unsafe { &*(t as *mut T as *const Cell<T>) }
    }
}

impl<T> Cell<[T]> {
    /// Returns a `&[Cell<T>]` from a `&Cell<[T]>`.
    #[inline]
    pub const fn as_slice_of_cells(&self) -> &[Cell<T>] {
        unsafe { &*(self as *const Cell<[T]> as *const [Cell<T>]) }
    }
}

impl<T, const N: usize> Cell<[T; N]> {
    /// Returns a `&[Cell<T>; N]` from a `&Cell<[T; N]>`.
    #[inline]
    pub const fn as_array_of_cells(&self) -> &[Cell<T>; N] {
        unsafe { &*(self as *const Cell<[T; N]> as *const [Cell<T>; N]) }
    }
}

impl<T: Copy> Clone for Cell<T> {
    #[inline]
    fn clone(&self) -> Cell<T> {
        Cell::new(self.get())
    }
}

impl<T: Default> Default for Cell<T> {
    #[inline]
    fn default() -> Cell<T> {
        Cell::new(Default::default())
    }
}

impl<T: PartialEq + Copy> PartialEq for Cell<T> {
    #[inline]
    fn eq(&self, other: &Cell<T>) -> bool {
        self.get() == other.get()
    }
}

impl<T: Eq + Copy> Eq for Cell<T> {}

impl<T: PartialOrd + Copy> PartialOrd for Cell<T> {
    #[inline]
    fn partial_cmp(&self, other: &Cell<T>) -> crate::cmp::CmpOption<Ordering> {
        self.get().partial_cmp(&other.get())
    }
}

impl<T: Ord + Copy> Ord for Cell<T> {
    #[inline]
    fn cmp(&self, other: &Cell<T>) -> Ordering {
        self.get().cmp(&other.get())
    }
}

impl<T: fmt::Debug + Copy> fmt::Debug for Cell<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Cell").field("value", &self.get()).finish()
    }
}

// --- RefCell, Ref, RefMut ---

type BorrowFlag = isize;
const UNUSED: BorrowFlag = 0;

#[inline(always)]
fn is_writing(x: BorrowFlag) -> bool {
    x < UNUSED
}

#[inline(always)]
fn is_reading(x: BorrowFlag) -> bool {
    x > UNUSED
}

/// An error returned by `RefCell::try_borrow`.
pub struct BorrowError {
    _private: (),
}

impl Clone for BorrowError {
    fn clone(&self) -> Self {
        *self
    }
}
impl Copy for BorrowError {}
impl fmt::Debug for BorrowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BorrowError").finish()
    }
}
impl fmt::Display for BorrowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RefCell already mutably borrowed")
    }
}
impl crate::error::Error for BorrowError {}

/// An error returned by `RefCell::try_borrow_mut`.
pub struct BorrowMutError {
    _private: (),
}

impl Clone for BorrowMutError {
    fn clone(&self) -> Self {
        *self
    }
}
impl Copy for BorrowMutError {}
impl fmt::Debug for BorrowMutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BorrowMutError").finish()
    }
}
impl fmt::Display for BorrowMutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RefCell already borrowed")
    }
}
impl crate::error::Error for BorrowMutError {}

struct BorrowRef<'b> {
    borrow: &'b Cell<BorrowFlag>,
}

impl<'b> BorrowRef<'b> {
    #[inline]
    fn new(borrow: &'b Cell<BorrowFlag>) -> Option<BorrowRef<'b>> {
        let b = borrow.get().wrapping_add(1);
        if !is_reading(b) {
            None
        } else {
            borrow.set(b);
            Some(BorrowRef { borrow })
        }
    }

    #[inline]
    fn clone(&self) -> BorrowRef<'b> {
        let b = self.borrow.get();
        if !is_reading(b) {
            crate::panicking::panic("RefCell borrow flag corrupted");
        }
        self.borrow.set(b + 1);
        BorrowRef {
            borrow: self.borrow,
        }
    }
}

impl Drop for BorrowRef<'_> {
    #[inline]
    fn drop(&mut self) {
        let b = self.borrow.get();
        self.borrow.set(b - 1);
    }
}

struct BorrowRefMut<'b> {
    borrow: &'b Cell<BorrowFlag>,
}

impl<'b> BorrowRefMut<'b> {
    #[inline]
    fn new(borrow: &'b Cell<BorrowFlag>) -> Option<BorrowRefMut<'b>> {
        match borrow.get() {
            UNUSED => {
                borrow.set(UNUSED - 1);
                Some(BorrowRefMut { borrow })
            }
            _ => None,
        }
    }

    #[inline]
    fn clone(&self) -> BorrowRefMut<'b> {
        let b = self.borrow.get();
        if !is_writing(b) {
            crate::panicking::panic("RefCell mut borrow flag corrupted");
        }
        self.borrow.set(b - 1);
        BorrowRefMut {
            borrow: self.borrow,
        }
    }
}

impl Drop for BorrowRefMut<'_> {
    #[inline]
    fn drop(&mut self) {
        let b = self.borrow.get();
        self.borrow.set(b + 1);
    }
}

/// A mutable memory location with dynamically checked borrow rules.
pub struct RefCell<T: ?Sized> {
    borrow: Cell<BorrowFlag>,
    value: UnsafeCell<T>,
}

unsafe impl<T: ?Sized> Send for RefCell<T> where T: Send {}

#[cfg(silk_rustc)]
impl<T: ?Sized + Unsize<U>, U: ?Sized> CoerceUnsized<RefCell<U>> for RefCell<T> {}

impl<T> RefCell<T> {
    /// Creates a new `RefCell` containing `value`.
    #[inline]
    pub const fn new(value: T) -> RefCell<T> {
        RefCell {
            value: UnsafeCell::new(value),
            borrow: Cell::new(UNUSED),
        }
    }

    /// Consumes the `RefCell`, returning the wrapped value.
    #[inline]
    pub const fn into_inner(self) -> T {
        self.value.into_inner()
    }

    /// Replaces the wrapped value with a new one, returning the old value, without deinitializing either one.
    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    pub fn replace(&self, t: T) -> T {
        mem::replace(&mut *self.borrow_mut(), t)
    }

    /// Replaces the wrapped value with a new one computed from `f`, returning the old value.
    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    pub fn replace_with<F: FnOnce(&mut T) -> T>(&self, f: F) -> T {
        let mut_borrow = &mut *self.borrow_mut();
        let replacement = f(mut_borrow);
        mem::replace(mut_borrow, replacement)
    }

    /// Swaps the wrapped value of `self` with the wrapped value of `other`.
    #[inline]
    pub fn swap(&self, other: &Self) {
        mem::swap(&mut *self.borrow_mut(), &mut *other.borrow_mut());
    }

    /// Takes the wrapped value, leaving `Default::default()` in its place.
    #[inline]
    pub fn take(&self) -> T
    where
        T: Default,
    {
        self.replace(Default::default())
    }
}

impl<T: ?Sized> RefCell<T> {
    /// Immutably borrows the wrapped value. Panics if the value is currently mutably borrowed.
    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    pub fn borrow(&self) -> Ref<'_, T> {
        match self.try_borrow() {
            Ok(r) => r,
            Err(_) => crate::panicking::panic("RefCell already mutably borrowed"),
        }
    }

    /// Immutably borrows the wrapped value, returning an error if the value is currently mutably borrowed.
    #[inline]
    pub unsafe fn try_borrow_unguarded(&self) -> Result<&T, BorrowError> {
        if is_writing(self.borrow.get()) {
            Err(BorrowError { _private: () })
        } else {
            Ok(&*self.value.get())
        }
    }

    /// Immutably borrows the wrapped value, returning an error if it is mutably borrowed.
    #[inline]
    pub fn try_borrow(&self) -> Result<Ref<'_, T>, BorrowError> {
        match BorrowRef::new(&self.borrow) {
            Some(b) => {
                let value = unsafe { NonNull::new_unchecked(self.value.get()) };
                Ok(Ref { value, borrow: b })
            }
            None => Err(BorrowError { _private: () }),
        }
    }

    /// Mutably borrows the wrapped value. Panics if the value is currently borrowed.
    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    pub fn borrow_mut(&self) -> RefMut<'_, T> {
        match self.try_borrow_mut() {
            Ok(r) => r,
            Err(_) => crate::panicking::panic("RefCell already borrowed"),
        }
    }

    /// Mutably borrows the wrapped value, returning an error if the value is currently borrowed.
    #[inline]
    pub fn try_borrow_mut(&self) -> Result<RefMut<'_, T>, BorrowMutError> {
        match BorrowRefMut::new(&self.borrow) {
            Some(b) => {
                let value = unsafe { NonNull::new_unchecked(self.value.get()) };
                Ok(RefMut {
                    value,
                    borrow: b,
                    _marker: crate::marker::PhantomData,
                })
            }
            None => Err(BorrowMutError { _private: () }),
        }
    }

    /// Returns a raw pointer to the underlying data in this cell.
    #[inline]
    pub fn as_ptr(&self) -> *mut T {
        self.value.get()
    }

    /// Returns a mutable reference to the underlying data.
    #[inline]
    pub fn get_mut(&mut self) -> &mut T {
        self.value.get_mut()
    }
}

impl<T: Clone> Clone for RefCell<T> {
    #[inline]
    fn clone(&self) -> RefCell<T> {
        RefCell::new(self.borrow().clone())
    }
}

impl<T: Default> Default for RefCell<T> {
    #[inline]
    fn default() -> RefCell<T> {
        RefCell::new(Default::default())
    }
}

impl<T: PartialEq + ?Sized> PartialEq for RefCell<T> {
    #[inline]
    fn eq(&self, other: &RefCell<T>) -> bool {
        *self.borrow() == *other.borrow()
    }
}

impl<T: Eq + ?Sized> Eq for RefCell<T> {}

impl<T: PartialOrd + ?Sized> PartialOrd for RefCell<T> {
    #[inline]
    fn partial_cmp(&self, other: &RefCell<T>) -> crate::cmp::CmpOption<Ordering> {
        self.borrow().partial_cmp(&*other.borrow())
    }
}

impl<T: Ord + ?Sized> Ord for RefCell<T> {
    #[inline]
    fn cmp(&self, other: &RefCell<T>) -> Ordering {
        self.borrow().cmp(&*other.borrow())
    }
}

impl<T: fmt::Debug + ?Sized> fmt::Debug for RefCell<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.try_borrow() {
            Ok(r) => f.debug_struct("RefCell").field("value", &&*r).finish(),
            Err(_) => f
                .debug_struct("RefCell")
                .field("value", &"<borrowed>")
                .finish(),
        }
    }
}

/// Wraps a borrowed reference to a value in a `RefCell` box.
pub struct Ref<'b, T: ?Sized + 'b> {
    value: NonNull<T>,
    borrow: BorrowRef<'b>,
}

impl<'b, T: ?Sized> Deref for Ref<'b, T> {
    type Target = T;
    #[inline]
    fn deref(&self) -> &T {
        unsafe { self.value.as_ref() }
    }
}

impl<'b, T: ?Sized> Ref<'b, T> {
    #[inline]
    pub fn clone(orig: &Ref<'b, T>) -> Ref<'b, T> {
        Ref {
            value: orig.value,
            borrow: orig.borrow.clone(),
        }
    }

    #[inline]
    pub fn map<U: ?Sized, F>(orig: Ref<'b, T>, f: F) -> Ref<'b, U>
    where
        F: FnOnce(&T) -> &U,
    {
        Ref {
            value: <NonNull<U> as From<&U>>::from(f(&*orig)),
            borrow: orig.borrow,
        }
    }

    #[inline]
    pub fn filter_map<U: ?Sized, F>(orig: Ref<'b, T>, f: F) -> Result<Ref<'b, U>, Self>
    where
        F: FnOnce(&T) -> Option<&U>,
    {
        match f(&*orig) {
            Some(value) => Ok(Ref {
                value: <NonNull<U> as From<&U>>::from(value),
                borrow: orig.borrow,
            }),
            None => Err(orig),
        }
    }

    #[inline]
    pub fn map_split<U: ?Sized, V: ?Sized, F>(
        orig: Ref<'b, T>,
        f: F,
    ) -> (Ref<'b, U>, Ref<'b, V>)
    where
        F: FnOnce(&T) -> (&U, &V),
    {
        let (a, b) = f(&*orig);
        let va = <NonNull<U> as From<&U>>::from(a);
        let vb = <NonNull<V> as From<&V>>::from(b);
        let borrow = orig.borrow.clone();
        (
            Ref {
                value: va,
                borrow: orig.borrow,
            },
            Ref { value: vb, borrow },
        )
    }
}

impl<'b, T: fmt::Debug + ?Sized> fmt::Debug for Ref<'b, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, f)
    }
}

impl<'b, T: fmt::Display + ?Sized> fmt::Display for Ref<'b, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&**self, f)
    }
}

/// A wrapper type for a mutably borrowed value from a `RefCell<T>`.
pub struct RefMut<'b, T: ?Sized + 'b> {
    value: NonNull<T>,
    borrow: BorrowRefMut<'b>,
    _marker: crate::marker::PhantomData<&'b mut T>,
}

impl<'b, T: ?Sized> Deref for RefMut<'b, T> {
    type Target = T;
    #[inline]
    fn deref(&self) -> &T {
        unsafe { self.value.as_ref() }
    }
}

impl<'b, T: ?Sized> DerefMut for RefMut<'b, T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut T {
        unsafe { self.value.as_mut() }
    }
}

impl<'b, T: ?Sized> RefMut<'b, T> {
    #[inline]
    pub fn map<U: ?Sized, F>(mut orig: RefMut<'b, T>, f: F) -> RefMut<'b, U>
    where
        F: FnOnce(&mut T) -> &mut U,
    {
        let value = <NonNull<U> as From<&mut U>>::from(f(&mut *orig));
        RefMut {
            value,
            borrow: orig.borrow,
            _marker: crate::marker::PhantomData,
        }
    }

    #[inline]
    pub fn filter_map<U: ?Sized, F>(mut orig: RefMut<'b, T>, f: F) -> Result<RefMut<'b, U>, Self>
    where
        F: FnOnce(&mut T) -> Option<&mut U>,
    {
        let value = match f(&mut *orig) {
            Some(v) => <NonNull<U> as From<&mut U>>::from(v),
            None => return Err(orig),
        };
        Ok(RefMut {
            value,
            borrow: orig.borrow,
            _marker: crate::marker::PhantomData,
        })
    }

    #[inline]
    pub fn map_split<U: ?Sized, V: ?Sized, F>(
        mut orig: RefMut<'b, T>,
        f: F,
    ) -> (RefMut<'b, U>, RefMut<'b, V>)
    where
        F: FnOnce(&mut T) -> (&mut U, &mut V),
    {
        let (a, b) = f(&mut *orig);
        let va = <NonNull<U> as From<&mut U>>::from(a);
        let vb = <NonNull<V> as From<&mut V>>::from(b);
        let borrow = orig.borrow.clone();
        (
            RefMut {
                value: va,
                borrow: orig.borrow,
                _marker: crate::marker::PhantomData,
            },
            RefMut {
                value: vb,
                borrow,
                _marker: crate::marker::PhantomData,
            },
        )
    }
}

impl<'b, T: fmt::Debug + ?Sized> fmt::Debug for RefMut<'b, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, f)
    }
}

impl<'b, T: fmt::Display + ?Sized> fmt::Display for RefMut<'b, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&**self, f)
    }
}

/// A cell which can be written to only once.
pub struct OnceCell<T> {
    inner: UnsafeCell<Option<T>>,
}

unsafe impl<T: Send> Send for OnceCell<T> {}

impl<T> OnceCell<T> {
    #[inline]
    pub const fn new() -> OnceCell<T> {
        OnceCell {
            inner: UnsafeCell::new(None),
        }
    }

    #[inline]
    pub fn get(&self) -> Option<&T> {
        unsafe { &*self.inner.get() }.as_ref()
    }

    #[inline]
    pub fn get_mut(&mut self) -> Option<&mut T> {
        self.inner.get_mut().as_mut()
    }

    #[inline]
    pub fn set(&self, value: T) -> Result<(), T> {
        match self.try_insert(value) {
            Ok(_) => Ok(()),
            Err((_, value)) => Err(value),
        }
    }

    #[inline]
    pub fn try_insert(&self, value: T) -> Result<&T, (&T, T)> {
        if let Some(old) = self.get() {
            return Err((old, value));
        }
        let slot = unsafe { &mut *self.inner.get() };
        *slot = Some(value);
        Ok(match *slot {
            Some(ref v) => v,
            None => unsafe { crate::hint::unreachable_unchecked() },
        })
    }

    #[inline]
    pub fn get_or_init<F: FnOnce() -> T>(&self, f: F) -> &T {
        if let Some(val) = self.get() {
            return val;
        }
        let val = f();
        let _ = self.set(val);
        match self.get() {
            Some(v) => v,
            None => unsafe { crate::hint::unreachable_unchecked() },
        }
    }

    #[inline]
    pub fn get_or_try_init<F, E>(&self, f: F) -> Result<&T, E>
    where
        F: FnOnce() -> Result<T, E>,
    {
        if let Some(val) = self.get() {
            return Ok(val);
        }
        match f() {
            Ok(val) => {
                let _ = self.set(val);
                Ok(match self.get() {
                    Some(v) => v,
                    None => unsafe { crate::hint::unreachable_unchecked() },
                })
            }
            Err(e) => Err(e),
        }
    }

    #[inline]
    pub const fn into_inner(self) -> Option<T> {
        self.inner.into_inner()
    }

    #[inline]
    pub fn take(&mut self) -> Option<T> {
        mem::take(self.inner.get_mut())
    }
}

impl<T> Default for OnceCell<T> {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Clone> Clone for OnceCell<T> {
    #[inline]
    fn clone(&self) -> OnceCell<T> {
        let cell = OnceCell::new();
        if let Some(v) = self.get() {
            let _ = cell.set(v.clone());
        }
        cell
    }
}

impl<T: PartialEq> PartialEq for OnceCell<T> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.get() == other.get()
    }
}

impl<T: Eq> Eq for OnceCell<T> {}

impl<T: fmt::Debug> fmt::Debug for OnceCell<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("OnceCell").field(&self.get()).finish()
    }
}

impl<T> crate::convert::From<T> for OnceCell<T> {
    #[inline]
    fn from(value: T) -> Self {
        OnceCell {
            inner: UnsafeCell::new(Some(value)),
        }
    }
}

/// A value which is initialized on the first access.
pub struct LazyCell<T, F = fn() -> T> {
    state: UnsafeCell<LazyState<T, F>>,
}

enum LazyState<T, F> {
    Uninit(F),
    Init(T),
    Poisoned,
}

impl<T, F> LazyCell<T, F> {
    /// The value, if it is initialized.
    #[inline]
    pub fn get(this: &LazyCell<T, F>) -> Option<&T> {
        match unsafe { &*this.state.get() } {
            LazyState::Init(v) => Some(v),
            _ => None,
        }
    }

    /// The value for writing, if it is initialized.
    #[inline]
    pub fn get_mut(this: &mut LazyCell<T, F>) -> Option<&mut T> {
        match this.state.get_mut() {
            LazyState::Init(v) => Some(v),
            _ => None,
        }
    }
}

impl<T, F: FnOnce() -> T> LazyCell<T, F> {
    #[inline]
    pub const fn new(f: F) -> LazyCell<T, F> {
        LazyCell {
            state: UnsafeCell::new(LazyState::Uninit(f)),
        }
    }

    #[inline]
    pub fn force(this: &LazyCell<T, F>) -> &T {
        let state = unsafe { &mut *this.state.get() };
        match state {
            LazyState::Init(ref val) => return val,
            LazyState::Poisoned => crate::panicking::panic("LazyCell has previously panicked"),
            LazyState::Uninit(_) => {}
        }
        let f = match mem::replace(state, LazyState::Poisoned) {
            LazyState::Uninit(f) => f,
            _ => unsafe { crate::hint::unreachable_unchecked() },
        };
        let val = f();
        *state = LazyState::Init(val);
        match *state {
            LazyState::Init(ref v) => v,
            _ => unsafe { crate::hint::unreachable_unchecked() },
        }
    }

    #[inline]
    pub fn force_mut(this: &mut LazyCell<T, F>) -> &mut T {
        let _ = Self::force(this);
        match *this.state.get_mut() {
            LazyState::Init(ref mut v) => v,
            _ => unsafe { crate::hint::unreachable_unchecked() },
        }
    }
}

impl<T, F: FnOnce() -> T> Deref for LazyCell<T, F> {
    type Target = T;
    #[inline]
    fn deref(&self) -> &T {
        Self::force(self)
    }
}

impl<T, F: FnOnce() -> T> DerefMut for LazyCell<T, F> {
    #[inline]
    fn deref_mut(&mut self) -> &mut T {
        Self::force_mut(self)
    }
}

impl<T: Default> Default for LazyCell<T> {
    #[inline]
    fn default() -> Self {
        LazyCell::new(T::default)
    }
}

impl<T: fmt::Debug, F> fmt::Debug for LazyCell<T, F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match unsafe { &*self.state.get() } {
            LazyState::Init(v) => f.debug_tuple("LazyCell").field(v).finish(),
            LazyState::Uninit(_) => f.write_str("LazyCell(<uninit>)"),
            LazyState::Poisoned => f.write_str("LazyCell(<poisoned>)"),
        }
    }
}

macro_rules! cell_from {
    ($($cell:ident)*) => {$(
        impl<T> crate::convert::From<T> for $cell<T> {
            #[inline]
            fn from(value: T) -> Self {
                $cell::new(value)
            }
        }
    )*};
}

cell_from! { UnsafeCell Cell RefCell }

impl<T, F> crate::convert::From<T> for LazyCell<T, F> {
    #[inline]
    fn from(value: T) -> Self {
        LazyCell { state: UnsafeCell::new(LazyState::Init(value)) }
    }
}

impl<T> crate::convert::AsRef<[Cell<T>]> for Cell<[T]> {
    #[inline]
    fn as_ref(&self) -> &[Cell<T>] {
        self.as_slice_of_cells()
    }
}

impl<T, const N: usize> crate::convert::AsRef<[Cell<T>]> for Cell<[T; N]> {
    #[inline]
    fn as_ref(&self) -> &[Cell<T>] {
        self.as_array_of_cells()
    }
}

impl<T, const N: usize> crate::convert::AsRef<[Cell<T>; N]> for Cell<[T; N]> {
    #[inline]
    fn as_ref(&self) -> &[Cell<T>; N] {
        self.as_array_of_cells()
    }
}
