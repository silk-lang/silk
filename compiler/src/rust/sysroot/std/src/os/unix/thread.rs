//! The C library's side of a thread.

use crate::sys::unix::pthread_t;
use crate::thread::JoinHandle;

/// The C library's handle of a thread.
#[allow(deprecated)]
pub type RawPthread = pthread_t;

/// Access to the C library's handle of a thread.
pub trait JoinHandleExt {
    /// The handle of the thread.
    fn as_pthread_t(&self) -> RawPthread;
    /// The handle of the thread, which must be joined or detached by the caller.
    fn into_pthread_t(self) -> RawPthread;
}

impl<T> JoinHandleExt for JoinHandle<T> {
    fn as_pthread_t(&self) -> RawPthread {
        self.raw_handle()
    }

    fn into_pthread_t(self) -> RawPthread {
        self.into_raw_handle()
    }
}
