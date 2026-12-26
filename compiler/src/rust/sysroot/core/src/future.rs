//! Asynchronous values (`Future`, `IntoFuture`, `pending`, `ready`, `poll_fn`).

use crate::marker::{PhantomData, Unpin};
use crate::ops::{DerefMut, FnMut};
use crate::option::Option::{self, None, Some};
use crate::pin::Pin;
use crate::task::{Context, Poll};

/// A future represents an asynchronous computation.
#[cfg_attr(silk_rustc, lang = "future_trait")]
pub trait Future {
    type Output;

    #[cfg_attr(silk_rustc, lang = "poll")]
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output>;
}

impl<F: ?Sized + Future + Unpin> Future for &mut F {
    type Output = F::Output;

    #[inline]
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        F::poll(Pin::new(&mut **self), cx)
    }
}

impl<P> Future for Pin<P>
where
    P: DerefMut,
    P::Target: Future,
{
    type Output = <P::Target as Future>::Output;

    #[inline]
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        unsafe { self.get_unchecked_mut() }.as_mut().poll(cx)
    }
}

/// Conversion into a `Future`.
#[cfg_attr(silk_rustc, lang = "into_future_trait")]
pub trait IntoFuture {
    type Output;
    type IntoFuture: Future<Output = Self::Output>;

    #[cfg_attr(silk_rustc, lang = "into_future")]
    fn into_future(self) -> Self::IntoFuture;
}

impl<F: Future> IntoFuture for F {
    type Output = F::Output;
    type IntoFuture = F;

    #[inline]
    fn into_future(self) -> F {
        self
    }
}

/// A future which never resolves, representing a computation that never finishes.
pub struct Pending<T> {
    _data: PhantomData<fn() -> T>,
}

#[inline]
pub fn pending<T>() -> Pending<T> {
    Pending { _data: PhantomData }
}

impl<T> Future for Pending<T> {
    type Output = T;
    #[inline]
    fn poll(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<T> {
        Poll::Pending
    }
}

/// A future that is immediately ready with a value.
pub struct Ready<T>(Option<T>);

impl<T> Unpin for Ready<T> {}

impl<T> Ready<T> {
    /// The value, unless the future was polled to completion already.
    #[inline]
    #[cfg_attr(silk_rustc, track_caller)]
    pub fn into_inner(self) -> T {
        self.0.expect("Called `into_inner()` on `Ready` after completion")
    }
}

impl<T: Clone> Clone for Ready<T> {
    #[inline]
    fn clone(&self) -> Self {
        Ready(self.0.clone())
    }
}

impl<T: crate::fmt::Debug> crate::fmt::Debug for Ready<T> {
    fn fmt(&self, f: &mut crate::fmt::Formatter<'_>) -> crate::fmt::Result {
        f.debug_tuple("Ready").field(&self.0).finish()
    }
}

impl<T> Clone for Pending<T> {
    #[inline]
    fn clone(&self) -> Self {
        pending()
    }
}

impl<T> crate::fmt::Debug for Pending<T> {
    fn fmt(&self, f: &mut crate::fmt::Formatter<'_>) -> crate::fmt::Result {
        f.debug_struct("Pending").finish()
    }
}

#[inline]
pub fn ready<T>(t: T) -> Ready<T> {
    Ready(Some(t))
}

impl<T> Future for Ready<T> {
    type Output = T;
    #[inline]
    fn poll(mut self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<T> {
        match self.0.take() {
            Some(v) => Poll::Ready(v),
            None => crate::panicking::panic("`Ready` polled after completion"),
        }
    }
}

/// A future that wraps a function returning `Poll<T>`.
pub struct PollFn<F> {
    f: F,
}

impl<F: Unpin> Unpin for PollFn<F> {}

#[inline]
pub fn poll_fn<T, F: FnMut(&mut Context<'_>) -> Poll<T>>(f: F) -> PollFn<F> {
    PollFn { f }
}

impl<T, F: FnMut(&mut Context<'_>) -> Poll<T>> Future for PollFn<F> {
    type Output = T;
    #[inline]
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<T> {
        let me = unsafe { self.get_unchecked_mut() };
        (me.f)(cx)
    }
}

impl<F> crate::fmt::Debug for PollFn<F> {
    fn fmt(&self, f: &mut crate::fmt::Formatter<'_>) -> crate::fmt::Result {
        f.debug_struct("PollFn").finish()
    }
}
