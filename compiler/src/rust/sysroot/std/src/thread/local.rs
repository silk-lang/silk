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

#[cfg(all(silk_rustc, not(silk_rustc)))]
mod imp {
    use super::*;
    use crate::ffi::c_void;
    use crate::sys::unix::{
        pthread_getspecific, pthread_key_create, pthread_key_t, pthread_setspecific,
    };
    use core::sync::atomic::{AtomicU32, Ordering};

    enum Slot<T> {
        Uninit,
        Alive(T),
        Destroyed,
    }

    pub struct InnerKey<T: 'static> {
        init: fn() -> T,
        slot: UnsafeCell<Slot<T>>,
        dtor_key_state: AtomicU32,
        dtor_key: UnsafeCell<pthread_key_t>,
    }

    unsafe impl<T: 'static> Sync for InnerKey<T> {}

    struct DropEntry<T: 'static> {
        slot_ptr: *mut Slot<T>,
    }

    unsafe extern "C" fn destroy_slot<T: 'static>(raw: *mut c_void) {
        if raw.is_null() {
            return;
        }
        let entry = unsafe { Box::from_raw(raw as *mut DropEntry<T>) };
        unsafe {
            let slot = &mut *entry.slot_ptr;
            *slot = Slot::Destroyed;
        }
    }

    impl<T: 'static> InnerKey<T> {
        pub const fn new(init: fn() -> T) -> Self {
            Self {
                init,
                slot: UnsafeCell::new(Slot::Uninit),
                dtor_key_state: AtomicU32::new(0),
                dtor_key: UnsafeCell::new(0),
            }
        }

        fn register_dtor(&'static self) {
            if !core::mem::needs_drop::<T>() {
                return;
            }
            loop {
                match self.dtor_key_state.load(Ordering::Acquire) {
                    2 => break,
                    0 => {
                        if self
                            .dtor_key_state
                            .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire)
                            .is_ok()
                        {
                            let mut key: pthread_key_t = 0;
                            let rc = unsafe {
                                pthread_key_create(&mut key, Some(destroy_slot::<T>))
                            };
                            if rc == 0 {
                                unsafe {
                                    *self.dtor_key.get() = key;
                                }
                                self.dtor_key_state.store(2, Ordering::Release);
                            } else {
                                self.dtor_key_state.store(0, Ordering::Release);
                                return;
                            }
                            break;
                        }
                    }
                    _ => core::hint::spin_loop(),
                }
            }
            let key = unsafe { *self.dtor_key.get() };
            if unsafe { pthread_getspecific(key) }.is_null() {
                let entry = Box::into_raw(Box::new(DropEntry {
                    slot_ptr: self.slot.get(),
                }));
                unsafe {
                    let _ = pthread_setspecific(key, entry as *const c_void);
                }
            }
        }

        pub fn try_with<F, R>(&'static self, f: F) -> Result<R, AccessError>
        where
            F: FnOnce(&T) -> R,
        {
            unsafe {
                match &*self.slot.get() {
                    Slot::Alive(v) => return Ok(f(v)),
                    Slot::Destroyed => return Err(AccessError),
                    Slot::Uninit => {}
                }
                let val = (self.init)();
                match &*self.slot.get() {
                    Slot::Destroyed => return Err(AccessError),
                    Slot::Alive(v) => return Ok(f(v)),
                    Slot::Uninit => {}
                }
                *self.slot.get() = Slot::Alive(val);
                self.register_dtor();
                match &*self.slot.get() {
                    Slot::Alive(v) => Ok(f(v)),
                    _ => Err(AccessError),
                }
            }
        }
    }
}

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

    unsafe extern "C" fn destroy_slot<T: 'static>(raw: *mut c_void) {
        if raw.is_null() {
            return;
        }
        let mut boxed = unsafe { Box::from_raw(raw as *mut Slot<T>) };
        *boxed = Slot::Destroyed;
        drop(boxed);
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
                                pthread_key_create(&mut key, Some(destroy_slot::<T>))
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
            let key = self.ensure_key();
            let ptr = unsafe { pthread_getspecific(key) } as *mut Slot<T>;
            if !ptr.is_null() {
                return unsafe {
                    match &*ptr {
                        Slot::Alive(v) => Ok(f(v)),
                        Slot::Destroyed => Err(AccessError),
                    }
                };
            }
            let val = (self.init)();
            let ptr2 = unsafe { pthread_getspecific(key) } as *mut Slot<T>;
            if !ptr2.is_null() {
                return unsafe {
                    match &*ptr2 {
                        Slot::Alive(v) => Ok(f(v)),
                        Slot::Destroyed => Err(AccessError),
                    }
                };
            }
            let boxed = Box::into_raw(Box::new(Slot::Alive(val)));
            unsafe {
                let _ = pthread_setspecific(key, boxed as *const c_void);
                match &*boxed {
                    Slot::Alive(v) => Ok(f(v)),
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
    #[inline]
    pub fn set(&'static self, value: T) {
        self.with(|c| c.set(value));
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
        self.with(|rc| {
            *rc.borrow_mut() = value;
        });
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
