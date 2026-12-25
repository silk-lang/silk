use core::cell::{Cell, RefCell, UnsafeCell};
use core::fmt;
use core::mem::{needs_drop, MaybeUninit};
use core::ptr;

use crate::ffi::c_void;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct AccessError;

impl fmt::Display for AccessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("already destroyed or borrowed")
    }
}

impl core::error::Error for AccessError {}

// The C library runs these when a thread ends, the main thread too, the last registered first.
#[cfg(target_os = "linux")]
extern "C" {
    fn __cxa_thread_atexit_impl(
        dtor: unsafe extern "C" fn(*mut c_void),
        obj: *mut c_void,
        dso_symbol: *const c_void,
    ) -> i32;
}
#[cfg(target_os = "macos")]
extern "C" {
    fn _tlv_atexit(dtor: unsafe extern "C" fn(*mut c_void), obj: *mut c_void);
}

unsafe fn register_dtor(dtor: unsafe extern "C" fn(*mut c_void), obj: *mut c_void) {
    #[cfg(target_os = "linux")]
    unsafe {
        __cxa_thread_atexit_impl(dtor, obj, dtor as *const c_void);
    }
    #[cfg(target_os = "macos")]
    unsafe {
        _tlv_atexit(dtor, obj);
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let _ = (dtor, obj);
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    /// There is no value yet, or its destructor is not registered yet.
    Initial,
    Alive,
    Destroyed,
}

/// The value of a `thread_local!` in one thread. It stays in place until its destructor has run.
#[doc(hidden)]
pub struct Storage<T> {
    value: UnsafeCell<MaybeUninit<T>>,
    state: Cell<State>,
}

impl<T> Storage<T> {
    /// A value that the first use computes.
    pub const fn lazy() -> Self {
        Storage { value: UnsafeCell::new(MaybeUninit::uninit()), state: Cell::new(State::Initial) }
    }

    /// A value known at compile time.
    pub const fn eager(value: T) -> Self {
        Storage { value: UnsafeCell::new(MaybeUninit::new(value)), state: Cell::new(State::Initial) }
    }

    /// The value of an eager storage, or null when it is dropped.
    #[inline]
    pub fn get(&self) -> *const T {
        if !needs_drop::<T>() || self.state.get() == State::Alive {
            return self.value.get().cast();
        }
        if self.state.get() == State::Destroyed {
            return ptr::null();
        }
        self.state.set(State::Alive);
        unsafe { register_dtor(destroy::<T>, self as *const Self as *mut c_void) };
        self.value.get().cast()
    }

    /// The value of a lazy storage, or null when it is dropped. The first use takes `first` for it
    /// when there is one, else what `init` gives.
    #[inline]
    pub fn get_or_init(&self, first: Option<&mut Option<T>>, init: fn() -> T) -> *const T {
        if self.state.get() == State::Alive {
            return self.value.get().cast();
        }
        self.initialize(first, init)
    }

    #[cold]
    fn initialize(&self, first: Option<&mut Option<T>>, init: fn() -> T) -> *const T {
        if self.state.get() == State::Destroyed {
            return ptr::null();
        }
        let value = match first.and_then(Option::take) {
            Some(value) => value,
            None => init(),
        };
        let mut old = unsafe { self.value.get().replace(MaybeUninit::new(value)) };
        if self.state.replace(State::Alive) == State::Alive {
            // `init` has used the variable, which has initialized it.
            unsafe { old.assume_init_drop() };
        } else if needs_drop::<T>() {
            unsafe { register_dtor(destroy::<T>, self as *const Self as *mut c_void) };
        }
        self.value.get().cast()
    }
}

unsafe extern "C" fn destroy<T>(storage: *mut c_void) {
    struct AbortOnUnwind;
    impl Drop for AbortOnUnwind {
        fn drop(&mut self) {
            crate::panic::runtime_abort("thread local panicked on drop");
        }
    }
    let storage = unsafe { &*(storage as *const Storage<T>) };
    storage.state.set(State::Destroyed);
    let guard = AbortOnUnwind;
    unsafe { ptr::drop_in_place(storage.value.get() as *mut T) };
    core::mem::forget(guard);
}

pub struct LocalKey<T: 'static> {
    /// The place of the value in this thread, null after its destructor has run. An argument
    /// becomes the value if there is none yet.
    inner: fn(Option<&mut Option<T>>) -> *const T,
}

impl<T: 'static> LocalKey<T> {
    #[doc(hidden)]
    pub const unsafe fn new(inner: fn(Option<&mut Option<T>>) -> *const T) -> LocalKey<T> {
        LocalKey { inner }
    }

    #[inline]
    #[track_caller]
    pub fn with<F, R>(&'static self, f: F) -> R
    where
        F: FnOnce(&T) -> R,
    {
        match self.try_with(f) {
            Ok(result) => result,
            Err(e) => destroyed(e),
        }
    }

    #[inline]
    pub fn try_with<F, R>(&'static self, f: F) -> Result<R, AccessError>
    where
        F: FnOnce(&T) -> R,
    {
        match unsafe { (self.inner)(None).as_ref() } {
            Some(value) => Ok(f(value)),
            None => Err(AccessError),
        }
    }

    /// Calls `f` with the value. When there is none yet, `first` becomes the value in place of what
    /// the initializer gives; otherwise `f` gets it back.
    #[track_caller]
    fn with_first<F, R>(&'static self, first: T, f: F) -> R
    where
        F: FnOnce(Option<T>, &T) -> R,
    {
        let mut first = Some(first);
        match unsafe { (self.inner)(Some(&mut first)).as_ref() } {
            Some(value) => f(first, value),
            None => destroyed(AccessError),
        }
    }
}

#[cold]
#[inline(never)]
#[track_caller]
fn destroyed(error: AccessError) -> ! {
    panic!("cannot access a Thread Local Storage value during or after destruction: {error:?}")
}

impl<T: 'static> LocalKey<Cell<T>> {
    /// Sets the value, without running the initializer when there is none yet.
    #[inline]
    #[track_caller]
    pub fn set(&'static self, value: T) {
        self.with_first(Cell::new(value), |rest, c| {
            if let Some(value) = rest {
                c.set(value.into_inner());
            }
        })
    }

    #[inline]
    #[track_caller]
    pub fn get(&'static self) -> T
    where
        T: Copy,
    {
        self.with(|c| c.get())
    }

    #[inline]
    #[track_caller]
    pub fn take(&'static self) -> T
    where
        T: Default,
    {
        self.with(|c| c.take())
    }

    #[inline]
    #[track_caller]
    pub fn replace(&'static self, value: T) -> T {
        self.with(|c| c.replace(value))
    }

    /// Sets the value to the result of `f` for it.
    pub fn update(&'static self, f: impl FnOnce(T) -> T)
    where
        T: Copy,
    {
        self.with(|c| c.set(f(c.get())));
    }
}

impl<T: 'static> LocalKey<RefCell<T>> {
    #[inline]
    #[track_caller]
    pub fn with_borrow<F, R>(&'static self, f: F) -> R
    where
        F: FnOnce(&T) -> R,
    {
        self.with(|rc| f(&rc.borrow()))
    }

    #[inline]
    #[track_caller]
    pub fn with_borrow_mut<F, R>(&'static self, f: F) -> R
    where
        F: FnOnce(&mut T) -> R,
    {
        self.with(|rc| f(&mut rc.borrow_mut()))
    }

    #[inline]
    #[track_caller]
    pub fn set(&'static self, value: T) {
        self.with_first(RefCell::new(value), |rest, rc| {
            if let Some(value) = rest {
                *rc.borrow_mut() = value.into_inner();
            }
        })
    }

    #[inline]
    #[track_caller]
    pub fn take(&'static self) -> T
    where
        T: Default,
    {
        self.with(|rc| core::mem::take(&mut *rc.borrow_mut()))
    }

    #[inline]
    #[track_caller]
    pub fn replace(&'static self, value: T) -> T {
        self.with(|rc| core::mem::replace(&mut *rc.borrow_mut(), value))
    }
}

impl<T: 'static> fmt::Debug for LocalKey<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LocalKey").finish_non_exhaustive()
    }
}

impl<T: 'static> core::panic::UnwindSafe for LocalKey<T> {}
impl<T: 'static> core::panic::RefUnwindSafe for LocalKey<T> {}
