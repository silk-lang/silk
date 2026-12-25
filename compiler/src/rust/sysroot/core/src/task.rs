//! Types and traits for working with asynchronous tasks (`Poll`, `Context`, `Waker`).

use crate::clone::Clone;
use crate::cmp::{Eq, PartialEq};
use crate::convert::{From, Infallible};
use crate::fmt;
use crate::marker::{Copy, PhantomData, Send, Sync};
use crate::ops::{ControlFlow, Drop, FnOnce, FromResidual, Try};
use crate::option::Option::{self, None, Some};
use crate::result::Result::{self, Err, Ok};

/// Indicates whether a value is available or if the current task has been scheduled to receive it later.
#[derive(Hash, PartialOrd, Ord)]
#[cfg_attr(silk_rustc, lang = "Poll")]
pub enum Poll<T> {
    #[cfg_attr(silk_rustc, lang = "Ready")]
    Ready(T),
    #[cfg_attr(silk_rustc, lang = "Pending")]
    Pending,
}

pub use Poll::{Pending, Ready};

impl<T> Poll<T> {
    #[inline]
    pub const fn is_ready(&self) -> bool {
        matches!(*self, Ready(_))
    }

    #[inline]
    pub const fn is_pending(&self) -> bool {
        !self.is_ready()
    }

    #[inline]
    pub fn map<U, F: FnOnce(T) -> U>(self, f: F) -> Poll<U> {
        match self {
            Ready(t) => Ready(f(t)),
            Pending => Pending,
        }
    }
}

impl<T, E> Poll<Result<T, E>> {
    #[inline]
    pub fn map_ok<U, F: FnOnce(T) -> U>(self, f: F) -> Poll<Result<U, E>> {
        match self {
            Ready(Ok(t)) => Ready(Ok(f(t))),
            Ready(Err(e)) => Ready(Err(e)),
            Pending => Pending,
        }
    }

    #[inline]
    pub fn map_err<U, F: FnOnce(E) -> U>(self, f: F) -> Poll<Result<T, U>> {
        match self {
            Ready(Ok(t)) => Ready(Ok(t)),
            Ready(Err(e)) => Ready(Err(f(e))),
            Pending => Pending,
        }
    }
}

impl<T, E> Poll<Option<Result<T, E>>> {
    #[inline]
    pub fn map_err<U, F: FnOnce(E) -> U>(self, f: F) -> Poll<Option<Result<T, U>>> {
        match self {
            Ready(Some(Ok(t))) => Ready(Some(Ok(t))),
            Ready(Some(Err(e))) => Ready(Some(Err(f(e)))),
            Ready(None) => Ready(None),
            Pending => Pending,
        }
    }

    #[inline]
    pub fn map_ok<U, F: FnOnce(T) -> U>(self, f: F) -> Poll<Option<Result<U, E>>> {
        match self {
            Ready(Some(Ok(t))) => Ready(Some(Ok(f(t)))),
            Ready(Some(Err(e))) => Ready(Some(Err(e))),
            Ready(None) => Ready(None),
            Pending => Pending,
        }
    }
}

impl<T, E> Try for Poll<Result<T, E>> {
    type Output = Poll<T>;
    type Residual = Result<Infallible, E>;

    #[inline]
    fn from_output(output: Poll<T>) -> Self {
        output.map(Ok)
    }

    #[inline]
    fn branch(self) -> ControlFlow<Result<Infallible, E>, Poll<T>> {
        match self {
            Ready(Ok(t)) => ControlFlow::Continue(Ready(t)),
            Ready(Err(e)) => ControlFlow::Break(Err(e)),
            Pending => ControlFlow::Continue(Pending),
        }
    }
}

impl<T, E, F: From<E>> FromResidual<Result<Infallible, E>> for Poll<Result<T, F>> {
    #[inline]
    fn from_residual(residual: Result<Infallible, E>) -> Self {
        match residual {
            Err(e) => Ready(Err(From::from(e))),
        }
    }
}

impl<T, E> Try for Poll<Option<Result<T, E>>> {
    type Output = Poll<Option<T>>;
    type Residual = Result<Infallible, E>;

    #[inline]
    fn from_output(output: Poll<Option<T>>) -> Self {
        output.map(|x| x.map(Ok))
    }

    #[inline]
    fn branch(self) -> ControlFlow<Result<Infallible, E>, Poll<Option<T>>> {
        match self {
            Ready(Some(Ok(t))) => ControlFlow::Continue(Ready(Some(t))),
            Ready(Some(Err(e))) => ControlFlow::Break(Err(e)),
            Ready(None) => ControlFlow::Continue(Ready(None)),
            Pending => ControlFlow::Continue(Pending),
        }
    }
}

impl<T, E, F: From<E>> FromResidual<Result<Infallible, E>> for Poll<Option<Result<T, F>>> {
    #[inline]
    fn from_residual(residual: Result<Infallible, E>) -> Self {
        match residual {
            Err(e) => Ready(Some(Err(From::from(e)))),
        }
    }
}

impl<T: Clone> Clone for Poll<T> {
    #[inline]
    fn clone(&self) -> Self {
        match self {
            Ready(x) => Ready(x.clone()),
            Pending => Pending,
        }
    }
}
impl<T: Copy> Copy for Poll<T> {}
#[automatically_derived]
impl<T: PartialEq> PartialEq for Poll<T> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Ready(a), Ready(b)) => a == b,
            (Pending, Pending) => true,
            _ => false,
        }
    }
}
impl<T: Eq> Eq for Poll<T> {}
impl<T: fmt::Debug> fmt::Debug for Poll<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Ready(x) => f.debug_tuple("Ready").field(x).finish(),
            Pending => f.write_str("Pending"),
        }
    }
}

impl<T> From<T> for Poll<T> {
    #[inline]
    fn from(t: T) -> Poll<T> {
        Ready(t)
    }
}

/// A virtual function pointer table (vtable) that specifies the behavior of a `RawWaker`.
#[derive(Clone, Copy, Debug)]
pub struct RawWakerVTable {
    clone: unsafe fn(*const ()) -> RawWaker,
    wake: unsafe fn(*const ()),
    wake_by_ref: unsafe fn(*const ()),
    drop: unsafe fn(*const ()),
}

#[automatically_derived]
impl PartialEq for RawWakerVTable {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        crate::ptr::fn_addr_eq(self.clone, other.clone)
            && crate::ptr::fn_addr_eq(self.wake, other.wake)
            && crate::ptr::fn_addr_eq(self.wake_by_ref, other.wake_by_ref)
            && crate::ptr::fn_addr_eq(self.drop, other.drop)
    }
}
impl Eq for RawWakerVTable {}

impl RawWakerVTable {
    #[inline]
    #[rustc_promotable]
    pub const fn new(
        clone: unsafe fn(*const ()) -> RawWaker,
        wake: unsafe fn(*const ()),
        wake_by_ref: unsafe fn(*const ()),
        drop: unsafe fn(*const ()),
    ) -> Self {
        RawWakerVTable {
            clone,
            wake,
            wake_by_ref,
            drop,
        }
    }
}

/// A `RawWaker` allows the implementor of a task executor to create a `Waker`
/// which provides customized wakeup behavior.
#[derive(Debug)]
pub struct RawWaker {
    data: *const (),
    vtable: &'static RawWakerVTable,
}

#[automatically_derived]
impl PartialEq for RawWaker {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.data == other.data && self.vtable == other.vtable
    }
}
impl Eq for RawWaker {}

impl RawWaker {
    #[inline]
    #[rustc_promotable]
    pub const fn new(data: *const (), vtable: &'static RawWakerVTable) -> RawWaker {
        RawWaker { data, vtable }
    }
}

/// A `Waker` is a handle for waking up a task by notifying its executor that it is ready to be run.
#[repr(transparent)]
pub struct Waker {
    waker: RawWaker,
}

unsafe impl Send for Waker {}
unsafe impl Sync for Waker {}

impl Waker {
    #[inline]
    #[rustc_promotable]
    pub const unsafe fn new(data: *const (), vtable: &'static RawWakerVTable) -> Self {
        Waker { waker: RawWaker { data, vtable } }
    }

    #[inline]
    pub const unsafe fn from_raw(waker: RawWaker) -> Waker {
        Waker { waker }
    }

    #[inline]
    pub fn wake(self) {
        let wake = self.waker.vtable.wake;
        let data = self.waker.data;
        crate::mem::forget(self);
        unsafe { (wake)(data) };
    }

    #[inline]
    pub fn wake_by_ref(&self) {
        unsafe { (self.waker.vtable.wake_by_ref)(self.waker.data) };
    }

    #[inline]
    pub fn will_wake(&self, other: &Waker) -> bool {
        self.waker == other.waker
    }

    #[inline]
    pub fn data(&self) -> *const () {
        self.waker.data
    }

    #[inline]
    pub fn vtable(&self) -> &'static RawWakerVTable {
        self.waker.vtable
    }

    #[inline]
    pub const fn noop() -> &'static Waker {
        const NOOP_VTABLE: RawWakerVTable = RawWakerVTable::new(
            |p| RawWaker::new(p, &NOOP_VTABLE),
            |_| {},
            |_| {},
            |_| {},
        );
        static NOOP_WAKER: Waker = Waker {
            waker: RawWaker::new(crate::ptr::null(), &NOOP_VTABLE),
        };
        &NOOP_WAKER
    }
}

impl Clone for Waker {
    #[inline]
    fn clone(&self) -> Self {
        Waker {
            waker: unsafe { (self.waker.vtable.clone)(self.waker.data) },
        }
    }
}

impl Drop for Waker {
    #[inline]
    fn drop(&mut self) {
        unsafe { (self.waker.vtable.drop)(self.waker.data) };
    }
}

impl fmt::Debug for Waker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Waker")
            .field("data", &self.waker.data)
            .finish()
    }
}

/// The context of an asynchronous task (`Context`).
#[cfg_attr(silk_rustc, lang = "Context")]
pub struct Context<'a> {
    waker: &'a Waker,
    // Neither `Send` nor `Sync`.
    _marker: PhantomData<(fn(&'a ()) -> &'a (), *mut ())>,
}

impl<'a> Context<'a> {
    #[inline]
    pub const fn from_waker(waker: &'a Waker) -> Self {
        Context {
            waker,
            _marker: PhantomData,
        }
    }

    #[inline]
    pub const fn waker(&self) -> &'a Waker {
        self.waker
    }
}

impl fmt::Debug for Context<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Context").field("waker", &self.waker).finish()
    }
}

/// The value of a poll that is ready. Returns from the function when it is pending.
#[macro_export]
#[doc(hidden)]
macro_rules! __silk_ready {
    ($e:expr) => {
        match $e {
            $crate::task::Poll::Ready(t) => t,
            $crate::task::Poll::Pending => {
                return $crate::task::Poll::Pending;
            }
        }
    };
}

pub use crate::__silk_ready as ready;
