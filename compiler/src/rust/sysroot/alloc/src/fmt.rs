pub use core::fmt::*;

use crate::string::String;

/// Formats `Arguments` into a newly allocated `String`.
#[inline]
pub fn format(args: Arguments<'_>) -> String {
    if let Some(s) = args.as_str() {
        return String::from(s);
    }
    let mut output = String::new();
    core::fmt::write(&mut output, args)
        .expect("a formatting trait implementation returned an error when the underlying stream did not");
    output
}

#[macro_export]
macro_rules! format {
    ($($arg:tt)*) => {
        $crate::fmt::format(core::format_args!($($arg)*))
    };
}
