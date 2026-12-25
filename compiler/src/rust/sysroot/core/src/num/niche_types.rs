//! Integers with values their users never store, which leaves niches for enums. The compiler knows
//! their valid ranges by their names.

use crate::clone::Clone;
use crate::cmp::{Eq, Ord, PartialEq, PartialOrd};
use crate::hash::Hash;
use crate::marker::Copy;

/// Below 1_000_000_000.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct Nanoseconds(pub u32);

/// At most `isize::MAX`.
#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct UsizeNoHighBit(pub usize);
