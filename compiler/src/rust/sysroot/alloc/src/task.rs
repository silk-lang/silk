//! Types and traits for working with asynchronous tasks (`Wake`).

use core::marker::{Send, Sync};
use core::sync::atomic::{AtomicUsize, Ordering};
use core::mem::ManuallyDrop;
use core::task::{RawWaker, RawWakerVTable, Waker};

use crate::boxed::Box;
use crate::sync::Arc;

/// The implementation of waking a task on an executor.
///
/// Under plain `rustc` this crate's `Arc` is not a stable receiver type (only the real `alloc`'s
/// is), so that build declares the same methods with an ordinary first parameter.
#[cfg(silk_rustc)]
pub trait Wake {
    /// Wake this task.
    fn wake(self: Arc<Self>);

    /// Wake this task without consuming the waker.
    fn wake_by_ref(self: &Arc<Self>) {
        Self::wake(self.clone());
    }
}

#[cfg(not(silk_rustc))]
pub trait Wake {
    /// Wake this task.
    fn wake(this: Arc<Self>);

    /// Wake this task without consuming the waker.
    fn wake_by_ref(this: &Arc<Self>) {
        Self::wake(this.clone());
    }
}

impl<W: Wake + Send + Sync + 'static> From<Arc<W>> for Waker {
    fn from(waker: Arc<W>) -> Waker {
        unsafe { Waker::from_raw(raw_waker(waker)) }
    }
}

impl<W: Wake + Send + Sync + 'static> From<Arc<W>> for RawWaker {
    fn from(waker: Arc<W>) -> RawWaker {
        raw_waker(waker)
    }
}

// The vtable must be a `'static` value shared by every `W`, so it cannot name `W`'s functions
// directly (that needs a promoted generic constant). Instead the waker's data points at a shared
// heap header that holds the `Arc<W>` pointer and `W`'s functions. Every clone of the waker owns
// one strong count of the `Arc`, exactly as with a direct `Arc` waker, and one count of the header.
struct ArcWakerHeader {
    wakers: AtomicUsize,
    arc: *const (),
    increment: unsafe fn(*const ()),
    wake: unsafe fn(*const ()),
    wake_by_ref: unsafe fn(*const ()),
    decrement: unsafe fn(*const ()),
}

static ARC_WAKER_VTABLE: RawWakerVTable =
    RawWakerVTable::new(header_clone, header_wake, header_wake_by_ref, header_drop);

unsafe fn increment<W: Wake + Send + Sync + 'static>(arc: *const ()) {
    unsafe { Arc::increment_strong_count(arc as *const W) };
}

unsafe fn wake<W: Wake + Send + Sync + 'static>(arc: *const ()) {
    let waker = unsafe { Arc::from_raw(arc as *const W) };
    <W as Wake>::wake(waker);
}

unsafe fn wake_by_ref<W: Wake + Send + Sync + 'static>(arc: *const ()) {
    let waker = unsafe { ManuallyDrop::new(Arc::from_raw(arc as *const W)) };
    <W as Wake>::wake_by_ref(&waker);
}

unsafe fn decrement<W: Wake + Send + Sync + 'static>(arc: *const ()) {
    unsafe { Arc::decrement_strong_count(arc as *const W) };
}

/// Releases one waker's share of the header, freeing it with the last one.
unsafe fn release_header(header: *const ArcWakerHeader) {
    if unsafe { &*header }.wakers.fetch_sub(1, Ordering::AcqRel) == 1 {
        drop(unsafe { Box::from_raw(header as *mut ArcWakerHeader) });
    }
}

unsafe fn header_clone(data: *const ()) -> RawWaker {
    let header = unsafe { &*(data as *const ArcWakerHeader) };
    unsafe { (header.increment)(header.arc) };
    header.wakers.fetch_add(1, Ordering::Relaxed);
    RawWaker::new(data, &ARC_WAKER_VTABLE)
}

unsafe fn header_wake(data: *const ()) {
    let header = data as *const ArcWakerHeader;
    let (arc, wake) = unsafe { ((*header).arc, (*header).wake) };
    unsafe { release_header(header) };
    unsafe { wake(arc) };
}

unsafe fn header_wake_by_ref(data: *const ()) {
    let header = unsafe { &*(data as *const ArcWakerHeader) };
    unsafe { (header.wake_by_ref)(header.arc) };
}

unsafe fn header_drop(data: *const ()) {
    let header = data as *const ArcWakerHeader;
    let (arc, decrement) = unsafe { ((*header).arc, (*header).decrement) };
    unsafe { release_header(header) };
    unsafe { decrement(arc) };
}

#[inline(always)]
fn raw_waker<W: Wake + Send + Sync + 'static>(waker: Arc<W>) -> RawWaker {
    let header = Box::new(ArcWakerHeader {
        wakers: AtomicUsize::new(1),
        arc: Arc::into_raw(waker) as *const (),
        increment: increment::<W>,
        wake: wake::<W>,
        wake_by_ref: wake_by_ref::<W>,
        decrement: decrement::<W>,
    });
    RawWaker::new(Box::into_raw(header) as *const (), &ARC_WAKER_VTABLE)
}
