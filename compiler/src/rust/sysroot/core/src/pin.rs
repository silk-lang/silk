//! Types that pin data to its location in memory.

#[cfg(silk_rustc)]
mod imp {
    use crate::clone::Clone;
    use crate::cmp::{CmpOption, Eq, Ord, Ordering, PartialEq, PartialOrd};
    use crate::fmt;
    use crate::hash::{Hash, Hasher};
    use crate::marker::{Copy, Unpin, Unsize};
    use crate::ops::{CoerceUnsized, Deref, DerefMut, DispatchFromDyn, FnOnce};

    /// A pinned pointer.
    #[lang = "pin"]
    #[repr(transparent)]
    pub struct Pin<Ptr> {
        #[doc(hidden)]
        pub __pointer: Ptr,
    }

    impl<Ptr: Deref> Pin<Ptr>
    where
        Ptr::Target: Unpin,
    {
        #[inline(always)]
        pub const fn new(pointer: Ptr) -> Pin<Ptr> {
            unsafe { Pin::new_unchecked(pointer) }
        }

        #[inline(always)]
        pub const fn into_inner(pin: Pin<Ptr>) -> Ptr {
            pin.__pointer
        }
    }

    impl<Ptr> Pin<Ptr> {
        #[inline(always)]
        pub const unsafe fn new_unchecked(pointer: Ptr) -> Pin<Ptr> {
            Pin { __pointer: pointer }
        }

        #[inline(always)]
        pub const unsafe fn into_inner_unchecked(pin: Pin<Ptr>) -> Ptr {
            let p = crate::ptr::read(&pin.__pointer);
            crate::mem::forget(pin);
            p
        }
    }

    impl<Ptr: Deref> Pin<Ptr> {
        #[inline(always)]
        pub fn as_ref(&self) -> Pin<&Ptr::Target> {
            unsafe { Pin::new_unchecked(&*self.__pointer) }
        }
    }

    impl<'a, Ptr: DerefMut> Pin<&'a mut Pin<Ptr>> {
        /// Gets `Pin<&mut T>` to the pinned value of the nested pointer.
        #[inline(always)]
        pub fn as_deref_mut(self) -> Pin<&'a mut Ptr::Target> {
            unsafe { self.get_unchecked_mut() }.as_mut()
        }
    }

    impl<Ptr: DerefMut> Pin<Ptr> {
        #[inline(always)]
        pub fn as_mut(&mut self) -> Pin<&mut Ptr::Target> {
            unsafe { Pin::new_unchecked(&mut *self.__pointer) }
        }

        #[inline(always)]
        pub fn set(&mut self, value: Ptr::Target)
        where
            Ptr::Target: Sized,
        {
            *(self.as_mut().get_unchecked_mut_internal()) = value;
        }
    }

    impl<'a, T: ?Sized> Pin<&'a T> {
        #[inline(always)]
        pub unsafe fn map_unchecked<U: ?Sized, F: FnOnce(&T) -> &U>(self, func: F) -> Pin<&'a U> {
            let pointer = func(self.__pointer);
            Pin::new_unchecked(pointer)
        }

        #[inline(always)]
        pub const fn get_ref(self) -> &'a T {
            self.__pointer
        }

        #[inline(always)]
        pub const fn static_ref(r: &'static T) -> Pin<&'static T> {
            unsafe { Pin::new_unchecked(r) }
        }
    }

    impl<'a, T: ?Sized> Pin<&'a mut T> {
        #[inline(always)]
        pub const fn into_ref(self) -> Pin<&'a T> {
            Pin {
                __pointer: self.__pointer,
            }
        }

        #[inline(always)]
        pub const fn get_mut(self) -> &'a mut T
        where
            T: Unpin,
        {
            self.__pointer
        }

        #[inline(always)]
        pub const unsafe fn get_unchecked_mut(self) -> &'a mut T {
            self.__pointer
        }

        #[inline(always)]
        fn get_unchecked_mut_internal(self) -> &'a mut T {
            self.__pointer
        }

        #[inline(always)]
        pub unsafe fn map_unchecked_mut<U: ?Sized, F: FnOnce(&mut T) -> &mut U>(
            self,
            func: F,
        ) -> Pin<&'a mut U> {
            let pointer = func(self.__pointer);
            Pin::new_unchecked(pointer)
        }

        #[inline(always)]
        pub const fn static_mut(r: &'static mut T) -> Pin<&'static mut T> {
            unsafe { Pin::new_unchecked(r) }
        }
    }

    impl<Ptr: Deref> Deref for Pin<Ptr> {
        type Target = Ptr::Target;

        #[inline(always)]
        fn deref(&self) -> &Ptr::Target {
            Pin::get_ref(Pin::as_ref(self))
        }
    }

    impl<Ptr: DerefMut> DerefMut for Pin<Ptr>
    where
        Ptr::Target: Unpin,
    {
        #[inline(always)]
        fn deref_mut(&mut self) -> &mut Ptr::Target {
            Pin::get_mut(Pin::as_mut(self))
        }
    }

    impl<Ptr: Clone> Clone for Pin<Ptr> {
        #[inline]
        fn clone(&self) -> Self {
            Pin {
                __pointer: self.__pointer.clone(),
            }
        }
    }

    impl<Ptr: Copy> Copy for Pin<Ptr> {}

    impl<Ptr: PartialEq<OPtr>, OPtr> PartialEq<Pin<OPtr>> for Pin<Ptr> {
        #[inline]
        fn eq(&self, other: &Pin<OPtr>) -> bool {
            self.__pointer == other.__pointer
        }
    }

    impl<Ptr: Eq> Eq for Pin<Ptr> {}

    impl<Ptr: PartialOrd<OPtr>, OPtr> PartialOrd<Pin<OPtr>> for Pin<Ptr> {
        #[inline]
        fn partial_cmp(&self, other: &Pin<OPtr>) -> CmpOption<Ordering> {
            self.__pointer.partial_cmp(&other.__pointer)
        }
    }

    impl<Ptr: Ord> Ord for Pin<Ptr> {
        #[inline]
        fn cmp(&self, other: &Self) -> Ordering {
            self.__pointer.cmp(&other.__pointer)
        }
    }

    impl<Ptr: Hash> Hash for Pin<Ptr> {
        #[inline]
        fn hash<H: Hasher>(&self, state: &mut H) {
            self.__pointer.hash(state);
        }
    }

    impl<Ptr: fmt::Debug> fmt::Debug for Pin<Ptr> {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            fmt::Debug::fmt(&self.__pointer, f)
        }
    }

    impl<Ptr: fmt::Display> fmt::Display for Pin<Ptr> {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            fmt::Display::fmt(&self.__pointer, f)
        }
    }

    impl<Ptr: fmt::Pointer> fmt::Pointer for Pin<Ptr> {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            fmt::Pointer::fmt(&self.__pointer, f)
        }
    }

    impl<Ptr: CoerceUnsized<UPtr>, UPtr> CoerceUnsized<Pin<UPtr>> for Pin<Ptr> {}
    impl<Ptr: DispatchFromDyn<UPtr>, UPtr> DispatchFromDyn<Pin<UPtr>> for Pin<Ptr> {}
}

#[cfg(silk_rustc)]
pub use imp::Pin;

/// Pins a value on the stack: `pin!(value)` is a `Pin<&mut T>` to a temporary holding `value`.
#[cfg(silk_rustc)]
#[macro_export]
macro_rules! pin {
    ($value:expr $(,)?) => {
        $crate::pin::Pin { __pointer: &mut { $value } }
    };
}

#[cfg(not(silk_rustc))]
pub use ::core::pin::Pin;
