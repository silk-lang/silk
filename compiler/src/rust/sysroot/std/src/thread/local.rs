use alloc_crate::boxed::Box;
use alloc_crate::string::String;
use core::cell::{Cell, RefCell, UnsafeCell};
use core::fmt;
use core::mem::ManuallyDrop;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct AccessError;

impl fmt::Display for AccessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("already destroyed or borrowed")
    }
}

impl core::error::Error for AccessError {}

mod imp {
    use super::*;
    use crate::ffi::c_void;
    use crate::sys::unix::{
        pthread_getspecific, pthread_key_create, pthread_key_t, pthread_setspecific,
    };
    use core::sync::atomic::{AtomicU32, Ordering};

    enum Slot<T> {
        Alive(T),
        Destroyed,
    }

    pub struct InnerKey<T: 'static> {
        init: fn() -> T,
        key_state: AtomicU32,
        key: UnsafeCell<pthread_key_t>,
    }

    unsafe impl<T: 'static> Sync for InnerKey<T> {}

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

    /// Drops the value. The slot stays: later uses see that the value is gone.
    unsafe extern "C" fn destroy_value<T: 'static>(raw: *mut c_void) {
        let value = unsafe { core::mem::replace(&mut *(raw as *mut Slot<T>), Slot::Destroyed) };
        drop(value);
    }

    /// Frees the slot, after all values are dropped.
    unsafe extern "C" fn free_slot<T: 'static>(raw: *mut c_void) {
        if !raw.is_null() {
            drop(unsafe { Box::from_raw(raw as *mut Slot<T>) });
        }
    }

    impl<T: 'static> InnerKey<T> {
        pub const fn new(init: fn() -> T) -> Self {
            Self {
                init,
                key_state: AtomicU32::new(0),
                key: UnsafeCell::new(0),
            }
        }

        fn ensure_key(&self) -> pthread_key_t {
            loop {
                match self.key_state.load(Ordering::Acquire) {
                    2 => return unsafe { *self.key.get() },
                    0 => {
                        if self
                            .key_state
                            .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire)
                            .is_ok()
                        {
                            let mut key: pthread_key_t = 0;
                            let rc = unsafe {
                                pthread_key_create(&mut key, Some(free_slot::<T>))
                            };
                            assert_eq!(rc, 0, "pthread_key_create failed");
                            unsafe {
                                *self.key.get() = key;
                            }
                            self.key_state.store(2, Ordering::Release);
                            return key;
                        }
                    }
                    _ => core::hint::spin_loop(),
                }
            }
        }

        pub fn try_with<F, R>(&'static self, f: F) -> Result<R, AccessError>
        where
            F: FnOnce(&T) -> R,
        {
            self.with_first(None, |v, _| f(v))
        }

        /// Calls `f` with the value. When there is none yet, `first` becomes the value in place of
        /// what the initializer gives; otherwise `f` gets it back.
        pub fn with_first<F, R>(&'static self, first: Option<T>, f: F) -> Result<R, AccessError>
        where
            F: FnOnce(&T, Option<T>) -> R,
        {
            let key = self.ensure_key();
            let ptr = unsafe { pthread_getspecific(key) } as *mut Slot<T>;
            if !ptr.is_null() {
                return unsafe {
                    match &*ptr {
                        Slot::Alive(v) => Ok(f(v, first)),
                        Slot::Destroyed => Err(AccessError),
                    }
                };
            }
            let val = match first {
                Some(first) => first,
                None => (self.init)(),
            };
            let ptr2 = unsafe { pthread_getspecific(key) } as *mut Slot<T>;
            if !ptr2.is_null() {
                return unsafe {
                    match &*ptr2 {
                        Slot::Alive(v) => Ok(f(v, None)),
                        Slot::Destroyed => Err(AccessError),
                    }
                };
            }
            let boxed = Box::into_raw(Box::new(Slot::Alive(val)));
            unsafe {
                let _ = pthread_setspecific(key, boxed as *const c_void);
                if core::mem::needs_drop::<T>() {
                    register_dtor(destroy_value::<T>, boxed as *mut c_void);
                }
                match &*boxed {
                    Slot::Alive(v) => Ok(f(v, None)),
                    Slot::Destroyed => Err(AccessError),
                }
            }
        }
    }
}

pub struct LocalKey<T: 'static> {
    inner: imp::InnerKey<T>,
}

impl<T: 'static> LocalKey<T> {
    #[inline]
    pub const fn new(init: fn() -> T) -> LocalKey<T> {
        LocalKey {
            inner: imp::InnerKey::new(init),
        }
    }

    #[inline]
    pub fn with<F, R>(&'static self, f: F) -> R
    where
        F: FnOnce(&T) -> R,
    {
        self.try_with(f)
            .expect("cannot access a Thread Local Storage value during or after destruction")
    }

    #[inline]
    pub fn try_with<F, R>(&'static self, f: F) -> Result<R, AccessError>
    where
        F: FnOnce(&T) -> R,
    {
        self.inner.try_with(f)
    }
}

impl<T: 'static> LocalKey<Cell<T>> {
    /// Sets the value, without running the initializer when there is none yet.
    #[inline]
    pub fn set(&'static self, value: T) {
        let set = self.inner.with_first(Some(Cell::new(value)), |c, rest| {
            if let Some(value) = rest {
                c.set(value.into_inner());
            }
        });
        set.expect("cannot access a Thread Local Storage value during or after destruction")
    }

    #[inline]
    pub fn get(&'static self) -> T
    where
        T: Copy,
    {
        self.with(|c| c.get())
    }

    #[inline]
    pub fn take(&'static self) -> T
    where
        T: Default,
    {
        self.with(|c| c.take())
    }

    #[inline]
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
    pub fn with_borrow<F, R>(&'static self, f: F) -> R
    where
        F: FnOnce(&T) -> R,
    {
        self.with(|rc| f(&rc.borrow()))
    }

    #[inline]
    pub fn with_borrow_mut<F, R>(&'static self, f: F) -> R
    where
        F: FnOnce(&mut T) -> R,
    {
        self.with(|rc| f(&mut rc.borrow_mut()))
    }

    #[inline]
    pub fn set(&'static self, value: T) {
        let set = self.inner.with_first(Some(RefCell::new(value)), |rc, rest| {
            if let Some(value) = rest {
                *rc.borrow_mut() = value.into_inner();
            }
        });
        set.expect("cannot access a Thread Local Storage value during or after destruction")
    }

    #[inline]
    pub fn take(&'static self) -> T
    where
        T: Default,
    {
        self.with(|rc| core::mem::take(&mut *rc.borrow_mut()))
    }

    #[inline]
    pub fn replace(&'static self, value: T) -> T {
        self.with(|rc| core::mem::replace(&mut *rc.borrow_mut(), value))
    }
}

impl<T: 'static> fmt::Debug for LocalKey<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LocalKey").finish_non_exhaustive()
    }
}

const _: () = {
    let _ = core::mem::size_of::<ManuallyDrop<u8>>();
    let _ = core::mem::size_of::<String>();
};

impl<T: 'static> core::panic::UnwindSafe for LocalKey<T> {}
impl<T: 'static> core::panic::RefUnwindSafe for LocalKey<T> {}
