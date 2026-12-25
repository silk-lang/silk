//! Utilities for comparing and ordering values.

#[cfg(silk_rustc)]
mod imp {
    use crate::clone::Clone;
    use crate::fmt;
    use crate::hash::{Hash, Hasher};
    use crate::marker::{Copy, Sized};
    use crate::option::Option::{self, None, Some};

    /// An `Ordering` is the result of a comparison between two values.
    #[repr(i8)]
    pub enum Ordering {
        Less = -1,
        Equal = 0,
        Greater = 1,
    }

    impl Ordering {
        #[inline]
        pub const fn is_eq(self) -> bool {
            matches!(self, Ordering::Equal)
        }

        #[inline]
        pub const fn is_ne(self) -> bool {
            !matches!(self, Ordering::Equal)
        }

        #[inline]
        pub const fn is_lt(self) -> bool {
            matches!(self, Ordering::Less)
        }

        #[inline]
        pub const fn is_gt(self) -> bool {
            matches!(self, Ordering::Greater)
        }

        #[inline]
        pub const fn is_le(self) -> bool {
            !matches!(self, Ordering::Greater)
        }

        #[inline]
        pub const fn is_ge(self) -> bool {
            !matches!(self, Ordering::Less)
        }

        #[inline]
        pub const fn reverse(self) -> Ordering {
            match self {
                Ordering::Less => Ordering::Greater,
                Ordering::Equal => Ordering::Equal,
                Ordering::Greater => Ordering::Less,
            }
        }

        #[inline]
        pub const fn then(self, other: Ordering) -> Ordering {
            match self {
                Ordering::Equal => other,
                _ => self,
            }
        }

        #[inline]
        pub fn then_with<F: crate::ops::FnOnce() -> Ordering>(self, f: F) -> Ordering {
            match self {
                Ordering::Equal => f(),
                _ => self,
            }
        }
    }

    impl Clone for Ordering {
        #[inline]
        fn clone(&self) -> Self {
            *self
        }
    }

    impl Copy for Ordering {}

    #[automatically_derived]
    impl PartialEq for Ordering {
        #[inline]
        fn eq(&self, other: &Self) -> bool {
            (*self as i8) == (*other as i8)
        }
    }

    impl Eq for Ordering {}

    impl PartialOrd for Ordering {
        #[inline]
        fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
            Some(self.cmp(other))
        }
    }

    impl Ord for Ordering {
        #[inline]
        fn cmp(&self, other: &Self) -> Ordering {
            let a = *self as i8;
            let b = *other as i8;
            if a < b {
                Ordering::Less
            } else if a > b {
                Ordering::Greater
            } else {
                Ordering::Equal
            }
        }
    }

    impl Hash for Ordering {
        #[inline]
        fn hash<H: Hasher>(&self, state: &mut H) {
            (*self as i8).hash(state);
        }
    }

    impl fmt::Debug for Ordering {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            match self {
                Ordering::Less => f.write_str("Less"),
                Ordering::Equal => f.write_str("Equal"),
                Ordering::Greater => f.write_str("Greater"),
            }
        }
    }

    /// Trait for comparisons using the equality operator (`==`).
    #[lang = "eq"]
    pub trait PartialEq<Rhs: ?Sized = Self> {
        /// Tests for `self` and `other` values to be equal, and is used by `==`.
        fn eq(&self, other: &Rhs) -> bool;

        /// Tests for `!=`.
        #[inline]
        fn ne(&self, other: &Rhs) -> bool {
            !self.eq(other)
        }
    }

    /// Trait for equality comparisons which are equivalence relations.
    pub trait Eq: PartialEq<Self> {}

    /// Trait for types that form a partial order.
    #[lang = "partial_ord"]
    pub trait PartialOrd<Rhs: ?Sized = Self>: PartialEq<Rhs> {
        /// Returns an ordering between `self` and `other`, if one exists.
        fn partial_cmp(&self, other: &Rhs) -> Option<Ordering>;

        #[inline]
        fn lt(&self, other: &Rhs) -> bool {
            matches!(self.partial_cmp(other), Some(Ordering::Less))
        }

        #[inline]
        fn le(&self, other: &Rhs) -> bool {
            matches!(
                self.partial_cmp(other),
                Some(Ordering::Less | Ordering::Equal)
            )
        }

        #[inline]
        fn gt(&self, other: &Rhs) -> bool {
            matches!(self.partial_cmp(other), Some(Ordering::Greater))
        }

        #[inline]
        fn ge(&self, other: &Rhs) -> bool {
            matches!(
                self.partial_cmp(other),
                Some(Ordering::Greater | Ordering::Equal)
            )
        }
    }

    /// Trait for types that form a total order.
    #[lang = "ord"]
    pub trait Ord: Eq + PartialOrd<Self> {
        /// Returns an `Ordering` between `self` and `other`.
        fn cmp(&self, other: &Self) -> Ordering;

        #[inline]
        fn max(self, other: Self) -> Self
        where
            Self: Sized,
        {
            max_by(self, other, Ord::cmp)
        }

        #[inline]
        fn min(self, other: Self) -> Self
        where
            Self: Sized,
        {
            min_by(self, other, Ord::cmp)
        }

        #[inline]
        fn clamp(self, min: Self, max: Self) -> Self
        where
            Self: Sized,
        {
            if min > max {
                crate::panicking::panic("min > max");
            }
            if self < min {
                min
            } else if self > max {
                max
            } else {
                self
            }
        }
    }

    fn max_by<T, F: crate::ops::FnOnce(&T, &T) -> Ordering>(v1: T, v2: T, compare: F) -> T {
        match compare(&v1, &v2) {
            Ordering::Less | Ordering::Equal => v2,
            Ordering::Greater => v1,
        }
    }

    fn min_by<T, F: crate::ops::FnOnce(&T, &T) -> Ordering>(v1: T, v2: T, compare: F) -> T {
        match compare(&v1, &v2) {
            Ordering::Less | Ordering::Equal => v1,
            Ordering::Greater => v2,
        }
    }

    macro_rules! impl_ref_eq {
        ($lhs:ty, $rhs:ty) => {
            impl<A: PartialEq<B> + ?Sized, B: ?Sized> PartialEq<$rhs> for $lhs {
                #[inline]
                fn eq(&self, other: &$rhs) -> bool {
                    PartialEq::eq(*self, *other)
                }
                #[inline]
                fn ne(&self, other: &$rhs) -> bool {
                    PartialEq::ne(*self, *other)
                }
            }
        };
    }
    impl_ref_eq! { &A, &B }
    impl_ref_eq! { &mut A, &mut B }
    impl_ref_eq! { &A, &mut B }
    impl_ref_eq! { &mut A, &B }

    macro_rules! impl_ref_partial_ord {
        ($lhs:ty, $rhs:ty) => {
            impl<A: PartialOrd<B> + ?Sized, B: ?Sized> PartialOrd<$rhs> for $lhs {
                #[inline]
                fn partial_cmp(&self, other: &$rhs) -> Option<Ordering> {
                    PartialOrd::partial_cmp(*self, *other)
                }
                #[inline]
                fn lt(&self, other: &$rhs) -> bool {
                    PartialOrd::lt(*self, *other)
                }
                #[inline]
                fn le(&self, other: &$rhs) -> bool {
                    PartialOrd::le(*self, *other)
                }
                #[inline]
                fn gt(&self, other: &$rhs) -> bool {
                    PartialOrd::gt(*self, *other)
                }
                #[inline]
                fn ge(&self, other: &$rhs) -> bool {
                    PartialOrd::ge(*self, *other)
                }
            }
        };
    }
    impl_ref_partial_ord! { &A, &B }
    impl_ref_partial_ord! { &mut A, &mut B }

    impl<T: Eq + ?Sized> Eq for &T {}
    impl<T: Ord + ?Sized> Ord for &T {
        #[inline]
        fn cmp(&self, other: &&T) -> Ordering {
            Ord::cmp(*self, *other)
        }
    }

    impl<T: Eq + ?Sized> Eq for &mut T {}
    impl<T: Ord + ?Sized> Ord for &mut T {
        #[inline]
        fn cmp(&self, other: &&mut T) -> Ordering {
            Ord::cmp(*self, *other)
        }
    }

    impl PartialEq for () {
        #[inline]
        fn eq(&self, _other: &()) -> bool {
            true
        }
    }
    impl Eq for () {}
    impl PartialOrd for () {
        #[inline]
        fn partial_cmp(&self, _other: &()) -> Option<Ordering> {
            Some(Ordering::Equal)
        }
    }
    impl Ord for () {
        #[inline]
        fn cmp(&self, _other: &()) -> Ordering {
            Ordering::Equal
        }
    }

    macro_rules! impl_tuple_cmp {
        ($(($($name:ident : $lhs:ident : $rhs:ident),+)),+ $(,)?) => {
            $(
                impl<$($name: PartialEq),+> PartialEq for ($($name,)+) {
                    #[inline]
                    fn eq(&self, other: &Self) -> bool {
                        let ($($lhs,)+) = self;
                        let ($($rhs,)+) = other;
                        $($lhs == $rhs)&&+
                    }
                }

                impl<$($name: Eq),+> Eq for ($($name,)+) {}

                impl<$($name: PartialOrd),+> PartialOrd for ($($name,)+) {
                    #[inline]
                    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
                        let ($($lhs,)+) = self;
                        let ($($rhs,)+) = other;
                        $(
                            match $lhs.partial_cmp($rhs) {
                                Some(Ordering::Equal) => {}
                                non_eq => return non_eq,
                            }
                        )+
                        Some(Ordering::Equal)
                    }
                }

                impl<$($name: Ord),+> Ord for ($($name,)+) {
                    #[inline]
                    fn cmp(&self, other: &Self) -> Ordering {
                        let ($($lhs,)+) = self;
                        let ($($rhs,)+) = other;
                        $(
                            match $lhs.cmp($rhs) {
                                Ordering::Equal => {}
                                non_eq => return non_eq,
                            }
                        )+
                        Ordering::Equal
                    }
                }
            )+
        };
    }

    impl_tuple_cmp!(
        (T0: l0: r0),
        (T0: l0: r0, T1: l1: r1),
        (T0: l0: r0, T1: l1: r1, T2: l2: r2),
        (T0: l0: r0, T1: l1: r1, T2: l2: r2, T3: l3: r3),
        (T0: l0: r0, T1: l1: r1, T2: l2: r2, T3: l3: r3, T4: l4: r4),
        (T0: l0: r0, T1: l1: r1, T2: l2: r2, T3: l3: r3, T4: l4: r4, T5: l5: r5),
        (T0: l0: r0, T1: l1: r1, T2: l2: r2, T3: l3: r3, T4: l4: r4, T5: l5: r5, T6: l6: r6),
        (T0: l0: r0, T1: l1: r1, T2: l2: r2, T3: l3: r3, T4: l4: r4, T5: l5: r5, T6: l6: r6, T7: l7: r7),
        (T0: l0: r0, T1: l1: r1, T2: l2: r2, T3: l3: r3, T4: l4: r4, T5: l5: r5, T6: l6: r6, T7: l7: r7, T8: l8: r8),
        (T0: l0: r0, T1: l1: r1, T2: l2: r2, T3: l3: r3, T4: l4: r4, T5: l5: r5, T6: l6: r6, T7: l7: r7, T8: l8: r8, T9: l9: r9),
        (T0: l0: r0, T1: l1: r1, T2: l2: r2, T3: l3: r3, T4: l4: r4, T5: l5: r5, T6: l6: r6, T7: l7: r7, T8: l8: r8, T9: l9: r9, T10: l10: r10),
        (T0: l0: r0, T1: l1: r1, T2: l2: r2, T3: l3: r3, T4: l4: r4, T5: l5: r5, T6: l6: r6, T7: l7: r7, T8: l8: r8, T9: l9: r9, T10: l10: r10, T11: l11: r11),
    );
}

#[cfg(silk_rustc)]
pub use imp::{Eq, Ord, Ordering, PartialEq, PartialOrd};

#[cfg(not(silk_rustc))]
pub use ::core::cmp::{Eq, Ord, Ordering, PartialEq, PartialOrd};

#[cfg(silk_rustc)]
pub(crate) type CmpOption<T> = crate::option::Option<T>;
#[cfg(not(silk_rustc))]
pub(crate) type CmpOption<T> = ::core::option::Option<T>;

#[inline(always)]
pub(crate) fn to_cmp_opt<T>(o: crate::option::Option<T>) -> CmpOption<T> {
    #[cfg(silk_rustc)]
    {
        o
    }
    #[cfg(not(silk_rustc))]
    {
        match o {
            crate::option::Option::Some(v) => ::core::option::Option::Some(v),
            crate::option::Option::None => ::core::option::Option::None,
        }
    }
}

use crate::clone::Clone;
use crate::default::Default;
use crate::fmt;
use crate::hash::{Hash, Hasher};
use crate::marker::Copy;
use crate::ops::{FnMut, FnOnce};

/// A helper struct for reverse ordering.
#[repr(transparent)]
pub struct Reverse<T>(pub T);

impl<T: Clone> Clone for Reverse<T> {
    #[inline]
    fn clone(&self) -> Self {
        Reverse(self.0.clone())
    }
}

impl<T: Copy> Copy for Reverse<T> {}

impl<T: Default> Default for Reverse<T> {
    #[inline]
    fn default() -> Self {
        Reverse(T::default())
    }
}

#[automatically_derived]
impl<T: PartialEq> PartialEq for Reverse<T> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl<T: Eq> Eq for Reverse<T> {}

impl<T: PartialOrd> PartialOrd for Reverse<T> {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> CmpOption<Ordering> {
        other.0.partial_cmp(&self.0)
    }

    #[inline]
    fn lt(&self, other: &Self) -> bool {
        other.0 < self.0
    }

    #[inline]
    fn le(&self, other: &Self) -> bool {
        other.0 <= self.0
    }

    #[inline]
    fn gt(&self, other: &Self) -> bool {
        other.0 > self.0
    }

    #[inline]
    fn ge(&self, other: &Self) -> bool {
        other.0 >= self.0
    }
}

impl<T: Ord> Ord for Reverse<T> {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        other.0.cmp(&self.0)
    }
}

impl<T: Hash> Hash for Reverse<T> {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

impl<T: fmt::Debug> fmt::Debug for Reverse<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Reverse").field(&self.0).finish()
    }
}

/// Compares and returns the minimum of two values.
#[inline]
pub fn min<T: Ord>(v1: T, v2: T) -> T {
    min_by(v1, v2, Ord::cmp)
}

/// Compares and returns the minimum of two values with respect to `compare`.
#[inline]
pub fn min_by<T, F: FnOnce(&T, &T) -> Ordering>(v1: T, v2: T, compare: F) -> T {
    match compare(&v1, &v2) {
        Ordering::Less | Ordering::Equal => v1,
        Ordering::Greater => v2,
    }
}

/// Returns the element that gives the minimum value from the specified function.
#[inline]
pub fn min_by_key<T, F: FnMut(&T) -> K, K: Ord>(v1: T, v2: T, mut f: F) -> T {
    min_by(v1, v2, |a, b| f(a).cmp(&f(b)))
}

/// Compares and returns the maximum of two values.
#[inline]
pub fn max<T: Ord>(v1: T, v2: T) -> T {
    max_by(v1, v2, Ord::cmp)
}

/// Compares and returns the maximum of two values with respect to `compare`.
#[inline]
pub fn max_by<T, F: FnOnce(&T, &T) -> Ordering>(v1: T, v2: T, compare: F) -> T {
    match compare(&v1, &v2) {
        Ordering::Less | Ordering::Equal => v2,
        Ordering::Greater => v1,
    }
}

/// Returns the element that gives the maximum value from the specified function.
#[inline]
pub fn max_by_key<T, F: FnMut(&T) -> K, K: Ord>(v1: T, v2: T, mut f: F) -> T {
    max_by(v1, v2, |a, b| f(a).cmp(&f(b)))
}

/// Compares and returns the minimum and maximum of two values `[min, max]`.
#[inline]
pub fn minmax<T: Ord>(v1: T, v2: T) -> [T; 2] {
    minmax_by(v1, v2, Ord::cmp)
}

/// Compares and returns `[min, max]` according to `compare`.
#[inline]
pub fn minmax_by<T, F: FnOnce(&T, &T) -> Ordering>(v1: T, v2: T, compare: F) -> [T; 2] {
    match compare(&v1, &v2) {
        Ordering::Less | Ordering::Equal => [v1, v2],
        Ordering::Greater => [v2, v1],
    }
}

/// Compares and returns `[min, max]` according to key extraction function `f`.
#[inline]
pub fn minmax_by_key<T, F: FnMut(&T) -> K, K: Ord>(v1: T, v2: T, mut f: F) -> [T; 2] {
    minmax_by(v1, v2, |a, b| f(a).cmp(&f(b)))
}
