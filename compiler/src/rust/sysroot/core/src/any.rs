//! Utilities for dynamic typing and type reflection (`Any`, `TypeId`).

use crate::clone::Clone;
use crate::cmp::{Eq, Ord, Ordering, PartialEq, PartialOrd};
use crate::fmt;
use crate::hash::{Hash, Hasher};
use crate::intrinsics;
use crate::marker::{Copy, Send, Sync};
use crate::option::Option::{self, None, Some};

/// A `TypeId` represents a globally unique identifier for a type.
pub struct TypeId {
    #[cfg(silk_rustc)]
    t: u128,
    #[cfg(not(silk_rustc))]
    t: ::core::any::TypeId,
}

impl Clone for TypeId {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}

impl Copy for TypeId {}

impl PartialEq for TypeId {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.t == other.t
    }
}

impl Eq for TypeId {}

impl PartialOrd for TypeId {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> crate::cmp::CmpOption<Ordering> {
        crate::cmp::to_cmp_opt(Some(self.cmp(other)))
    }
}

impl Ord for TypeId {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        #[cfg(silk_rustc)]
        {
            if self.t < other.t {
                Ordering::Less
            } else if self.t > other.t {
                Ordering::Greater
            } else {
                Ordering::Equal
            }
        }
        #[cfg(not(silk_rustc))]
        {
            self.t.cmp(&other.t)
        }
    }
}

impl Hash for TypeId {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        #[cfg(silk_rustc)]
        {
            self.t.hash(state);
        }
        #[cfg(not(silk_rustc))]
        {
            unsafe {
                let sz = ::core::mem::size_of::<::core::any::TypeId>();
                let p = (&self.t as *const ::core::any::TypeId) as *const u8;
                state.write(crate::slice::from_raw_parts(p, sz));
            }
        }
    }
}

impl fmt::Debug for TypeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TypeId").finish_non_exhaustive()
    }
}

impl TypeId {
    /// Returns the `TypeId` of the generic type parameter `T`.
    #[inline]
    pub const fn of<T: ?Sized + 'static>() -> TypeId {
        #[cfg(silk_rustc)]
        {
            TypeId {
                t: intrinsics::type_id::<T>(),
            }
        }
        #[cfg(not(silk_rustc))]
        {
            TypeId {
                t: ::core::any::TypeId::of::<T>(),
            }
        }
    }
}

/// Returns the name of a type as a string slice.
#[inline]
pub fn type_name<T: ?Sized>() -> &'static str {
    intrinsics::type_name::<T>()
}

/// Returns the name of the type of the pointed-to value as a string slice.
#[inline]
pub fn type_name_of_val<T: ?Sized>(_val: &T) -> &'static str {
    type_name::<T>()
}

/// A trait to emulate dynamic typing.
pub trait Any: 'static {
    /// Gets the `TypeId` of `self`.
    fn type_id(&self) -> TypeId;
}

impl<T: 'static + ?Sized> Any for T {
    #[inline]
    fn type_id(&self) -> TypeId {
        TypeId::of::<T>()
    }
}

impl dyn Any {
    /// Returns `true` if the inner type is the same as `T`.
    #[inline]
    pub fn is<T: Any>(&self) -> bool {
        let t = TypeId::of::<T>();
        let concrete = self.type_id();
        t == concrete
    }

    /// Returns some reference to the inner value if it is of type `T`, or `None` if it isn't.
    #[inline]
    pub fn downcast_ref<T: Any>(&self) -> Option<&T> {
        if self.is::<T>() {
            unsafe { Some(&*(self as *const dyn Any as *const T)) }
        } else {
            None
        }
    }

    /// Returns some mutable reference to the inner value if it is of type `T`, or `None` if it isn't.
    #[inline]
    pub fn downcast_mut<T: Any>(&mut self) -> Option<&mut T> {
        if self.is::<T>() {
            unsafe { Some(&mut *(self as *mut dyn Any as *mut T)) }
        } else {
            None
        }
    }
}

impl dyn Any + Send {
    #[inline]
    pub fn is<T: Any>(&self) -> bool {
        <dyn Any>::is::<T>(self)
    }

    #[inline]
    pub fn downcast_ref<T: Any>(&self) -> Option<&T> {
        <dyn Any>::downcast_ref::<T>(self)
    }

    #[inline]
    pub fn downcast_mut<T: Any>(&mut self) -> Option<&mut T> {
        <dyn Any>::downcast_mut::<T>(self)
    }
}

impl dyn Any + Send + Sync {
    #[inline]
    pub fn is<T: Any>(&self) -> bool {
        <dyn Any>::is::<T>(self)
    }

    #[inline]
    pub fn downcast_ref<T: Any>(&self) -> Option<&T> {
        <dyn Any>::downcast_ref::<T>(self)
    }

    #[inline]
    pub fn downcast_mut<T: Any>(&mut self) -> Option<&mut T> {
        <dyn Any>::downcast_mut::<T>(self)
    }
}

impl fmt::Debug for dyn Any {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Any").finish_non_exhaustive()
    }
}

impl fmt::Debug for dyn Any + Send {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Any").finish_non_exhaustive()
    }
}

impl fmt::Debug for dyn Any + Send + Sync {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Any").finish_non_exhaustive()
    }
}
