use core::cell::UnsafeCell;
use core::fmt;
use core::ops::{Deref, DerefMut};
use core::sync::atomic::{AtomicBool, Ordering};

use crate::sync::{LockResult, PoisonError, TryLockError, TryLockResult};

pub(crate) use imp::RawMutex;

#[cfg(target_os = "linux")]
mod imp {
    use core::sync::atomic::{AtomicU32, Ordering};
    use crate::sys::unix::{futex_wait, futex_wake_one};

    pub struct RawMutex {
        pub(crate) state: AtomicU32, // 0 = unlocked, 1 = locked, 2 = contended
    }

    impl RawMutex {
        pub const fn new() -> Self {
            Self {
                state: AtomicU32::new(0),
            }
        }

        #[inline]
        pub fn try_lock(&self) -> bool {
            self.state
                .compare_exchange(0, 1, Ordering::Acquire, Ordering::Relaxed)
                .is_ok()
        }

        #[inline]
        pub fn lock(&self) {
            if self
                .state
                .compare_exchange(0, 1, Ordering::Acquire, Ordering::Relaxed)
                .is_err()
            {
                self.lock_contended();
            }
        }

        #[cold]
        fn lock_contended(&self) {
            let mut spin = 0u32;
            loop {
                let state = self.state.load(Ordering::Relaxed);
                if state == 0 {
                    if self
                        .state
                        .compare_exchange_weak(0, 1, Ordering::Acquire, Ordering::Relaxed)
                        .is_ok()
                    {
                        return;
                    }
                    continue;
                }
                if state == 1 && spin < 100 {
                    spin += 1;
                    core::hint::spin_loop();
                    continue;
                }
                if state != 2
                    && self
                        .state
                        .compare_exchange(1, 2, Ordering::Relaxed, Ordering::Relaxed)
                        .is_err()
                {
                    continue;
                }
                unsafe {
                    let _ = futex_wait(&self.state, 2, None);
                }
                // After waking, acquire with state=2 so other potential sleepers stay aware.
                if self.state.swap(2, Ordering::Acquire) == 0 {
                    return;
                }
            }
        }

        #[inline]
        pub unsafe fn unlock(&self) {
            if self.state.swap(0, Ordering::Release) == 2 {
                unsafe {
                    let _ = futex_wake_one(&self.state);
                }
            }
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod imp {
    use alloc_crate::boxed::Box;
    use core::cell::UnsafeCell;
    use core::ptr;
    use core::sync::atomic::{AtomicPtr, Ordering};
    use crate::sys::unix::{
        pthread_mutex_destroy, pthread_mutex_init, pthread_mutex_lock, pthread_mutex_trylock,
        pthread_mutex_unlock, PthreadMutex,
    };

    pub struct RawMutex {
        ptr: AtomicPtr<UnsafeCell<PthreadMutex>>,
    }

    impl RawMutex {
        pub const fn new() -> Self {
            Self {
                ptr: AtomicPtr::new(ptr::null_mut()),
            }
        }

        fn get(&self) -> *mut PthreadMutex {
            let p = self.ptr.load(Ordering::Acquire);
            if !p.is_null() {
                return unsafe { (*p).get() };
            }
            let boxed = Box::new(UnsafeCell::new(PthreadMutex::new()));
            unsafe {
                let _ = pthread_mutex_init((*boxed).get(), ptr::null());
            }
            let raw = Box::into_raw(boxed);
            match self
                .ptr
                .compare_exchange(ptr::null_mut(), raw, Ordering::AcqRel, Ordering::Acquire)
            {
                Ok(_) => unsafe { (*raw).get() },
                Err(existing) => {
                    unsafe {
                        let _ = pthread_mutex_destroy((*raw).get());
                        drop(Box::from_raw(raw));
                        (*existing).get()
                    }
                }
            }
        }

        pub fn try_lock(&self) -> bool {
            unsafe { pthread_mutex_trylock(self.get()) == 0 }
        }

        pub fn lock(&self) {
            unsafe {
                let rc = pthread_mutex_lock(self.get());
                assert_eq!(rc, 0, "pthread_mutex_lock failed");
            }
        }

        pub unsafe fn unlock(&self) {
            unsafe {
                let _ = pthread_mutex_unlock(self.get());
            }
        }
    }

    impl Drop for RawMutex {
        fn drop(&mut self) {
            let p = *self.ptr.get_mut();
            if !p.is_null() {
                unsafe {
                    let _ = pthread_mutex_destroy((*p).get());
                    drop(Box::from_raw(p));
                }
            }
        }
    }
}

pub struct Mutex<T: ?Sized> {
    inner: imp::RawMutex,
    poison: AtomicBool,
    data: UnsafeCell<T>,
}

unsafe impl<T: ?Sized + Send> Send for Mutex<T> {}
unsafe impl<T: ?Sized + Send> Sync for Mutex<T> {}

pub struct MutexGuard<'a, T: ?Sized + 'a> {
    lock: &'a Mutex<T>,
    panicking: bool,
    _not_send: core::marker::PhantomData<*mut ()>,
}

unsafe impl<T: ?Sized + Sync> Sync for MutexGuard<'_, T> {}

impl<T> Mutex<T> {
    #[inline]
    pub const fn new(t: T) -> Mutex<T> {
        Mutex {
            inner: imp::RawMutex::new(),
            poison: AtomicBool::new(false),
            data: UnsafeCell::new(t),
        }
    }

    #[inline]
    pub fn into_inner(self) -> LockResult<T> {
        let poisoned = self.is_poisoned();
        let data = self.data.into_inner();
        if poisoned {
            Err(PoisonError::new(data))
        } else {
            Ok(data)
        }
    }
}

impl<T: ?Sized> Mutex<T> {
    #[inline]
    pub fn lock(&self) -> LockResult<MutexGuard<'_, T>> {
        self.inner.lock();
        MutexGuard::new(self)
    }

    #[inline]
    pub fn try_lock(&self) -> TryLockResult<MutexGuard<'_, T>> {
        if self.inner.try_lock() {
            Ok(MutexGuard::new(self)?)
        } else {
            Err(TryLockError::WouldBlock)
        }
    }

    #[inline]
    pub fn is_poisoned(&self) -> bool {
        self.poison.load(Ordering::Relaxed)
    }

    #[inline]
    pub fn clear_poison(&self) {
        self.poison.store(false, Ordering::Relaxed);
    }

    #[inline]
    pub fn get_mut(&mut self) -> LockResult<&mut T> {
        let poisoned = self.is_poisoned();
        let data = self.data.get_mut();
        if poisoned {
            Err(PoisonError::new(data))
        } else {
            Ok(data)
        }
    }
}

impl<T: Default> Default for Mutex<T> {
    #[inline]
    fn default() -> Mutex<T> {
        Mutex::new(Default::default())
    }
}

impl<T: ?Sized + fmt::Debug> fmt::Debug for Mutex<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut d = f.debug_struct("Mutex");
        match self.try_lock() {
            Ok(guard) => {
                d.field("data", &&*guard);
            }
            Err(TryLockError::Poisoned(err)) => {
                d.field("data", &&**err.get_ref());
            }
            Err(TryLockError::WouldBlock) => {
                d.field("data", &"<locked>");
            }
        }
        d.field("poisoned", &self.is_poisoned());
        d.finish_non_exhaustive()
    }
}

impl<'mutex, T: ?Sized> MutexGuard<'mutex, T> {
    fn new(lock: &'mutex Mutex<T>) -> LockResult<MutexGuard<'mutex, T>> {
        let guard = MutexGuard {
            lock,
            panicking: crate::thread::panicking(),
            _not_send: core::marker::PhantomData,
        };
        if lock.is_poisoned() {
            Err(PoisonError::new(guard))
        } else {
            Ok(guard)
        }
    }

    #[inline]
    pub(crate) unsafe fn unlock_raw(self) -> &'mutex Mutex<T> {
        let lock = self.lock;
        let poisoned_now = !self.panicking && crate::thread::panicking();
        if poisoned_now {
            lock.poison.store(true, Ordering::Relaxed);
        }
        core::mem::forget(self);
        unsafe {
            lock.inner.unlock();
        }
        lock
    }
}

impl<T: ?Sized> Deref for MutexGuard<'_, T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        unsafe { &*self.lock.data.get() }
    }
}

impl<T: ?Sized> DerefMut for MutexGuard<'_, T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut T {
        unsafe { &mut *self.lock.data.get() }
    }
}

impl<T: ?Sized> Drop for MutexGuard<'_, T> {
    #[inline]
    fn drop(&mut self) {
        if !self.panicking && crate::thread::panicking() {
            self.lock.poison.store(true, Ordering::Relaxed);
        }
        unsafe {
            self.lock.inner.unlock();
        }
    }
}

impl<T: ?Sized + fmt::Debug> fmt::Debug for MutexGuard<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, f)
    }
}

impl<T: ?Sized + fmt::Display> fmt::Display for MutexGuard<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        (**self).fmt(f)
    }
}
