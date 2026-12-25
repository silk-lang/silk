use core::cell::UnsafeCell;
use core::fmt;
use core::ops::{Deref, DerefMut};
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use crate::sync::{LockResult, PoisonError, TryLockError, TryLockResult};
use crate::sys::unix::{futex_wait, futex_wake_all, futex_wake_one};

const WRITE_LOCKED: u32 = (1 << 30) - 1;
const LOCKED_MASK: u32 = (1 << 30) - 1;
const WRITERS_WAITING: u32 = 1 << 30;
const READERS_WAITING: u32 = 1 << 31;
const MAX_READERS: u32 = WRITE_LOCKED - 1;

struct RawRwLock {
    state: AtomicU32,
    writer_notify: AtomicU32,
}

impl RawRwLock {
    const fn new() -> Self {
        Self {
            state: AtomicU32::new(0),
            writer_notify: AtomicU32::new(0),
        }
    }

    #[inline]
    fn try_read(&self) -> bool {
        let mut s = self.state.load(Ordering::Relaxed);
        loop {
            if (s & LOCKED_MASK) >= MAX_READERS {
                return false;
            }
            if (s & WRITERS_WAITING) != 0 {
                return false;
            }
            match self
                .state
                .compare_exchange_weak(s, s + 1, Ordering::Acquire, Ordering::Relaxed)
            {
                Ok(_) => return true,
                Err(cur) => s = cur,
            }
        }
    }

    #[inline]
    fn read(&self) {
        let s = self.state.load(Ordering::Relaxed);
        if (s & LOCKED_MASK) < MAX_READERS
            && (s & WRITERS_WAITING) == 0
            && self
                .state
                .compare_exchange_weak(s, s + 1, Ordering::Acquire, Ordering::Relaxed)
                .is_ok()
        {
            return;
        }
        self.read_contended();
    }

    #[cold]
    fn read_contended(&self) {
        let mut s = self.state.load(Ordering::Relaxed);
        loop {
            if (s & LOCKED_MASK) < MAX_READERS && (s & WRITERS_WAITING) == 0 {
                match self.state.compare_exchange_weak(
                    s,
                    s + 1,
                    Ordering::Acquire,
                    Ordering::Relaxed,
                ) {
                    Ok(_) => return,
                    Err(cur) => {
                        s = cur;
                        continue;
                    }
                }
            }
            if (s & LOCKED_MASK) == MAX_READERS {
                panic!("too many active readers on RwLock");
            }
            let wait_val = s | READERS_WAITING;
            if (s & READERS_WAITING) == 0 {
                if let Err(cur) = self.state.compare_exchange_weak(
                    s,
                    wait_val,
                    Ordering::Relaxed,
                    Ordering::Relaxed,
                ) {
                    s = cur;
                    continue;
                }
            }
            #[cfg(target_os = "linux")]
            unsafe {
                let _ = futex_wait(&self.state, wait_val, None);
            }
            #[cfg(not(target_os = "linux"))]
            {
                crate::thread::yield_now();
            }
            s = self.state.load(Ordering::Relaxed);
        }
    }

    #[inline]
    unsafe fn read_unlock(&self) {
        let s = self.state.fetch_sub(1, Ordering::Release) - 1;
        if (s & LOCKED_MASK) == 0 && (s & WRITERS_WAITING) != 0 {
            self.wake_writer();
        }
    }

    #[inline]
    fn try_write(&self) -> bool {
        let mut s = self.state.load(Ordering::Relaxed);
        loop {
            if (s & LOCKED_MASK) != 0 {
                return false;
            }
            match self.state.compare_exchange_weak(
                s,
                s | WRITE_LOCKED,
                Ordering::Acquire,
                Ordering::Relaxed,
            ) {
                Ok(_) => return true,
                Err(cur) => s = cur,
            }
        }
    }

    #[inline]
    fn write(&self) {
        if self
            .state
            .compare_exchange_weak(0, WRITE_LOCKED, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            self.write_contended();
        }
    }

    #[cold]
    fn write_contended(&self) {
        let mut s = self.state.load(Ordering::Relaxed);
        // An unlock clears the flag and wakes one writer, which cannot know whether others sleep.
        let mut slept = 0;
        loop {
            if (s & LOCKED_MASK) == 0 {
                match self.state.compare_exchange_weak(
                    s,
                    s | WRITE_LOCKED | slept,
                    Ordering::Acquire,
                    Ordering::Relaxed,
                ) {
                    Ok(_) => return,
                    Err(cur) => {
                        s = cur;
                        continue;
                    }
                }
            }
            if (s & WRITERS_WAITING) == 0 {
                if let Err(cur) = self.state.compare_exchange_weak(
                    s,
                    s | WRITERS_WAITING,
                    Ordering::Relaxed,
                    Ordering::Relaxed,
                ) {
                    s = cur;
                    continue;
                }
            }
            // The number is read before the state is looked at again, so that an unlock in between
            // makes the wait return at once.
            let wn = self.writer_notify.load(Ordering::Acquire);
            s = self.state.load(Ordering::Relaxed);
            if (s & LOCKED_MASK) == 0 || (s & WRITERS_WAITING) == 0 {
                continue;
            }
            #[cfg(target_os = "linux")]
            unsafe {
                let _ = futex_wait(&self.writer_notify, wn, None);
            }
            #[cfg(not(target_os = "linux"))]
            {
                let _ = wn;
                crate::thread::yield_now();
            }
            slept = WRITERS_WAITING;
            s = self.state.load(Ordering::Relaxed);
        }
    }

    #[inline]
    unsafe fn write_unlock(&self) {
        let prev = self
            .state
            .fetch_and(!(WRITE_LOCKED | READERS_WAITING | WRITERS_WAITING), Ordering::Release);
        if (prev & READERS_WAITING) != 0 {
            #[cfg(target_os = "linux")]
            unsafe {
                let _ = futex_wake_all(&self.state);
            }
        }
        if (prev & WRITERS_WAITING) != 0 {
            self.writer_notify.fetch_add(1, Ordering::Release);
            #[cfg(target_os = "linux")]
            unsafe {
                let _ = futex_wake_one(&self.writer_notify);
            }
        }
    }

    /// Turns the lock of a writer into one of a reader.
    unsafe fn downgrade(&self) {
        let prev = self.state.fetch_sub(WRITE_LOCKED - 1, Ordering::Release);
        if (prev & READERS_WAITING) != 0 {
            let _ = self.state.fetch_and(!READERS_WAITING, Ordering::Relaxed);
            #[cfg(target_os = "linux")]
            unsafe {
                let _ = futex_wake_all(&self.state);
            }
        }
    }

    #[cold]
    fn wake_writer(&self) {
        let _ = self.state.fetch_and(!WRITERS_WAITING, Ordering::Release);
        self.writer_notify.fetch_add(1, Ordering::Release);
        #[cfg(target_os = "linux")]
        unsafe {
            let _ = futex_wake_one(&self.writer_notify);
        }
    }
}

pub struct RwLock<T: ?Sized> {
    inner: RawRwLock,
    poison: AtomicBool,
    data: UnsafeCell<T>,
}

unsafe impl<T: ?Sized + Send> Send for RwLock<T> {}
unsafe impl<T: ?Sized + Send + Sync> Sync for RwLock<T> {}

pub struct RwLockReadGuard<'a, T: ?Sized + 'a> {
    lock: &'a RwLock<T>,
    _not_send: core::marker::PhantomData<*mut ()>,
}

unsafe impl<T: ?Sized + Sync> Sync for RwLockReadGuard<'_, T> {}

pub struct RwLockWriteGuard<'a, T: ?Sized + 'a> {
    lock: &'a RwLock<T>,
    panicking: bool,
    _not_send: core::marker::PhantomData<*mut ()>,
}

unsafe impl<T: ?Sized + Sync> Sync for RwLockWriteGuard<'_, T> {}

impl<T> RwLock<T> {
    #[inline]
    pub const fn new(t: T) -> RwLock<T> {
        RwLock {
            inner: RawRwLock::new(),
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

impl<T: ?Sized> RwLock<T> {
    #[inline]
    pub fn read(&self) -> LockResult<RwLockReadGuard<'_, T>> {
        self.inner.read();
        let guard = RwLockReadGuard {
            lock: self,
            _not_send: core::marker::PhantomData,
        };
        if self.is_poisoned() {
            Err(PoisonError::new(guard))
        } else {
            Ok(guard)
        }
    }

    #[inline]
    pub fn try_read(&self) -> TryLockResult<RwLockReadGuard<'_, T>> {
        if self.inner.try_read() {
            let guard = RwLockReadGuard {
                lock: self,
                _not_send: core::marker::PhantomData,
            };
            if self.is_poisoned() {
                Err(TryLockError::Poisoned(PoisonError::new(guard)))
            } else {
                Ok(guard)
            }
        } else {
            Err(TryLockError::WouldBlock)
        }
    }

    #[inline]
    pub fn write(&self) -> LockResult<RwLockWriteGuard<'_, T>> {
        self.inner.write();
        let guard = RwLockWriteGuard {
            lock: self,
            panicking: crate::thread::panicking(),
            _not_send: core::marker::PhantomData,
        };
        if self.is_poisoned() {
            Err(PoisonError::new(guard))
        } else {
            Ok(guard)
        }
    }

    #[inline]
    pub fn try_write(&self) -> TryLockResult<RwLockWriteGuard<'_, T>> {
        if self.inner.try_write() {
            let guard = RwLockWriteGuard {
                lock: self,
                panicking: crate::thread::panicking(),
                _not_send: core::marker::PhantomData,
            };
            if self.is_poisoned() {
                Err(TryLockError::Poisoned(PoisonError::new(guard)))
            } else {
                Ok(guard)
            }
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

impl<T: Default> Default for RwLock<T> {
    #[inline]
    fn default() -> RwLock<T> {
        RwLock::new(Default::default())
    }
}

impl<T: ?Sized + fmt::Debug> fmt::Debug for RwLock<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut d = f.debug_struct("RwLock");
        match self.try_read() {
            Ok(guard) => {
                d.field("data", &&*guard);
            }
            Err(TryLockError::Poisoned(err)) => {
                d.field("data", &&**err.get_ref());
            }
            Err(TryLockError::WouldBlock) => {
                d.field("data", &format_args!("<locked>"));
            }
        }
        d.field("poisoned", &self.is_poisoned());
        d.finish_non_exhaustive()
    }
}

impl<T: ?Sized> Deref for RwLockReadGuard<'_, T> {
    type Target = T;
    #[inline]
    fn deref(&self) -> &T {
        unsafe { &*self.lock.data.get() }
    }
}

impl<T: ?Sized> Drop for RwLockReadGuard<'_, T> {
    #[inline]
    fn drop(&mut self) {
        unsafe {
            self.lock.inner.read_unlock();
        }
    }
}

impl<T: ?Sized + fmt::Debug> fmt::Debug for RwLockReadGuard<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, f)
    }
}

impl<T: ?Sized + fmt::Display> fmt::Display for RwLockReadGuard<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        (**self).fmt(f)
    }
}

impl<'rwlock, T: ?Sized> RwLockWriteGuard<'rwlock, T> {
    /// Lets other readers in, without a writer in between.
    pub fn downgrade(s: Self) -> RwLockReadGuard<'rwlock, T> {
        let guard = core::mem::ManuallyDrop::new(s);
        let lock = guard.lock;
        if !guard.panicking && crate::thread::panicking() {
            lock.poison.store(true, Ordering::Relaxed);
        }
        unsafe {
            lock.inner.downgrade();
        }
        RwLockReadGuard { lock, _not_send: core::marker::PhantomData }
    }
}

impl<T: ?Sized> Deref for RwLockWriteGuard<'_, T> {
    type Target = T;
    #[inline]
    fn deref(&self) -> &T {
        unsafe { &*self.lock.data.get() }
    }
}

impl<T: ?Sized> DerefMut for RwLockWriteGuard<'_, T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut T {
        unsafe { &mut *self.lock.data.get() }
    }
}

impl<T: ?Sized> Drop for RwLockWriteGuard<'_, T> {
    #[inline]
    fn drop(&mut self) {
        if !self.panicking && crate::thread::panicking() {
            self.lock.poison.store(true, Ordering::Relaxed);
        }
        unsafe {
            self.lock.inner.write_unlock();
        }
    }
}

impl<T: ?Sized + fmt::Debug> fmt::Debug for RwLockWriteGuard<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&**self, f)
    }
}

impl<T: ?Sized + fmt::Display> fmt::Display for RwLockWriteGuard<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        (**self).fmt(f)
    }
}
