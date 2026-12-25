//! Silk pure-Rust `core` sysroot library (`#![no_core]` under `silk_rustc`, `#![no_std]` under `rustc`).

#![cfg_attr(silk_rustc, no_core)]
#![cfg_attr(not(silk_rustc), no_std)]
#![allow(
    dead_code,
    unused_imports,
    unused_unsafe,
    unused_variables,
    unused_mut,
    non_camel_case_types,
    non_snake_case,
    non_upper_case_globals
)]

macro_rules! try_res {
    ($e:expr) => {
        match $e {
            crate::result::Result::Ok(v) => v,
            crate::result::Result::Err(e) => return crate::result::Result::Err(e),
        }
    };
}

pub mod alloc;
pub mod any;
pub mod arch;
pub mod array;
pub mod ascii;
pub mod borrow;
pub mod cell;
pub mod char;
mod char_tables;
pub mod clone;
pub mod cmp;
pub mod convert;
pub mod default;
pub mod error;
pub mod ffi;
pub mod fmt;
pub mod future;
pub mod hash;
pub mod hint;
pub mod intrinsics;
pub mod iter;
pub mod marker;
pub mod mem;
pub mod net;
pub mod num;
pub mod ops;
pub mod option;
pub mod panic;
pub mod panicking;
pub mod pin;
pub mod prelude;
pub mod prim;
pub mod ptr;
pub mod result;
pub mod slice;
pub mod str;
pub mod sync;
pub mod task;
pub mod time;

pub use prim::{
    bool, f32, f64, i128, i16, i32, i64, i8, isize, u128, u16, u32, u64, u8, usize,
};
