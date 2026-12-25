//! The backward iteration, defaults and tuple collections of the adapters.

use crate::clone::Clone;
use crate::default::Default;
use crate::marker::PhantomData;
use crate::num::{Saturating, Wrapping};
use crate::option::Option::{self, None, Some};

use super::{
    Chain, Cloned, Copied, DoubleEndedIterator, Empty, Enumerate, ExactSizeIterator, Extend, Flatten, FlattenCompat,
    FromIterator, Fuse, IntoIterator, Iterator, Product, Repeat, RepeatN, RepeatWith, Rev, Skip, StepBy, Sum, Take,
};

impl<I: DoubleEndedIterator + ExactSizeIterator> DoubleEndedIterator for Skip<I> {
    #[inline]
    fn next_back(&mut self) -> Option<I::Item> {
        if self.len() > 0 { self.iter.next_back() } else { None }
    }

    #[inline]
    fn nth_back(&mut self, n: usize) -> Option<I::Item> {
        let len = self.len();
        if n < len {
            return self.iter.nth_back(n);
        }
        if len > 0 {
            self.iter.nth_back(len - 1);
        }
        None
    }
}

impl<I: DoubleEndedIterator + ExactSizeIterator> DoubleEndedIterator for Take<I> {
    #[inline]
    fn next_back(&mut self) -> Option<I::Item> {
        self.nth_back(0)
    }

    #[inline]
    fn nth_back(&mut self, n: usize) -> Option<I::Item> {
        // The items after the first `n` ones are skipped too.
        let len = self.iter.len();
        let beyond = len.saturating_sub(self.n);
        if self.n > n {
            self.n -= n + 1;
            return self.iter.nth_back(beyond.saturating_add(n));
        }
        if len > 0 {
            self.iter.nth_back(len - 1);
        }
        self.n = 0;
        None
    }
}

impl<T: Clone> DoubleEndedIterator for Take<Repeat<T>> {
    #[inline]
    fn next_back(&mut self) -> Option<T> {
        self.next()
    }
}

impl<T: Clone> ExactSizeIterator for Take<Repeat<T>> {}
impl<A, F: FnMut() -> A> ExactSizeIterator for Take<RepeatWith<F>> {}

impl<I: ExactSizeIterator> StepBy<I> {
    /// How many items of the inner iterator follow the last one that is given.
    fn after_last(&self) -> usize {
        let step = self.step + 1;
        let rest = self.iter.len() % step;
        if !self.first_take {
            rest
        } else if rest == 0 {
            step - 1
        } else {
            rest - 1
        }
    }
}

impl<I: DoubleEndedIterator + ExactSizeIterator> DoubleEndedIterator for StepBy<I> {
    #[inline]
    fn next_back(&mut self) -> Option<I::Item> {
        self.iter.nth_back(self.after_last())
    }

    #[inline]
    fn nth_back(&mut self, n: usize) -> Option<I::Item> {
        let n = n.saturating_mul(self.step + 1).saturating_add(self.after_last());
        self.iter.nth_back(n)
    }
}

impl<I: ExactSizeIterator> ExactSizeIterator for StepBy<I> {}

macro_rules! default_of_inner {
    ($($adapter:ident { $inner:ident $(, $field:ident: $value:expr)* };)*) => {$(
        impl<I: Default> Default for $adapter<I> {
            fn default() -> Self {
                $adapter { $inner: Default::default() $(, $field: $value)* }
            }
        }
    )*};
}

default_of_inner! {
    Cloned { it };
    Copied { it };
    Enumerate { iter, count: 0 };
    Rev { iter };
}

impl<I: Default> Default for Fuse<I> {
    fn default() -> Self {
        Fuse { iter: Some(I::default()) }
    }
}

impl<A: Default, B: Default> Default for Chain<A, B> {
    fn default() -> Self {
        Chain { a: Some(A::default()), b: Some(B::default()) }
    }
}

impl<I> Default for Flatten<I>
where
    I: Default + Iterator,
    I::Item: IntoIterator,
{
    fn default() -> Self {
        Flatten { inner: FlattenCompat::new(Fuse::default()) }
    }
}

impl<T> Default for Empty<T> {
    fn default() -> Self {
        Empty(PhantomData)
    }
}

impl<A> Default for RepeatN<A> {
    fn default() -> Self {
        RepeatN { count: 0, element: None }
    }
}

/// The items of `a` and then those of `b`.
pub fn chain<A, B>(a: A, b: B) -> Chain<A::IntoIter, B::IntoIter>
where
    A: IntoIterator,
    B: IntoIterator<Item = A::Item>,
{
    a.into_iter().chain(b)
}

impl Extend<()> for () {
    fn extend<T: IntoIterator<Item = ()>>(&mut self, iter: T) {
        iter.into_iter().for_each(drop)
    }
}

macro_rules! tuple_collections {
    ($($T:ident $E:ident $i:tt,)*) => {
        tuple_collections! { @each [] $([$T $E $i])* }
    };
    (@each [$($done:tt)*]) => {};
    (@each [$($done:tt)*] $next:tt $($rest:tt)*) => {
        tuple_collections! { @one $($done)* $next }
        tuple_collections! { @each [$($done)* $next] $($rest)* }
    };
    (@one $([$T:ident $E:ident $i:tt])*) => {
        impl<$($T,)* $($E: Extend<$T>,)*> Extend<($($T,)*)> for ($($E,)*) {
            fn extend<It: IntoIterator<Item = ($($T,)*)>>(&mut self, iter: It) {
                for item in iter {
                    $(self.$i.extend(Some(item.$i));)*
                }
            }
        }

        impl<$($T,)* $($E: Default + Extend<$T>,)*> FromIterator<($($T,)*)> for ($($E,)*) {
            fn from_iter<It: IntoIterator<Item = ($($T,)*)>>(iter: It) -> Self {
                let mut all = <($($E,)*)>::default();
                all.extend(iter);
                all
            }
        }
    };
}

tuple_collections! {
    A EA 0, B EB 1, C EC 2, D ED 3, E EE 4, F EF 5, G EG 6, H EH 7, I EI 8, J EJ 9, K EK 10, L EL 11,
}

macro_rules! wrapped_sum_product {
    ($wrapper:ident $($int:ident)*) => {$(
        wrapped_sum_product! { @one $wrapper $int, $wrapper<$int>, |x| x }
        wrapped_sum_product! { @one $wrapper $int, &'a $wrapper<$int>, |x| *x }
    )*};
    (@one $wrapper:ident $int:ident, $item:ty, $read:expr) => {
        impl<'a> Sum<$item> for $wrapper<$int> {
            fn sum<I: Iterator<Item = $item>>(iter: I) -> Self {
                iter.map($read).fold($wrapper(0), |a, b: $wrapper<$int>| a + b)
            }
        }

        impl<'a> Product<$item> for $wrapper<$int> {
            fn product<I: Iterator<Item = $item>>(iter: I) -> Self {
                iter.map($read).fold($wrapper(1), |a, b: $wrapper<$int>| a * b)
            }
        }
    };
}

wrapped_sum_product! { Wrapping i8 i16 i32 i64 i128 isize u8 u16 u32 u64 u128 usize }
wrapped_sum_product! { Saturating u8 u16 u32 u64 u128 usize }
