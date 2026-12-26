use core::any::Any;
use alloc_crate::boxed::Box;
use alloc_crate::sync::Arc;
use core::fmt;
use core::marker::PhantomData;
use core::panic::AssertUnwindSafe;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::sync::Mutex;
use crate::thread::{Builder, JoinInner, Thread};

pub(crate) struct ScopeData {
    pub(crate) num_running_threads: AtomicUsize,
    pub(crate) a_thread_panicked: AtomicBool,
    pub(crate) main_thread: Thread,
}

impl ScopeData {
    pub(crate) fn increment_num_running_threads(&self, panic: bool) {
        if panic {
            self.a_thread_panicked.store(true, Ordering::Relaxed);
        }
        self.num_running_threads.fetch_add(1, Ordering::Relaxed);
    }

    pub(crate) fn decrement_num_running_threads(&self, panic: bool) {
        if panic {
            self.a_thread_panicked.store(true, Ordering::Relaxed);
        }
        if self.num_running_threads.fetch_sub(1, Ordering::Release) == 1 {
            self.main_thread.unpark();
        }
    }
}

pub struct Scope<'scope, 'env: 'scope> {
    data: Arc<ScopeData>,
    scope: PhantomData<&'scope mut &'scope ()>,
    env: PhantomData<&'env mut &'env ()>,
}

pub struct ScopedJoinHandle<'scope, T> {
    pub(crate) inner: JoinInner<'scope, T>,
    pub(crate) thread: Thread,
}

impl<'scope, 'env> Scope<'scope, 'env> {
    pub fn spawn<F, T>(&'scope self, f: F) -> ScopedJoinHandle<'scope, T>
    where
        F: FnOnce() -> T + Send + 'scope,
        T: Send + 'scope,
    {
        Builder::new()
            .spawn_scoped(self, f)
            .expect("failed to spawn scoped thread")
    }
}

impl<'scope, T> ScopedJoinHandle<'scope, T> {
    #[inline]
    pub fn thread(&self) -> &Thread {
        &self.thread
    }

    #[inline]
    pub fn is_finished(&self) -> bool {
        self.inner.is_finished()
    }

    #[inline]
    pub fn join(self) -> crate::thread::Result<T> {
        self.inner.join()
    }
}

impl<T> fmt::Debug for ScopedJoinHandle<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ScopedJoinHandle").finish_non_exhaustive()
    }
}

impl fmt::Debug for Scope<'_, '_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Scope")
            .field("num_running_threads", &self.data.num_running_threads.load(Ordering::Relaxed))
            .finish()
    }
}

#[track_caller]
pub fn scope<'env, F, T>(f: F) -> T
where
    F: for<'scope> FnOnce(&'scope Scope<'scope, 'env>) -> T,
{
    let scope = Scope {
        data: Arc::new(ScopeData {
            num_running_threads: AtomicUsize::new(0),
            a_thread_panicked: AtomicBool::new(false),
            main_thread: crate::thread::current(),
        }),
        scope: PhantomData,
        env: PhantomData,
    };

    let result = crate::panic::catch_unwind(AssertUnwindSafe(|| f(&scope)));

    while scope.data.num_running_threads.load(Ordering::Acquire) > 0 {
        crate::thread::park();
    }

    match result {
        Err(e) => crate::panic::resume_unwind(e),
        Ok(_) if scope.data.a_thread_panicked.load(Ordering::Relaxed) => {
            panic!("a scoped thread panicked");
        }
        Ok(res) => res,
    }
}

impl<'scope, 'env> Scope<'scope, 'env> {
    pub(crate) fn data(&self) -> &Arc<ScopeData> {
        &self.data
    }
}

const _: () = {
    let _ = core::mem::size_of::<Mutex<Option<Box<dyn Any + Send>>>>();
};

unsafe impl<T> Send for ScopedJoinHandle<'_, T> {}
unsafe impl<T> Sync for ScopedJoinHandle<'_, T> {}
impl<T> !core::panic::UnwindSafe for ScopedJoinHandle<'_, T> {}
impl<T> !core::panic::RefUnwindSafe for ScopedJoinHandle<'_, T> {}
