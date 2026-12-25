use crate::sys::unix::pthread_t;
use crate::thread::JoinHandle;

pub type RawPthread = pthread_t;

pub trait JoinHandleExt {
    fn as_pthread_t(&self) -> RawPthread;
    fn into_pthread_t(self) -> RawPthread;
}

impl<T> JoinHandleExt for JoinHandle<T> {
    #[inline]
    fn as_pthread_t(&self) -> RawPthread {
        self.native_id()
    }

    #[inline]
    fn into_pthread_t(self) -> RawPthread {
        self.into_native_id()
    }
}
