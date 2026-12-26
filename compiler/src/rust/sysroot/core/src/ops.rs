//! Overloadable operators, ranges, deref, drop, indexing, and function traits.

#[cfg(silk_rustc)]
mod lang_ops {
    use crate::clone::Clone;
    use crate::cmp::{Eq, Ord, Ordering, PartialEq, PartialOrd};
    use crate::default::Default;
    use crate::fmt;
    use crate::hash::{Hash, Hasher};
    use crate::marker::{Copy, Sized};
    use crate::option::Option::{self, None, Some};

    /// Used to run custom destructor code when a value goes out of scope.
    #[lang = "drop"]
    pub trait Drop {
        fn drop(&mut self);
    }

    /// Used for immutable dereferencing operations (`*v`).
    #[lang = "deref"]
    pub trait Deref {
        type Target: ?Sized;
        fn deref(&self) -> &Self::Target;
    }

    /// Used for mutable dereferencing operations (`*v = ...`).
    #[lang = "deref_mut"]
    pub trait DerefMut: Deref {
        fn deref_mut(&mut self) -> &mut Self::Target;
    }

    /// Used for method-call receiver types.
    #[lang = "receiver"]
    pub trait Receiver {
        type Target: ?Sized;
    }

    impl<P: Deref + ?Sized> Receiver for P {
        type Target = P::Target;
    }

    /// Used to indicate a type can be coerced to another unsized type.
    #[lang = "coerce_unsized"]
    pub trait CoerceUnsized<T: ?Sized> {}

    /// Used to allow `dyn Trait` upcasting / dispatch.
    #[lang = "dispatch_from_dyn"]
    pub trait DispatchFromDyn<T: ?Sized> {}

    impl<'a, 'b: 'a, T: ?Sized + crate::marker::Unsize<U>, U: ?Sized> CoerceUnsized<&'a U> for &'b T {}
    impl<'a, 'b: 'a, T: ?Sized + crate::marker::Unsize<U>, U: ?Sized> CoerceUnsized<&'a mut U>
        for &'b mut T
    {
    }
    impl<'a, T: ?Sized + crate::marker::Unsize<U>, U: ?Sized> CoerceUnsized<&'a U> for &'a mut T {}
    impl<'a, T: ?Sized + crate::marker::Unsize<U>, U: ?Sized> CoerceUnsized<*const U> for &'a T {}
    impl<'a, T: ?Sized + crate::marker::Unsize<U>, U: ?Sized> CoerceUnsized<*const U> for &'a mut T {}
    impl<'a, T: ?Sized + crate::marker::Unsize<U>, U: ?Sized> CoerceUnsized<*mut U> for &'a mut T {}
    impl<T: ?Sized + crate::marker::Unsize<U>, U: ?Sized> CoerceUnsized<*const U> for *const T {}
    impl<T: ?Sized + crate::marker::Unsize<U>, U: ?Sized> CoerceUnsized<*const U> for *mut T {}
    impl<T: ?Sized + crate::marker::Unsize<U>, U: ?Sized> CoerceUnsized<*mut U> for *mut T {}

    impl<'a, T: ?Sized + crate::marker::Unsize<U>, U: ?Sized> DispatchFromDyn<&'a U> for &'a T {}
    impl<'a, T: ?Sized + crate::marker::Unsize<U>, U: ?Sized> DispatchFromDyn<&'a mut U>
        for &'a mut T
    {
    }
    impl<T: ?Sized + crate::marker::Unsize<U>, U: ?Sized> DispatchFromDyn<*const U> for *const T {}
    impl<T: ?Sized + crate::marker::Unsize<U>, U: ?Sized> DispatchFromDyn<*mut U> for *mut T {}

    impl<T: ?Sized> Deref for &T {
        type Target = T;
        #[inline(always)]
        fn deref(&self) -> &T {
            *self
        }
    }

    impl<T: ?Sized> Deref for &mut T {
        type Target = T;
        #[inline(always)]
        fn deref(&self) -> &T {
            *self
        }
    }

    impl<T: ?Sized> DerefMut for &mut T {
        #[inline(always)]
        fn deref_mut(&mut self) -> &mut T {
            *self
        }
    }

    /// Used for indexing operations (`container[index]`).
    #[lang = "index"]
    pub trait Index<Idx: ?Sized> {
        type Output: ?Sized;
        #[cfg_attr(silk_rustc, track_caller)]
        fn index(&self, index: Idx) -> &Self::Output;
    }

    /// Used for mutable indexing operations (`container[index] = value`).
    #[lang = "index_mut"]
    pub trait IndexMut<Idx: ?Sized>: Index<Idx> {
        #[cfg_attr(silk_rustc, track_caller)]
        fn index_mut(&mut self, index: Idx) -> &mut Self::Output;
    }

    /// The version of the call operator that takes a by-value receiver.
    #[lang = "fn_once"]
    pub trait FnOnce<Args> {
        type Output;
        extern "rust-call" fn call_once(self, args: Args) -> Self::Output;
    }

    /// The version of the call operator that takes a mutable receiver.
    #[lang = "fn_mut"]
    pub trait FnMut<Args>: FnOnce<Args> {
        extern "rust-call" fn call_mut(&mut self, args: Args) -> Self::Output;
    }

    /// The version of the call operator that takes an immutable receiver.
    #[lang = "fn"]
    pub trait Fn<Args>: FnMut<Args> {
        extern "rust-call" fn call(&self, args: Args) -> Self::Output;
    }

    #[lang = "async_fn_once"]
    pub trait AsyncFnOnce<Args> {
        type Output;
        type CallOnceFuture: crate::future::Future<Output = Self::Output>;
        extern "rust-call" fn async_call_once(self, args: Args) -> Self::CallOnceFuture;
    }

    #[lang = "async_fn_mut"]
    pub trait AsyncFnMut<Args>: AsyncFnOnce<Args> {
        type CallRefFuture<'a>: crate::future::Future<Output = Self::Output>
        where
            Self: 'a;
        extern "rust-call" fn async_call_mut(&mut self, args: Args) -> Self::CallRefFuture<'_>;
    }

    #[lang = "async_fn"]
    pub trait AsyncFn<Args>: AsyncFnMut<Args> {
        extern "rust-call" fn async_call(&self, args: Args) -> Self::CallRefFuture<'_>;
    }

    // What can be called and returns a future.
    impl<Args, F: FnOnce<Args>> AsyncFnOnce<Args> for F
    where
        F::Output: crate::future::Future,
    {
        type CallOnceFuture = F::Output;
        type Output = <F::Output as crate::future::Future>::Output;
        extern "rust-call" fn async_call_once(self, args: Args) -> F::Output {
            self.call_once(args)
        }
    }

    impl<Args, F: FnMut<Args>> AsyncFnMut<Args> for F
    where
        F::Output: crate::future::Future,
    {
        type CallRefFuture<'a> = F::Output where F: 'a;
        extern "rust-call" fn async_call_mut(&mut self, args: Args) -> F::Output {
            self.call_mut(args)
        }
    }

    impl<Args, F: Fn<Args>> AsyncFn<Args> for F
    where
        F::Output: crate::future::Future,
    {
        extern "rust-call" fn async_call(&self, args: Args) -> F::Output {
            self.call(args)
        }
    }

    /// The one call of an async closure that lends itself to its futures: the future owns it.
    #[lang = "async_lend_once"]
    pub async fn async_lend_once<F: AsyncFnMut<Args>, Args>(mut f: F, args: Args) -> F::Output {
        f.async_call_mut(args).await
    }

    macro_rules! bin_op_trait {
        ($lang:literal, $trait_name:ident, $method:ident) => {
            #[lang = $lang]
            pub trait $trait_name<Rhs = Self> {
                type Output;
                fn $method(self, rhs: Rhs) -> Self::Output;
            }
        };
    }

    macro_rules! assign_op_trait {
        ($lang:literal, $trait_name:ident, $method:ident) => {
            #[lang = $lang]
            pub trait $trait_name<Rhs = Self> {
                fn $method(&mut self, rhs: Rhs);
            }
        };
    }

    bin_op_trait!("add", Add, add);
    bin_op_trait!("sub", Sub, sub);
    bin_op_trait!("mul", Mul, mul);
    bin_op_trait!("div", Div, div);
    bin_op_trait!("rem", Rem, rem);
    bin_op_trait!("bitand", BitAnd, bitand);
    bin_op_trait!("bitor", BitOr, bitor);
    bin_op_trait!("bitxor", BitXor, bitxor);
    bin_op_trait!("shl", Shl, shl);
    bin_op_trait!("shr", Shr, shr);

    assign_op_trait!("add_assign", AddAssign, add_assign);
    assign_op_trait!("sub_assign", SubAssign, sub_assign);
    assign_op_trait!("mul_assign", MulAssign, mul_assign);
    assign_op_trait!("div_assign", DivAssign, div_assign);
    assign_op_trait!("rem_assign", RemAssign, rem_assign);
    assign_op_trait!("bitand_assign", BitAndAssign, bitand_assign);
    assign_op_trait!("bitor_assign", BitOrAssign, bitor_assign);
    assign_op_trait!("bitxor_assign", BitXorAssign, bitxor_assign);
    assign_op_trait!("shl_assign", ShlAssign, shl_assign);
    assign_op_trait!("shr_assign", ShrAssign, shr_assign);

    #[lang = "neg"]
    pub trait Neg {
        type Output;
        fn neg(self) -> Self::Output;
    }

    #[lang = "not"]
    pub trait Not {
        type Output;
        fn not(self) -> Self::Output;
    }

    /// An unbounded range (`..`).
    #[lang = "RangeFull"]
    pub struct RangeFull;

    /// A (half-open) range bounded inclusively below and exclusively above (`start..end`).
    #[lang = "Range"]
    pub struct Range<Idx> {
        pub start: Idx,
        pub end: Idx,
    }

    /// A range only bounded inclusively below (`start..`).
    #[derive(Hash)]
    #[lang = "RangeFrom"]
    pub struct RangeFrom<Idx> {
        pub start: Idx,
    }

    /// A range only bounded exclusively above (`..end`).
    #[derive(Hash)]
    #[lang = "RangeTo"]
    pub struct RangeTo<Idx> {
        pub end: Idx,
    }

    /// A range bounded inclusively below and above (`start..=end`).
    #[derive(Hash)]
    #[lang = "RangeInclusive"]
    pub struct RangeInclusive<Idx> {
        pub(crate) start: Idx,
        pub(crate) end: Idx,
        pub(crate) exhausted: bool,
    }

    /// A range only bounded inclusively above (`..=end`).
    #[derive(Hash)]
    #[lang = "RangeToInclusive"]
    pub struct RangeToInclusive<Idx> {
        pub end: Idx,
    }

    impl Clone for RangeFull {
        #[inline]
        fn clone(&self) -> Self {
            RangeFull
        }
    }
    impl Copy for RangeFull {}
    #[automatically_derived]
    impl PartialEq for RangeFull {
        #[inline]
        fn eq(&self, _other: &Self) -> bool {
            true
        }
    }
    impl Eq for RangeFull {}
    impl Hash for RangeFull {
        #[inline]
        fn hash<H: Hasher>(&self, _state: &mut H) {}
    }
    impl fmt::Debug for RangeFull {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("..")
        }
    }

    impl Default for RangeFull {
        #[inline]
        fn default() -> Self {
            RangeFull
        }
    }
    impl<Idx: Default> Default for Range<Idx> {
        #[inline]
        fn default() -> Self {
            Range {
                start: Idx::default(),
                end: Idx::default(),
            }
        }
    }

    impl<Idx: Clone> Clone for Range<Idx> {
        #[inline]
        fn clone(&self) -> Self {
            Range {
                start: self.start.clone(),
                end: self.end.clone(),
            }
        }
    }
    #[automatically_derived]
    impl<Idx: PartialEq> PartialEq for Range<Idx> {
        #[inline]
        fn eq(&self, other: &Self) -> bool {
            self.start == other.start && self.end == other.end
        }
    }
    impl<Idx: Eq> Eq for Range<Idx> {}
    impl<Idx: Hash> Hash for Range<Idx> {
        #[inline]
        fn hash<H: Hasher>(&self, state: &mut H) {
            self.start.hash(state);
            self.end.hash(state);
        }
    }
    impl<Idx: fmt::Debug> fmt::Debug for Range<Idx> {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            try_res!(self.start.fmt(f));
            try_res!(f.write_str(".."));
            self.end.fmt(f)
        }
    }

    impl<Idx: PartialOrd<Idx>> Range<Idx> {
        #[inline]
        pub fn contains<U>(&self, item: &U) -> bool
        where
            Idx: PartialOrd<U>,
            U: ?Sized + PartialOrd<Idx>,
        {
            <Self as RangeBounds<Idx>>::contains(self, item)
        }

        #[inline]
        pub fn is_empty(&self) -> bool {
            !(self.start < self.end)
        }
    }

    impl<Idx: Clone> Clone for RangeFrom<Idx> {
        #[inline]
        fn clone(&self) -> Self {
            RangeFrom {
                start: self.start.clone(),
            }
        }
    }
    #[automatically_derived]
    impl<Idx: PartialEq> PartialEq for RangeFrom<Idx> {
        #[inline]
        fn eq(&self, other: &Self) -> bool {
            self.start == other.start
        }
    }
    impl<Idx: Eq> Eq for RangeFrom<Idx> {}
    impl<Idx: fmt::Debug> fmt::Debug for RangeFrom<Idx> {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            try_res!(self.start.fmt(f));
            f.write_str("..")
        }
    }
    impl<Idx: PartialOrd<Idx>> RangeFrom<Idx> {
        #[inline]
        pub fn contains<U>(&self, item: &U) -> bool
        where
            Idx: PartialOrd<U>,
            U: ?Sized + PartialOrd<Idx>,
        {
            <Self as RangeBounds<Idx>>::contains(self, item)
        }
    }

    impl<Idx: Clone> Clone for RangeTo<Idx> {
        #[inline]
        fn clone(&self) -> Self {
            RangeTo {
                end: self.end.clone(),
            }
        }
    }
    impl<Idx: Copy> Copy for RangeTo<Idx> {}
    #[automatically_derived]
    impl<Idx: PartialEq> PartialEq for RangeTo<Idx> {
        #[inline]
        fn eq(&self, other: &Self) -> bool {
            self.end == other.end
        }
    }
    impl<Idx: Eq> Eq for RangeTo<Idx> {}
    impl<Idx: fmt::Debug> fmt::Debug for RangeTo<Idx> {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            try_res!(f.write_str(".."));
            self.end.fmt(f)
        }
    }
    impl<Idx: PartialOrd<Idx>> RangeTo<Idx> {
        #[inline]
        pub fn contains<U>(&self, item: &U) -> bool
        where
            Idx: PartialOrd<U>,
            U: ?Sized + PartialOrd<Idx>,
        {
            <Self as RangeBounds<Idx>>::contains(self, item)
        }
    }

    impl<Idx> RangeInclusive<Idx> {
        #[inline]
        #[rustc_promotable]
        pub const fn new(start: Idx, end: Idx) -> Self {
            RangeInclusive {
                start,
                end,
                exhausted: false,
            }
        }

        #[inline]
        pub const fn start(&self) -> &Idx {
            &self.start
        }

        #[inline]
        pub const fn end(&self) -> &Idx {
            &self.end
        }

        #[inline]
        pub fn into_inner(self) -> (Idx, Idx) {
            (self.start, self.end)
        }
    }

    impl<Idx: PartialOrd> RangeInclusive<Idx> {
        #[inline]
        pub fn is_empty(&self) -> bool {
            self.exhausted || !(self.start <= self.end)
        }

        #[inline]
        pub fn contains<U>(&self, item: &U) -> bool
        where
            Idx: PartialOrd<U>,
            U: ?Sized + PartialOrd<Idx>,
        {
            <Self as RangeBounds<Idx>>::contains(self, item)
        }
    }

    impl<Idx: Clone> Clone for RangeInclusive<Idx> {
        #[inline]
        fn clone(&self) -> Self {
            RangeInclusive {
                start: self.start.clone(),
                end: self.end.clone(),
                exhausted: self.exhausted,
            }
        }
    }
    #[automatically_derived]
    impl<Idx: PartialEq> PartialEq for RangeInclusive<Idx> {
        #[inline]
        fn eq(&self, other: &Self) -> bool {
            self.start == other.start && self.end == other.end && self.exhausted == other.exhausted
        }
    }
    impl<Idx: Eq> Eq for RangeInclusive<Idx> {}
    impl<Idx: fmt::Debug> fmt::Debug for RangeInclusive<Idx> {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            try_res!(self.start.fmt(f));
            try_res!(f.write_str("..="));
            try_res!(self.end.fmt(f));
            if self.exhausted { f.write_str(" (exhausted)") } else { Ok(()) }
        }
    }

    impl<Idx: Clone> Clone for RangeToInclusive<Idx> {
        #[inline]
        fn clone(&self) -> Self {
            RangeToInclusive {
                end: self.end.clone(),
            }
        }
    }
    impl<Idx: Copy> Copy for RangeToInclusive<Idx> {}
    #[automatically_derived]
    impl<Idx: PartialEq> PartialEq for RangeToInclusive<Idx> {
        #[inline]
        fn eq(&self, other: &Self) -> bool {
            self.end == other.end
        }
    }
    impl<Idx: Eq> Eq for RangeToInclusive<Idx> {}
    impl<Idx: fmt::Debug> fmt::Debug for RangeToInclusive<Idx> {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            try_res!(f.write_str("..="));
            self.end.fmt(f)
        }
    }
    impl<Idx: PartialOrd<Idx>> RangeToInclusive<Idx> {
        #[inline]
        pub fn contains<U>(&self, item: &U) -> bool
        where
            Idx: PartialOrd<U>,
            U: ?Sized + PartialOrd<Idx>,
        {
            <Self as RangeBounds<Idx>>::contains(self, item)
        }
    }

    /// An endpoint of a range of keys.
    #[derive(Hash)]
    pub enum Bound<T> {
        Included(T),
        Excluded(T),
        Unbounded,
    }

    impl<T> Bound<T> {
        #[inline]
        pub const fn as_ref(&self) -> Bound<&T> {
            match *self {
                Bound::Included(ref x) => Bound::Included(x),
                Bound::Excluded(ref x) => Bound::Excluded(x),
                Bound::Unbounded => Bound::Unbounded,
            }
        }

        #[inline]
        pub const fn as_mut(&mut self) -> Bound<&mut T> {
            match *self {
                Bound::Included(ref mut x) => Bound::Included(x),
                Bound::Excluded(ref mut x) => Bound::Excluded(x),
                Bound::Unbounded => Bound::Unbounded,
            }
        }

        #[inline]
        pub fn map<U, F: FnOnce(T) -> U>(self, f: F) -> Bound<U> {
            match self {
                Bound::Included(x) => Bound::Included(f(x)),
                Bound::Excluded(x) => Bound::Excluded(f(x)),
                Bound::Unbounded => Bound::Unbounded,
            }
        }
    }

    impl<T: Clone> Bound<&T> {
        #[inline]
        pub fn cloned(self) -> Bound<T> {
            match self {
                Bound::Included(x) => Bound::Included(x.clone()),
                Bound::Excluded(x) => Bound::Excluded(x.clone()),
                Bound::Unbounded => Bound::Unbounded,
            }
        }
    }

    impl<T: Copy> Bound<&T> {
        #[inline]
        pub const fn copied(self) -> Bound<T> {
            match self {
                Bound::Included(x) => Bound::Included(*x),
                Bound::Excluded(x) => Bound::Excluded(*x),
                Bound::Unbounded => Bound::Unbounded,
            }
        }
    }

    impl<T: Clone> Clone for Bound<T> {
        #[inline]
        fn clone(&self) -> Self {
            match self {
                Bound::Included(x) => Bound::Included(x.clone()),
                Bound::Excluded(x) => Bound::Excluded(x.clone()),
                Bound::Unbounded => Bound::Unbounded,
            }
        }
    }
    impl<T: Copy> Copy for Bound<T> {}
    #[automatically_derived]
    impl<T: PartialEq> PartialEq for Bound<T> {
        #[inline]
        fn eq(&self, other: &Self) -> bool {
            match (self, other) {
                (Bound::Included(a), Bound::Included(b)) => a == b,
                (Bound::Excluded(a), Bound::Excluded(b)) => a == b,
                (Bound::Unbounded, Bound::Unbounded) => true,
                _ => false,
            }
        }
    }
    impl<T: Eq> Eq for Bound<T> {}
    impl<T: fmt::Debug> fmt::Debug for Bound<T> {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            match self {
                Bound::Included(x) => f.debug_tuple("Included").field(x).finish(),
                Bound::Excluded(x) => f.debug_tuple("Excluded").field(x).finish(),
                Bound::Unbounded => f.write_str("Unbounded"),
            }
        }
    }

    /// Implemented by Rust's built-in range types.
    pub trait RangeBounds<T: ?Sized> {
        fn start_bound(&self) -> Bound<&T>;
        fn end_bound(&self) -> Bound<&T>;

        fn contains<U>(&self, item: &U) -> bool
        where
            T: PartialOrd<U>,
            U: ?Sized + PartialOrd<T>,
        {
            let start_ok = match self.start_bound() {
                Bound::Included(start) => start <= item,
                Bound::Excluded(start) => start < item,
                Bound::Unbounded => true,
            };
            let end_ok = match self.end_bound() {
                Bound::Included(end) => item <= end,
                Bound::Excluded(end) => item < end,
                Bound::Unbounded => true,
            };
            start_ok && end_ok
        }
    }

    impl<T: ?Sized> RangeBounds<T> for RangeFull {
        #[inline]
        fn start_bound(&self) -> Bound<&T> {
            Bound::Unbounded
        }
        #[inline]
        fn end_bound(&self) -> Bound<&T> {
            Bound::Unbounded
        }
    }

    impl<T> RangeBounds<T> for Range<T> {
        #[inline]
        fn start_bound(&self) -> Bound<&T> {
            Bound::Included(&self.start)
        }
        #[inline]
        fn end_bound(&self) -> Bound<&T> {
            Bound::Excluded(&self.end)
        }
    }

    impl<T> RangeBounds<T> for RangeFrom<T> {
        #[inline]
        fn start_bound(&self) -> Bound<&T> {
            Bound::Included(&self.start)
        }
        #[inline]
        fn end_bound(&self) -> Bound<&T> {
            Bound::Unbounded
        }
    }

    impl<T> RangeBounds<T> for RangeTo<T> {
        #[inline]
        fn start_bound(&self) -> Bound<&T> {
            Bound::Unbounded
        }
        #[inline]
        fn end_bound(&self) -> Bound<&T> {
            Bound::Excluded(&self.end)
        }
    }

    impl<T> RangeBounds<T> for RangeInclusive<T> {
        #[inline]
        fn start_bound(&self) -> Bound<&T> {
            Bound::Included(&self.start)
        }
        #[inline]
        fn end_bound(&self) -> Bound<&T> {
            if self.exhausted {
                Bound::Excluded(&self.end)
            } else {
                Bound::Included(&self.end)
            }
        }
    }

    impl<T> RangeBounds<T> for RangeToInclusive<T> {
        #[inline]
        fn start_bound(&self) -> Bound<&T> {
            Bound::Unbounded
        }
        #[inline]
        fn end_bound(&self) -> Bound<&T> {
            Bound::Included(&self.end)
        }
    }

    impl<T> RangeBounds<T> for (Bound<T>, Bound<T>) {
        #[inline]
        fn start_bound(&self) -> Bound<&T> {
            self.0.as_ref()
        }
        #[inline]
        fn end_bound(&self) -> Bound<&T> {
            self.1.as_ref()
        }
    }

    impl<'a, T: ?Sized> RangeBounds<T> for (Bound<&'a T>, Bound<&'a T>) {
        #[inline]
        fn start_bound(&self) -> Bound<&T> {
            self.0
        }
        #[inline]
        fn end_bound(&self) -> Bound<&T> {
            self.1
        }
    }

    impl<'a, T> RangeBounds<T> for Range<&'a T> {
        #[inline]
        fn start_bound(&self) -> Bound<&T> {
            Bound::Included(self.start)
        }
        #[inline]
        fn end_bound(&self) -> Bound<&T> {
            Bound::Excluded(self.end)
        }
    }

    impl<'a, T> RangeBounds<T> for RangeFrom<&'a T> {
        #[inline]
        fn start_bound(&self) -> Bound<&T> {
            Bound::Included(self.start)
        }
        #[inline]
        fn end_bound(&self) -> Bound<&T> {
            Bound::Unbounded
        }
    }

    impl<'a, T> RangeBounds<T> for RangeTo<&'a T> {
        #[inline]
        fn start_bound(&self) -> Bound<&T> {
            Bound::Unbounded
        }
        #[inline]
        fn end_bound(&self) -> Bound<&T> {
            Bound::Excluded(self.end)
        }
    }

    impl<'a, T> RangeBounds<T> for RangeInclusive<&'a T> {
        #[inline]
        fn start_bound(&self) -> Bound<&T> {
            Bound::Included(self.start)
        }
        #[inline]
        fn end_bound(&self) -> Bound<&T> {
            Bound::Included(self.end)
        }
    }

    impl<'a, T> RangeBounds<T> for RangeToInclusive<&'a T> {
        #[inline]
        fn start_bound(&self) -> Bound<&T> {
            Bound::Unbounded
        }
        #[inline]
        fn end_bound(&self) -> Bound<&T> {
            Bound::Included(self.end)
        }
    }

    /// The ranges with exactly one bound.
    pub trait OneSidedRange<T>: RangeBounds<T> {}
    impl<T> OneSidedRange<T> for RangeTo<T> {}
    impl<T> OneSidedRange<T> for RangeFrom<T> {}
    impl<T> OneSidedRange<T> for RangeToInclusive<T> {}
}

#[cfg(silk_rustc)]
pub use lang_ops::{
    Add, AddAssign, AsyncFn, AsyncFnMut, AsyncFnOnce, BitAnd, BitAndAssign, BitOr, BitOrAssign,
    BitXor, BitXorAssign, Bound, CoerceUnsized, Deref, DerefMut, DispatchFromDyn, Div, DivAssign,
    Drop, Fn, FnMut, FnOnce, Index, IndexMut, Mul, MulAssign, Neg, Not, OneSidedRange, Range,
    RangeBounds, RangeFrom, RangeFull, RangeInclusive, RangeTo, RangeToInclusive, Receiver, Rem, RemAssign, Shl,
    ShlAssign, Shr, ShrAssign, Sub, SubAssign,
};

#[cfg(not(silk_rustc))]
pub use ::core::ops::{
    Add, AddAssign, BitAnd, BitAndAssign, BitOr, BitOrAssign, BitXor, BitXorAssign, Bound, Deref,
    DerefMut, Div, DivAssign, Drop, Fn, FnMut, FnOnce, Index, IndexMut, Mul, MulAssign, Neg, Not,
    Range, RangeBounds, RangeFrom, RangeFull, RangeInclusive, RangeTo, RangeToInclusive, Rem,
    RemAssign, Shl, ShlAssign, Shr, ShrAssign, Sub, SubAssign,
};

#[cfg(not(silk_rustc))]
pub trait OneSidedRange<T>: RangeBounds<T> {}

#[cfg(not(silk_rustc))]
pub trait CoerceUnsized<T: ?Sized> {}
#[cfg(not(silk_rustc))]
pub trait DispatchFromDyn<T: ?Sized> {}
#[cfg(not(silk_rustc))]
pub trait Receiver {
    type Target: ?Sized;
}
#[cfg(not(silk_rustc))]
impl<P: Deref + ?Sized> Receiver for P {
    type Target = P::Target;
}

use crate::clone::Clone;
use crate::cmp::{Eq, PartialEq};
use crate::fmt;
use crate::hash::{Hash, Hasher};
use crate::marker::{Copy, Sized};
use crate::option::Option::{self, None, Some};

/// Used to tell an operation whether it should exit early or go on as usual.
#[cfg_attr(silk_rustc, lang = "ControlFlow")]
pub enum ControlFlow<B, C = ()> {
    Continue(C),
    Break(B),
}

impl<B, C> ControlFlow<B, C> {
    #[inline]
    pub const fn is_break(&self) -> bool {
        match *self {
            ControlFlow::Break(_) => true,
            ControlFlow::Continue(_) => false,
        }
    }

    #[inline]
    pub const fn is_continue(&self) -> bool {
        match *self {
            ControlFlow::Continue(_) => true,
            ControlFlow::Break(_) => false,
        }
    }

    #[inline]
    pub const fn break_ok(self) -> Result<B, C> {
        match self {
            ControlFlow::Continue(c) => Err(c),
            ControlFlow::Break(b) => Ok(b),
        }
    }

    /// The value of `Continue` as `Ok`, or of `Break` as `Err`.
    #[inline]
    pub const fn continue_ok(self) -> Result<C, B> {
        match self {
            ControlFlow::Continue(c) => Ok(c),
            ControlFlow::Break(b) => Err(b),
        }
    }

    /// The value of `Break`, if any.
    #[inline]
    pub fn break_value(self) -> Option<B> {
        match self {
            ControlFlow::Break(b) => Some(b),
            ControlFlow::Continue(_) => None,
        }
    }

    #[inline]
    pub fn continue_value(self) -> Option<C> {
        match self {
            ControlFlow::Continue(c) => Some(c),
            ControlFlow::Break(_) => None,
        }
    }

    #[inline]
    pub fn map_break<T, F: FnOnce(B) -> T>(self, f: F) -> ControlFlow<T, C> {
        match self {
            ControlFlow::Continue(c) => ControlFlow::Continue(c),
            ControlFlow::Break(b) => ControlFlow::Break(f(b)),
        }
    }

    #[inline]
    pub fn map_continue<T, F: FnOnce(C) -> T>(self, f: F) -> ControlFlow<B, T> {
        match self {
            ControlFlow::Continue(c) => ControlFlow::Continue(f(c)),
            ControlFlow::Break(b) => ControlFlow::Break(b),
        }
    }
}

impl<B: Clone, C: Clone> Clone for ControlFlow<B, C> {
    #[inline]
    fn clone(&self) -> Self {
        match self {
            ControlFlow::Continue(c) => ControlFlow::Continue(c.clone()),
            ControlFlow::Break(b) => ControlFlow::Break(b.clone()),
        }
    }
}

impl<B: Copy, C: Copy> Copy for ControlFlow<B, C> {}

#[automatically_derived]
impl<B: PartialEq, C: PartialEq> PartialEq for ControlFlow<B, C> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (ControlFlow::Continue(a), ControlFlow::Continue(b)) => a == b,
            (ControlFlow::Break(a), ControlFlow::Break(b)) => a == b,
            _ => false,
        }
    }
}

impl<B: Eq, C: Eq> Eq for ControlFlow<B, C> {}

impl<B: Hash, C: Hash> Hash for ControlFlow<B, C> {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        crate::mem::discriminant(self).hash(state);
        match self {
            ControlFlow::Continue(c) => c.hash(state),
            ControlFlow::Break(b) => b.hash(state),
        }
    }
}

impl<B: fmt::Debug, C: fmt::Debug> fmt::Debug for ControlFlow<B, C> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ControlFlow::Continue(c) => f.debug_tuple("Continue").field(c).finish(),
            ControlFlow::Break(b) => f.debug_tuple("Break").field(b).finish(),
        }
    }
}

/// Used to specify which types can be produced from a residual in `Try` (`?`).
#[cfg_attr(silk_rustc, lang = "FromResidual")]
pub trait FromResidual<R = <Self as Try>::Residual> {
    #[cfg_attr(silk_rustc, lang = "from_residual")]
    fn from_residual(residual: R) -> Self;
}

/// The `?` operator and `try` blocks trait.
#[cfg_attr(silk_rustc, lang = "Try")]
pub trait Try: FromResidual {
    type Output;
    type Residual;

    #[cfg_attr(silk_rustc, lang = "from_output")]
    fn from_output(output: Self::Output) -> Self;

    #[cfg_attr(silk_rustc, lang = "branch")]
    fn branch(self) -> ControlFlow<Self::Residual, Self::Output>;
}

impl<B, C> FromResidual<ControlFlow<B, crate::convert::Infallible>> for ControlFlow<B, C> {
    #[inline]
    fn from_residual(residual: ControlFlow<B, crate::convert::Infallible>) -> Self {
        match residual {
            ControlFlow::Break(b) => ControlFlow::Break(b),
        }
    }
}

impl<B, C> Try for ControlFlow<B, C> {
    type Output = C;
    type Residual = ControlFlow<B, crate::convert::Infallible>;

    #[inline]
    fn from_output(output: C) -> Self {
        ControlFlow::Continue(output)
    }

    #[inline]
    fn branch(self) -> ControlFlow<Self::Residual, Self::Output> {
        match self {
            ControlFlow::Continue(c) => ControlFlow::Continue(c),
            ControlFlow::Break(b) => ControlFlow::Break(ControlFlow::Break(b)),
        }
    }
}
