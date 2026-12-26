//! Several mutable borrows of one slice at once (`<[T]>::get_disjoint_mut`).

use crate::clone::Clone;
use crate::cmp::{Eq, PartialEq};
use crate::fmt;
use crate::marker::Copy;
use crate::mem::MaybeUninit;
use crate::ops::{Range, RangeInclusive};
use crate::ptr;
use crate::result::Result::{self, Err, Ok};

use super::SliceIndex;

/// Why `get_disjoint_mut` could not borrow.
pub enum GetDisjointMutError {
    /// An index is outside the slice.
    IndexOutOfBounds,
    /// Two indices name a common element.
    OverlappingIndices,
}

impl Clone for GetDisjointMutError {
    fn clone(&self) -> Self {
        match self {
            GetDisjointMutError::IndexOutOfBounds => GetDisjointMutError::IndexOutOfBounds,
            GetDisjointMutError::OverlappingIndices => GetDisjointMutError::OverlappingIndices,
        }
    }
}

#[automatically_derived]
impl PartialEq for GetDisjointMutError {
    fn eq(&self, other: &Self) -> bool {
        matches!(
            (self, other),
            (GetDisjointMutError::IndexOutOfBounds, GetDisjointMutError::IndexOutOfBounds)
                | (GetDisjointMutError::OverlappingIndices, GetDisjointMutError::OverlappingIndices)
        )
    }
}

impl Eq for GetDisjointMutError {}

impl fmt::Debug for GetDisjointMutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            GetDisjointMutError::IndexOutOfBounds => "IndexOutOfBounds",
            GetDisjointMutError::OverlappingIndices => "OverlappingIndices",
        })
    }
}

impl fmt::Display for GetDisjointMutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            GetDisjointMutError::IndexOutOfBounds => "an index is out of bounds",
            GetDisjointMutError::OverlappingIndices => "there were overlapping indices",
        })
    }
}

impl crate::error::Error for GetDisjointMutError {}

/// The indices that `get_disjoint_mut` takes.
#[doc(hidden)]
pub unsafe trait GetDisjointMutIndex: Clone {
    fn is_in_bounds(&self, len: usize) -> bool;
    fn is_overlapping(&self, other: &Self) -> bool;
}

unsafe impl GetDisjointMutIndex for usize {
    #[inline]
    fn is_in_bounds(&self, len: usize) -> bool {
        *self < len
    }
    #[inline]
    fn is_overlapping(&self, other: &Self) -> bool {
        *self == *other
    }
}

unsafe impl GetDisjointMutIndex for Range<usize> {
    #[inline]
    fn is_in_bounds(&self, len: usize) -> bool {
        self.start <= self.end && self.end <= len
    }
    #[inline]
    fn is_overlapping(&self, other: &Self) -> bool {
        self.start < other.end && other.start < self.end
    }
}

unsafe impl GetDisjointMutIndex for RangeInclusive<usize> {
    #[inline]
    fn is_in_bounds(&self, len: usize) -> bool {
        *self.start() <= *self.end() && *self.end() < len
    }
    #[inline]
    fn is_overlapping(&self, other: &Self) -> bool {
        *self.start() <= *other.end() && *other.start() <= *self.end()
    }
}

impl<T> [T] {
    /// Mutable references to several parts at once, without any check.
    #[inline]
    pub unsafe fn get_disjoint_unchecked_mut<I, const N: usize>(
        &mut self,
        indices: [I; N],
    ) -> [&mut <I as SliceIndex<[T]>>::Output; N]
    where
        I: GetDisjointMutIndex + SliceIndex<[T]>,
    {
        let slice: *mut [T] = self;
        let mut out = MaybeUninit::<&mut <I as SliceIndex<[T]>>::Output>::uninit_array::<N>();
        let mut i = 0usize;
        while i < N {
            out[i] = MaybeUninit::new(&mut *indices[i].clone().get_unchecked_mut(slice));
            i += 1;
        }
        ptr::read(
            &out as *const [MaybeUninit<&mut <I as SliceIndex<[T]>>::Output>; N]
                as *const [&mut <I as SliceIndex<[T]>>::Output; N],
        )
    }

    /// Mutable references to several parts at once, if they are inside and do not overlap.
    #[inline]
    pub fn get_disjoint_mut<I, const N: usize>(
        &mut self,
        indices: [I; N],
    ) -> Result<[&mut <I as SliceIndex<[T]>>::Output; N], GetDisjointMutError>
    where
        I: GetDisjointMutIndex + SliceIndex<[T]>,
    {
        let mut i = 0usize;
        while i < N {
            if !indices[i].is_in_bounds(self.len()) {
                return Err(GetDisjointMutError::IndexOutOfBounds);
            }
            let mut j = 0usize;
            while j < i {
                if indices[i].is_overlapping(&indices[j]) {
                    return Err(GetDisjointMutError::OverlappingIndices);
                }
                j += 1;
            }
            i += 1;
        }
        Ok(unsafe { self.get_disjoint_unchecked_mut(indices) })
    }
}
