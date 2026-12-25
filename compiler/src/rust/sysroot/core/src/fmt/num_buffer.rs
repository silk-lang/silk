//! Decimal integers written to a buffer of the caller.

use crate::fmt;
use crate::marker::PhantomData;
use crate::mem::MaybeUninit;

/// The longest decimal integer, with its sign, has 40 characters.
const LONGEST: usize = 40;

/// What a `NumBuffer` can be for.
#[doc(hidden)]
pub trait NumBufferTrait {}

/// Room for the decimal digits and the sign of any `T`.
pub struct NumBuffer<T: NumBufferTrait> {
    buf: [MaybeUninit<u8>; LONGEST],
    phantom: PhantomData<T>,
}

impl<T: NumBufferTrait> NumBuffer<T> {
    pub const fn new() -> Self {
        NumBuffer { buf: [MaybeUninit::uninit(); LONGEST], phantom: PhantomData }
    }

    fn write(&mut self, mut magnitude: u128, is_negative: bool) -> &str {
        let mut at = LONGEST;
        loop {
            at -= 1;
            self.buf[at].write(b'0' + (magnitude % 10) as u8);
            magnitude /= 10;
            if magnitude == 0 {
                break;
            }
        }
        if is_negative {
            at -= 1;
            self.buf[at].write(b'-');
        }
        // Everything from `at` on has been written.
        unsafe { crate::str::from_utf8_unchecked(&*(&self.buf[at..] as *const [MaybeUninit<u8>] as *const [u8])) }
    }
}

impl<T: NumBufferTrait> fmt::Debug for NumBuffer<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NumBuffer").finish()
    }
}

macro_rules! format_into {
    ($($int:ident)*) => {$(
        impl NumBufferTrait for $int {}

        impl $int {
            /// Writes the decimal digits to `buf`.
            pub fn format_into(self, buf: &mut NumBuffer<Self>) -> &str {
                let is_negative = self < (0 as $int);
                let wide = self as u128;
                buf.write(if is_negative { wide.wrapping_neg() } else { wide }, is_negative)
            }
        }
    )*};
}

format_into! { i8 i16 i32 i64 i128 isize u8 u16 u32 u64 u128 usize }
