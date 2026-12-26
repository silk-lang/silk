//! Primitive traits and types representing basic properties of types.

#[cfg(silk_rustc)]
mod imp {
    use crate::clone::Clone;
    use crate::cmp::{Eq, Ord, Ordering, PartialEq, PartialOrd};
    use crate::default::Default;
    use crate::fmt;
    use crate::hash::{Hash, Hasher};

    /// Types with a constant size known at compile time.
    #[lang = "sized"]
    pub trait Sized {}

    /// Types that can be unsized to `T`.
    #[lang = "unsize"]
    pub trait Unsize<T: ?Sized> {}

    /// Types whose values can be duplicated simply by copying bits.
    #[lang = "copy"]
    pub trait Copy: Clone {}

    /// Types that can be transferred across thread boundaries.
    #[lang = "send"]
    pub unsafe trait Send {}

    /// Types for which it is safe to share references between threads.
    #[lang = "sync"]
    pub unsafe trait Sync {}

    /// Types that can be safely moved after being pinned.
    #[lang = "unpin"]
    pub trait Unpin {}

    /// Types that do not have any interior mutability.
    #[lang = "freeze"]
    pub unsafe trait Freeze {}

    /// Trait implemented by enum types to identify their discriminant type.
    #[lang = "discriminant_kind"]
    pub trait DiscriminantKind {
        type Discriminant: Clone + Copy + crate::fmt::Debug + Eq + PartialEq + Hash + Send + Sync + Unpin;
    }

    /// Trait representing pointer metadata for dynamically sized types.
    #[lang = "pointee_trait"]
    pub trait Pointee {
        type Metadata: Copy + Send + Sync + Ord + PartialOrd + Eq + PartialEq + Hash;
    }

    /// Implemented by the compiler for every function pointer type.
    #[lang = "fn_ptr_trait"]
    pub trait FnPtr: Copy + Clone {
        /// Returns the address of the function pointer.
        fn addr(self) -> *const () {
            unsafe { *(&self as *const Self as *const *const ()) }
        }
    }

    /// Marker trait indicating structural equality for pattern matching.
    pub trait StructuralPartialEq {}

    /// Zero-sized type used to mark things that "act like" they own a `T`.
    #[lang = "phantom_data"]
    pub struct PhantomData<T: ?Sized>;

    impl<T: ?Sized> Clone for PhantomData<T> {
        #[inline]
        fn clone(&self) -> Self {
            PhantomData
        }
    }

    impl<T: ?Sized> Copy for PhantomData<T> {}

    impl<T: ?Sized> Default for PhantomData<T> {
        #[inline]
        fn default() -> Self {
            PhantomData
        }
    }

    #[automatically_derived]
    impl<T: ?Sized> PartialEq for PhantomData<T> {
        #[inline]
        fn eq(&self, _other: &Self) -> bool {
            true
        }
    }

    impl<T: ?Sized> Eq for PhantomData<T> {}

    impl<T: ?Sized> PartialOrd for PhantomData<T> {
        #[inline]
        fn partial_cmp(&self, _other: &Self) -> crate::option::Option<Ordering> {
            crate::option::Option::Some(Ordering::Equal)
        }
    }

    impl<T: ?Sized> Ord for PhantomData<T> {
        #[inline]
        fn cmp(&self, _other: &Self) -> Ordering {
            Ordering::Equal
        }
    }

    impl<T: ?Sized> Hash for PhantomData<T> {
        #[inline]
        fn hash<H: Hasher>(&self, _state: &mut H) {}
    }

    impl<T: ?Sized> fmt::Debug for PhantomData<T> {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(f, "PhantomData<{}>", crate::any::type_name::<T>())
        }
    }

    unsafe impl<T: ?Sized> Send for PhantomData<T> where T: Send {}
    unsafe impl<T: ?Sized> Sync for PhantomData<T> where T: Sync {}
    impl<T: ?Sized> Unpin for PhantomData<T> where T: Unpin {}
    unsafe impl<T: ?Sized> Freeze for PhantomData<T> {}

    /// A marker type which does not implement `Unpin`.
    pub struct PhantomPinned;

    impl Clone for PhantomPinned {
        #[inline]
        fn clone(&self) -> Self {
            PhantomPinned
        }
    }

    impl Copy for PhantomPinned {}

    impl Default for PhantomPinned {
        #[inline]
        fn default() -> Self {
            PhantomPinned
        }
    }

    #[automatically_derived]
    impl PartialEq for PhantomPinned {
        #[inline]
        fn eq(&self, _other: &Self) -> bool {
            true
        }
    }

    impl Eq for PhantomPinned {}

    impl PartialOrd for PhantomPinned {
        #[inline]
        fn partial_cmp(&self, _other: &Self) -> crate::option::Option<Ordering> {
            crate::option::Option::Some(Ordering::Equal)
        }
    }

    impl Ord for PhantomPinned {
        #[inline]
        fn cmp(&self, _other: &Self) -> Ordering {
            Ordering::Equal
        }
    }

    impl Hash for PhantomPinned {
        #[inline]
        fn hash<H: Hasher>(&self, _state: &mut H) {}
    }

    impl fmt::Debug for PhantomPinned {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("PhantomPinned")
        }
    }

    unsafe impl Send for PhantomPinned {}
    unsafe impl Sync for PhantomPinned {}
    unsafe impl Freeze for PhantomPinned {}

    // Core Send/Sync/Unpin/Copy/Freeze impls for references, pointers, slices, tuples, primitives.
    unsafe impl<T: ?Sized + Sync> Send for &T {}
    unsafe impl<T: ?Sized + Send> Send for &mut T {}
    unsafe impl<T: ?Sized + Sync> Sync for &T {}
    unsafe impl<T: ?Sized + Sync> Sync for &mut T {}

    impl<T: ?Sized> Copy for &T {}
    impl<T: ?Sized> Clone for &T {
        #[inline]
        fn clone(&self) -> Self {
            *self
        }
    }
    impl<T: ?Sized> Copy for *const T {}
    impl<T: ?Sized> Clone for *const T {
        #[inline]
        fn clone(&self) -> Self {
            *self
        }
    }
    impl<T: ?Sized> Copy for *mut T {}
    impl<T: ?Sized> Clone for *mut T {
        #[inline]
        fn clone(&self) -> Self {
            *self
        }
    }

    impl<T: ?Sized> Unpin for &T {}
    impl<T: ?Sized> Unpin for &mut T {}
    impl<T: ?Sized> Unpin for *const T {}
    impl<T: ?Sized> Unpin for *mut T {}
}

// Negative impls are kept out of what rustc parses: it gates their syntax even when cfg'd out.
#[cfg(silk_rustc)]
#[path = "marker_neg_silk.rs"]
mod neg_imp;

#[cfg(silk_rustc)]
pub use imp::{
    Copy, DiscriminantKind, Freeze, FnPtr, PhantomData, PhantomPinned, Pointee, Send, Sized,
    StructuralPartialEq, Sync, Unpin, Unsize,
};

#[cfg(not(silk_rustc))]
mod imp {
    pub use ::core::marker::{Copy, PhantomData, PhantomPinned, Send, Sized, Sync, Unpin};

    use crate::cmp::{Eq, Ord, PartialEq, PartialOrd};
    use crate::hash::Hash;

    pub trait Unsize<T: ?Sized> {}
    pub trait StructuralPartialEq {}

    pub trait DiscriminantKind {
        type Discriminant: Clone + Copy + Eq + PartialEq + Hash;
    }

    pub trait Pointee {
        type Metadata: Copy + Send + Sync + Ord + PartialOrd + Eq + PartialEq + Hash;
    }

    pub unsafe trait Freeze {}

    impl<T: ?Sized> crate::fmt::Debug for PhantomData<T> {
        fn fmt(&self, f: &mut crate::fmt::Formatter<'_>) -> crate::fmt::Result {
            write!(f, "PhantomData<{}>", crate::any::type_name::<T>())
        }
    }

    impl<T: ?Sized> crate::hash::Hash for PhantomData<T> {
        #[inline]
        fn hash<H: crate::hash::Hasher>(&self, _state: &mut H) {}
    }

    impl crate::fmt::Debug for PhantomPinned {
        fn fmt(&self, f: &mut crate::fmt::Formatter<'_>) -> crate::fmt::Result {
            f.write_str("PhantomPinned")
        }
    }

    impl crate::hash::Hash for PhantomPinned {
        #[inline]
        fn hash<H: crate::hash::Hasher>(&self, _state: &mut H) {}
    }
}

#[cfg(not(silk_rustc))]
pub use imp::{
    Copy, DiscriminantKind, Freeze, PhantomData, PhantomPinned, Pointee, Send, Sized,
    StructuralPartialEq, Sync, Unpin, Unsize,
};

/// A type with size 0 and alignment 1 whose values are always valid.
#[derive(Copy, Clone)]
pub(crate) struct Empty;
