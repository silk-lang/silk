#![no_std]
#![cfg_attr(silk_rustc, allow(internal_features))]

#[cfg(silk_rustc)]
extern crate core;

pub mod alloc;
pub mod borrow;
pub mod boxed;
pub mod collections;
pub mod ffi;
pub mod fmt;
pub mod prelude;
pub mod rc;
mod raw_vec;
pub mod slice;
pub mod str;
pub mod string;
pub mod sync;
pub mod task;
pub mod vec;

pub use crate::boxed::Box;
pub use crate::string::String;
pub use crate::vec::Vec;
