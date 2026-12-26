use core::cell::UnsafeCell;
use core::fmt;
use core::ops::{Deref, DerefMut};
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use crate::sync::{LockResult, PoisonError, TryLockError, TryLockResult};
#[cfg(target_os = "linux")]
use crate::sys::unix::futex_wait;
use crate::sys::unix::{futex_wake_all, futex_wake_one};

/// The state of the lock: how many readers hold it, or that a writer does, and who waits.
const LOCKED_MASK: u32 = (1 << 30) - 1;
const WRITE_LOCKED: u32 = LOCKED_MASK;
const MAX_READERS: u32 = LOCKED_MASK - 1;
/// Readers sleep on `state`.
const READERS_WAITING: u32 = 1 << 30;
/// Writers sleep on `writer_notify`.
const WRITERS_WAITING: u32 = 1 << 31;

struct RawRwLock {
    state: AtomicU32,
    /// Counts the wakeups of writers, so that a writer that goes to sleep misses none.
    writer_notify: AtomicU32,
}

#[inline]
fn is_unlocked(state: u32) -> bool {
    state & LOCKED_MASK == 0
}

/// Whether a reader may take the lock. It may not when others wait, so that writers get their turn;
/// that includes readers, whom the thread that unlocks wakes if there is no writer.
#[inline]
fn is_readable(state: u32) -> bool {
    state & LOCKED_MASK < MAX_READERS && state & (READERS_WAITING | WRITERS_WAITING) == 0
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
        self.state
            .fetch_update(Ordering::Acquire, Ordering::Relaxed, |s| is_readable(s).then_some(s + 1))
            .is_ok()
    }

    #[inline]
    fn read(&self) {
        if !self.try_read() {
            self.read_contended();
        }
    }

    #[cold]
    fn read_contended(&self) {
        let mut slept = false;
        let mut state = self.state.load(Ordering::Relaxed);
        loop {
            // A writer that turns into a reader lets the woken readers in before other writers.
            let locked = state & LOCKED_MASK;
            let downgraded = slept && state & READERS_WAITING == 0 && locked != 0 && locked < MAX_READERS;
            if downgraded || is_readable(state) {
                match self.state.compare_exchange_weak(state, state + 1, Ordering::Acquire, Ordering::Relaxed) {
                    Ok(_) => return,
                    Err(s) => state = s,
                }
                continue;
            }
            assert!(locked != MAX_READERS, "too many active read locks on RwLock");
            if state & READERS_WAITING == 0 {
                let waiting = state | READERS_WAITING;
                if let Err(s) =
                    self.state.compare_exchange(state, waiting, Ordering::Relaxed, Ordering::Relaxed)
                {
                    state = s;
                    continue;
                }
            }
            wait(&self.state, state | READERS_WAITING);
            slept = true;
            state = self.state.load(Ordering::Relaxed);
        }
    }

    #[inline]
    unsafe fn read_unlock(&self) {
        let state = self.state.fetch_sub(1, Ordering::Release) - 1;
        if is_unlocked(state) && state & WRITERS_WAITING != 0 {
            self.wake(state);
        }
    }

    #[inline]
    fn try_write(&self) -> bool {
        self.state
            .fetch_update(Ordering::Acquire, Ordering::Relaxed, |s| is_unlocked(s).then_some(s + WRITE_LOCKED))
            .is_ok()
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
        let mut state = self.state.load(Ordering::Relaxed);
        // After a sleep other writers may still sleep, and only this one knows to keep the bit.
        let mut others = 0;
        loop {
            if is_unlocked(state) {
                let locked = state | WRITE_LOCKED | others;
                match self.state.compare_exchange_weak(state, locked, Ordering::Acquire, Ordering::Relaxed) {
                    Ok(_) => return,
                    Err(s) => state = s,
                }
                continue;
            }
            if state & WRITERS_WAITING == 0 {
                let waiting = state | WRITERS_WAITING;
                if let Err(s) =
                    self.state.compare_exchange(state, waiting, Ordering::Relaxed, Ordering::Relaxed)
                {
                    state = s;
                    continue;
                }
            }
            others = WRITERS_WAITING;
            let seen = self.writer_notify.load(Ordering::Acquire);
            state = self.state.load(Ordering::Relaxed);
            if is_unlocked(state) || state & WRITERS_WAITING == 0 {
                continue;
            }
            wait(&self.writer_notify, seen);
            state = self.state.load(Ordering::Relaxed);
        }
    }

    #[inline]
    unsafe fn write_unlock(&self) {
        let state = self.state.fetch_sub(WRITE_LOCKED, Ordering::Release) - WRITE_LOCKED;
        if state != 0 {
            self.wake(state);
        }
    }

    /// Turns the lock of a writer into one of a reader.
    unsafe fn downgrade(&self) {
        let prev = self.state.fetch_sub(WRITE_LOCKED - 1, Ordering::Release);
        if prev & READERS_WAITING != 0 {
            self.state.fetch_sub(READERS_WAITING, Ordering::Relaxed);
            unsafe { futex_wake_all(&self.state) };
        }
    }

    /// Wakes a writer, or all readers when no writer sleeps, after the lock became free. When
    /// another thread has locked it since, that one wakes them later.
    #[cold]
    fn wake(&self, mut state: u32) {
        let change = |from, to| self.state.compare_exchange(from, to, Ordering::Relaxed, Ordering::Relaxed);
        if state == WRITERS_WAITING {
            match change(state, 0) {
                Ok(_) => {
                    self.wake_writer();
                    return;
                }
                Err(s) => state = s,
            }
        }
        if state == READERS_WAITING | WRITERS_WAITING {
            if change(state, READERS_WAITING).is_err() || self.wake_writer() {
                return;
            }
            state = READERS_WAITING;
        }
        if state == READERS_WAITING && change(state, 0).is_ok() {
            unsafe { futex_wake_all(&self.state) };
        }
    }

    /// Whether a writer slept.
    fn wake_writer(&self) -> bool {
        self.writer_notify.fetch_add(1, Ordering::Release);
        unsafe { futex_wake_one(&self.writer_notify) > 0 }
    }
}

/// Sleeps until a wakeup, unless `futex` is not `expected`.
fn wait(futex: &AtomicU32, expected: u32) {
    #[cfg(target_os = "linux")]
    unsafe {
        let _ = futex_wait(futex, expected, None);
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (futex, expected);
        crate::thread::yield_now();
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
