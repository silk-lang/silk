#![no_std]
#![cfg_attr(silk_rustc, allow(internal_features))]

#[cfg(silk_rustc)]
pub extern crate core;

extern crate alloc as alloc_crate;

#[allow(deprecated)]
pub use core::{
    any, array, ascii, cell, char, clone, cmp, convert, default, f32, f64, future,
    hint, i128, i16, i32, i64, i8, isize, iter, marker, mem, num, ops, option, primitive, ptr, result, u128,
    u16, u32, u64, u8, usize,
};

#[cfg(not(silk_rustc))]
pub use core::pin;

#[cfg(silk_rustc)]
pub mod pin {
    pub use core::pin::*;
}

#[cfg(silk_rustc)]
pub use core::intrinsics;

pub use alloc_crate::{boxed, rc, string, vec};

pub mod alloc;
pub mod arch;
pub mod backtrace;
pub mod borrow {
    pub use alloc_crate::borrow::*;
}
pub mod collections;
pub mod env;
pub mod error;
pub mod ffi;
pub mod fmt {
    pub use alloc_crate::fmt::*;
}
mod float_math;
pub mod fs;
pub mod hash {
    pub use core::hash::*;
    pub use crate::collections::hash_map::{DefaultHasher, RandomState};
}
pub mod io;
pub mod net {
    pub use core::net::{
        AddrParseError, IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6,
    };
}
pub mod os;
pub mod panic;
pub mod path;
pub mod prelude;
pub mod process;
pub mod rt;
pub mod slice {
    pub use alloc_crate::slice::*;
}
pub mod str {
    pub use alloc_crate::str::*;
}
pub mod sync;
pub mod sys;
pub mod task {
    pub use alloc_crate::task::*;
    pub use core::task::*;
}
pub mod test;
pub mod thread;
pub mod time;

pub use alloc_crate::format;

#[cfg(silk_rustc)]
pub use core::{assert_matches, debug_assert_matches, r#try};

#[cfg(not(silk_rustc))]
pub use core::{
    assert, assert_eq, assert_ne, column, compile_error, concat, debug_assert, debug_assert_eq,
    debug_assert_ne, file, format_args, include, include_bytes, include_str, line, matches,
    module_path, option_env, stringify, todo, unimplemented, unreachable, write, writeln,
};

#[cfg(not(silk_rustc))]
#[macro_export]
macro_rules! panic {
    ($($arg:tt)*) => {
        ::core::panic!($($arg)*)
    };
}

#[cfg(not(silk_rustc))]
#[macro_export]
macro_rules! env {
    ($($arg:tt)*) => {
        ::core::env!($($arg)*)
    };
}

#[macro_export]
macro_rules! print {
    ($($arg:tt)*) => {
        { $crate::io::_print($crate::format_args!($($arg)*)); }
    };
}

#[macro_export]
macro_rules! println {
    () => {
        $crate::print!("\n")
    };
    ($($arg:tt)*) => {
        { $crate::io::_print($crate::format_args!("{}\n", $crate::format_args!($($arg)*))); }
    };
}

#[macro_export]
macro_rules! eprint {
    ($($arg:tt)*) => {
        { $crate::io::_eprint($crate::format_args!($($arg)*)); }
    };
}

#[macro_export]
macro_rules! eprintln {
    () => {
        $crate::eprint!("\n")
    };
    ($($arg:tt)*) => {
        { $crate::io::_eprint($crate::format_args!("{}\n", $crate::format_args!($($arg)*))); }
    };
}

#[macro_export]
macro_rules! dbg {
    () => {
        $crate::eprintln!("[{}:{}]", $crate::file!(), $crate::line!())
    };
    ($val:expr $(,)?) => {
        match $val {
            tmp => {
                $crate::eprintln!(
                    "[{}:{}] {} = {:#?}",
                    $crate::file!(),
                    $crate::line!(),
                    $crate::stringify!($val),
                    &tmp
                );
                tmp
            }
        }
    };
    ($($val:expr),+ $(,)?) => {
        ($($crate::dbg!($val)),+,)
    };
}

#[macro_export]
macro_rules! thread_local {
    () => {};
    ($(#[$attr:meta])* $vis:vis static $name:ident: $t:ty = const { $init:expr }; $($rest:tt)*) => {
        $(#[$attr])*
        #[cfg_attr(silk_rustc, thread_local)]
        $vis static $name: $crate::thread::LocalKey<$t> = $crate::thread::LocalKey::new(|| $init);
        $crate::thread_local!($($rest)*);
    };
    ($(#[$attr:meta])* $vis:vis static $name:ident: $t:ty = $init:expr; $($rest:tt)*) => {
        $(#[$attr])*
        #[cfg_attr(silk_rustc, thread_local)]
        $vis static $name: $crate::thread::LocalKey<$t> = $crate::thread::LocalKey::new(|| $init);
        $crate::thread_local!($($rest)*);
    };
    ($(#[$attr:meta])* $vis:vis static $name:ident: $t:ty = const { $init:expr }) => {
        $crate::thread_local!($(#[$attr])* $vis static $name: $t = const { $init };);
    };
    ($(#[$attr:meta])* $vis:vis static $name:ident: $t:ty = $init:expr) => {
        $crate::thread_local!($(#[$attr])* $vis static $name: $t = $init;);
    };
}
