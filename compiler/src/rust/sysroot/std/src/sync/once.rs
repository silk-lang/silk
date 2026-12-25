use core::cell::UnsafeCell;
use core::fmt;
use core::marker::PhantomData;
use core::mem::{ManuallyDrop, MaybeUninit};
use core::ops::{Deref, DerefMut};
use core::panic::{RefUnwindSafe, UnwindSafe};
use core::sync::atomic::{AtomicU32, Ordering};

use crate::sys::unix::{futex_wait, futex_wake_all};

const INCOMPLETE: u32 = 0;
const RUNNING: u32 = 1;
const COMPLETE: u32 = 2;
const POISONED: u32 = 3;

pub struct OnceState {
    poisoned: bool,
    set_state: u32,
}

impl fmt::Debug for OnceState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OnceState").field("poisoned", &self.is_poisoned()).finish()
    }
}

/// A `Once` for a static.
#[deprecated(
    since = "1.38.0",
    note = "the `Once::new()` function is now preferred",
    suggestion = "Once::new()"
)]
pub const ONCE_INIT: Once = Once::new();

impl OnceState {
    #[inline]
    pub fn is_poisoned(&self) -> bool {
        self.poisoned
    }

    #[inline]
    pub(crate) fn poison(&mut self) {
        self.set_state = POISONED;
    }
}

pub struct Once {
    state: AtomicU32,
}

impl Once {
    #[inline]
    pub const fn new() -> Once {
        Once {
            state: AtomicU32::new(INCOMPLETE),
        }
    }

    /// One whose function already ran.
    const fn completed() -> Once {
        Once { state: AtomicU32::new(COMPLETE) }
    }

    #[inline]
    pub fn is_completed(&self) -> bool {
        self.state.load(Ordering::Acquire) == COMPLETE
    }

    #[track_caller]
    pub fn call_once<F>(&self, f: F)
    where
        F: FnOnce(),
    {
        if self.is_completed() {
            return;
        }
        let mut f = Some(f);
        self.call_inner(false, &mut |_| f.take().unwrap()());
    }

    pub fn call_once_force<F>(&self, f: F)
    where
        F: FnOnce(&OnceState),
    {
        if self.is_completed() {
            return;
        }
        let mut f = Some(f);
        self.call_inner(true, &mut |st| f.take().unwrap()(st));
    }

    pub(crate) fn call_once_force_mut<F>(&self, f: F)
    where
        F: FnOnce(&mut OnceState),
    {
        if self.is_completed() {
            return;
        }
        let mut f = Some(f);
        self.call_inner(true, &mut |st| f.take().unwrap()(st));
    }

    pub fn wait(&self) {
        if self.is_completed() {
            return;
        }
        self.wait_inner(false);
    }

    pub fn wait_force(&self) {
        if self.is_completed() {
            return;
        }
        self.wait_inner(true);
    }

    #[cold]
    fn wait_inner(&self, ignore_poisoning: bool) {
        loop {
            let st = self.state.load(Ordering::Acquire);
            match st {
                COMPLETE => return,
                POISONED if !ignore_poisoning => panic!("Once instance has previously been poisoned"),
                _ => {
                    #[cfg(target_os = "linux")]
                    unsafe {
                        let _ = futex_wait(&self.state, st, None);
                    }
                    #[cfg(not(target_os = "linux"))]
                    {
                        crate::thread::yield_now();
                    }
                }
            }
        }
    }

    #[cold]
    #[track_caller]
    fn call_inner(&self, ignore_poisoning: bool, init: &mut dyn FnMut(&mut OnceState)) {
        struct Guard<'a> {
            state: &'a AtomicU32,
            set_state: u32,
        }

        impl Drop for Guard<'_> {
            fn drop(&mut self) {
                self.state.store(self.set_state, Ordering::Release);
                #[cfg(target_os = "linux")]
                unsafe {
                    let _ = futex_wake_all(self.state);
                }
            }
        }

        loop {
            let cur = self.state.load(Ordering::Acquire);
            match cur {
                COMPLETE => return,
                POISONED if !ignore_poisoning => panic!("Once instance has previously been poisoned"),
                INCOMPLETE | POISONED => {
                    if self
                        .state
                        .compare_exchange(cur, RUNNING, Ordering::Acquire, Ordering::Acquire)
                        .is_err()
                    {
                        continue;
                    }
                    let mut guard = Guard {
                        state: &self.state,
                        set_state: POISONED,
                    };
                    let mut once_state = OnceState {
                        poisoned: cur == POISONED,
                        set_state: COMPLETE,
                    };
                    init(&mut once_state);
                    guard.set_state = once_state.set_state;
                    return;
                }
                _ => {
                    #[cfg(target_os = "linux")]
                    unsafe {
                        let _ = futex_wait(&self.state, cur, None);
                    }
                    #[cfg(not(target_os = "linux"))]
                    {
                        crate::thread::yield_now();
                    }
                }
            }
        }
    }
}

impl Default for Once {
    #[inline]
    fn default() -> Once {
        Once::new()
    }
}

impl fmt::Debug for Once {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Once").finish_non_exhaustive()
    }
}

pub struct OnceLock<T> {
    once: Once,
    value: UnsafeCell<MaybeUninit<T>>,
    _marker: PhantomData<T>,
}

unsafe impl<T: Sync + Send> Sync for OnceLock<T> {}
unsafe impl<T: Send> Send for OnceLock<T> {}

impl<T> OnceLock<T> {
    #[inline]
    #[must_use]
    pub const fn new() -> OnceLock<T> {
        OnceLock {
            once: Once::new(),
            value: UnsafeCell::new(MaybeUninit::uninit()),
            _marker: PhantomData,
        }
    }

    #[inline]
    fn is_initialized(&self) -> bool {
        self.once.is_completed()
    }

    #[inline]
    unsafe fn get_unchecked(&self) -> &T {
        unsafe { (*self.value.get()).assume_init_ref() }
    }

    #[inline]
    pub fn get(&self) -> Option<&T> {
        if self.is_initialized() {
            Some(unsafe { self.get_unchecked() })
        } else {
            None
        }
    }

    /// Waits until another thread has set the value.
    #[inline]
    pub fn wait(&self) -> &T {
        self.once.wait_force();
        unsafe { self.get_unchecked() }
    }

    #[inline]
    pub fn get_mut(&mut self) -> Option<&mut T> {
        if self.is_initialized() {
            Some(unsafe { (*self.value.get()).assume_init_mut() })
        } else {
            None
        }
    }

    #[inline]
    pub fn set(&self, value: T) -> Result<(), T> {
        let mut val = Some(value);
        let _ = self.get_or_init(|| val.take().unwrap());
        match val {
            None => Ok(()),
            Some(v) => Err(v),
        }
    }

    pub fn try_insert(&self, value: T) -> Result<&T, (&T, T)> {
        let mut val = Some(value);
        let res = self.get_or_init(|| val.take().unwrap());
        match val {
            None => Ok(res),
            Some(v) => Err((res, v)),
        }
    }

    #[inline]
    pub fn get_or_init<F>(&self, f: F) -> &T
    where
        F: FnOnce() -> T,
    {
        let Ok(val) = self.get_or_try_init(|| Ok::<T, core::convert::Infallible>(f()));
        val
    }

    pub fn get_or_try_init<F, E>(&self, f: F) -> Result<&T, E>
    where
        F: FnOnce() -> Result<T, E>,
    {
        if let Some(val) = self.get() {
            return Ok(val);
        }
        self.initialize(f)?;
        debug_assert!(self.is_initialized());
        Ok(unsafe { self.get_unchecked() })
    }

    #[cold]
    fn initialize<F, E>(&self, f: F) -> Result<(), E>
    where
        F: FnOnce() -> Result<T, E>,
    {
        let mut res: Result<(), E> = Ok(());
        let slot = &self.value;
        self.once.call_once_force_mut(|p| match f() {
            Ok(value) => unsafe {
                (*slot.get()).write(value);
            },
            Err(e) => {
                res = Err(e);
                p.poison();
            }
        });
        res
    }

    pub fn into_inner(mut self) -> Option<T> {
        self.take()
    }

    pub fn take(&mut self) -> Option<T> {
        if self.is_initialized() {
            self.once = Once::new();
            unsafe { Some((*self.value.get()).assume_init_read()) }
        } else {
            None
        }
    }
}

impl<#[cfg_attr(silk_rustc, may_dangle)] T> Drop for OnceLock<T> {
    fn drop(&mut self) {
        if self.is_initialized() {
            unsafe {
                (*self.value.get()).assume_init_drop();
            }
        }
    }
}

impl<T> Default for OnceLock<T> {
    #[inline]
    fn default() -> OnceLock<T> {
        OnceLock::new()
    }
}

impl<T: fmt::Debug> fmt::Debug for OnceLock<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut d = f.debug_tuple("OnceLock");
        match self.get() {
            Some(v) => d.field(v),
            None => d.field(&format_args!("<uninit>")),
        };
        d.finish()
    }
}

impl<T: Clone> Clone for OnceLock<T> {
    fn clone(&self) -> Self {
        let new = Self::new();
        if let Some(v) = self.get() {
            let _ = new.set(v.clone());
        }
        new
    }
}

impl<T> From<T> for OnceLock<T> {
    #[inline]
    fn from(value: T) -> Self {
        let lock = Self::new();
        let _ = lock.set(value);
        lock
    }
}

impl<T: PartialEq> PartialEq for OnceLock<T> {
    fn eq(&self, other: &Self) -> bool {
        self.get() == other.get()
    }
}

impl<T: Eq> Eq for OnceLock<T> {}

enum LazyState<T, F> {
    Uninit(F),
    Init(T),
    Poisoned,
}

pub struct LazyLock<T, F = fn() -> T> {
    once: Once,
    data: UnsafeCell<ManuallyDrop<LazyState<T, F>>>,
}

unsafe impl<T: Sync + Send, F: Send> Sync for LazyLock<T, F> {}
unsafe impl<T: Send, F: Send> Send for LazyLock<T, F> {}

impl<T, F> LazyLock<T, F> {
    #[inline]
    pub const fn new(f: F) -> LazyLock<T, F> {
        LazyLock {
            once: Once::new(),
            data: UnsafeCell::new(ManuallyDrop::new(LazyState::Uninit(f))),
        }
    }
}

impl<T, F: FnOnce() -> T> LazyLock<T, F> {
    #[inline]
    pub fn force(this: &LazyLock<T, F>) -> &T {
        this.once.call_once_force(|state| unsafe {
            if state.is_poisoned() {
                lazy_poisoned();
            }
            let slot = &mut *this.data.get();
            let state = core::mem::replace(&mut **slot, LazyState::Poisoned);
            match state {
                LazyState::Uninit(f) => {
                    let val = f();
                    **slot = LazyState::Init(val);
                }
                _ => unreachable!(),
            }
        });
        unsafe {
            match &**this.data.get() {
                LazyState::Init(val) => val,
                _ => lazy_poisoned(),
            }
        }
    }

    /// Computes the value if that did not happen yet.
    pub fn force_mut(this: &mut LazyLock<T, F>) -> &mut T {
        let _ = LazyLock::force(this);
        match LazyLock::get_mut(this) {
            Some(value) => value,
            None => lazy_poisoned(),
        }
    }
}

#[cold]
#[inline(never)]
fn lazy_poisoned() -> ! {
    panic!("LazyLock instance has previously been poisoned")
}

impl<T, F> LazyLock<T, F> {
    /// The value if it is computed.
    #[inline]
    pub fn get(this: &LazyLock<T, F>) -> Option<&T> {
        if !this.once.is_completed() {
            return None;
        }
        match unsafe { &**this.data.get() } {
            LazyState::Init(value) => Some(value),
            _ => None,
        }
    }

    /// The value if it is computed.
    #[inline]
    pub fn get_mut(this: &mut LazyLock<T, F>) -> Option<&mut T> {
        match &mut **this.data.get_mut() {
            LazyState::Init(value) => Some(value),
            _ => None,
        }
    }
}

impl<T, F: FnOnce() -> T> DerefMut for LazyLock<T, F> {
    #[inline]
    fn deref_mut(&mut self) -> &mut T {
        LazyLock::force_mut(self)
    }
}

impl<T: fmt::Debug, F> fmt::Debug for LazyLock<T, F> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = f.debug_tuple("LazyLock");
        match LazyLock::get(self) {
            Some(value) => out.field(value),
            None => out.field(&format_args!("<uninit>")),
        };
        out.finish()
    }
}

impl<T, F> From<T> for LazyLock<T, F> {
    fn from(value: T) -> Self {
        LazyLock {
            once: Once::completed(),
            data: UnsafeCell::new(ManuallyDrop::new(LazyState::Init(value))),
        }
    }
}

impl UnwindSafe for Once {}
impl RefUnwindSafe for Once {}
impl<T: RefUnwindSafe + UnwindSafe> RefUnwindSafe for OnceLock<T> {}
impl<T: UnwindSafe> UnwindSafe for OnceLock<T> {}
impl<T: RefUnwindSafe + UnwindSafe, F: UnwindSafe> RefUnwindSafe for LazyLock<T, F> {}
impl<T: UnwindSafe, F: UnwindSafe> UnwindSafe for LazyLock<T, F> {}

impl<T, F: FnOnce() -> T> Deref for LazyLock<T, F> {
    type Target = T;
    #[inline]
    fn deref(&self) -> &T {
        LazyLock::force(self)
    }
}

impl<T: Default> Default for LazyLock<T> {
    #[inline]
    fn default() -> LazyLock<T> {
        LazyLock::new(T::default)
    }
}

impl<T, F> Drop for LazyLock<T, F> {
    fn drop(&mut self) {
        unsafe {
            ManuallyDrop::drop(self.data.get_mut());
        }
    }
}

impl !Sync for OnceState {}
impl !core::panic::RefUnwindSafe for OnceState {}
