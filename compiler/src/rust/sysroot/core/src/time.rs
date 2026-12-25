//! Temporal quantification (`Duration`, `TryFromFloatSecsError`).

use crate::clone::Clone;
use crate::cmp::{Eq, Ord, Ordering, PartialEq, PartialOrd};
use crate::default::Default;
use crate::fmt;
use crate::hash::{Hash, Hasher};
use crate::iter::{Iterator, Sum};
use crate::marker::Copy;
use crate::num::niche_types::Nanoseconds;
use crate::ops::{Add, AddAssign, Div, DivAssign, Mul, MulAssign, Sub, SubAssign};
use crate::option::Option::{self, None, Some};
use crate::result::Result::{self, Err, Ok};

const NANOS_PER_SEC: u32 = 1_000_000_000;
const NANOS_PER_MILLI: u32 = 1_000_000;
const NANOS_PER_MICRO: u32 = 1_000;
const MILLIS_PER_SEC: u64 = 1_000;
const MICROS_PER_SEC: u64 = 1_000_000;

/// A `Duration` type to represent a span of time, typically used for system timeouts.
#[derive(Clone, Copy)]
pub struct Duration {
    secs: u64,
    nanos: Nanoseconds,
}

/// Error returned from `Duration::try_from_secs_f32` and `Duration::try_from_secs_f64`.
pub struct TryFromFloatSecsError {
    kind: FloatSecsErrorKind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FloatSecsErrorKind {
    Negative,
    OverflowOrNan,
}

impl Clone for TryFromFloatSecsError {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}
impl Copy for TryFromFloatSecsError {}
impl PartialEq for TryFromFloatSecsError {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
    }
}
impl Eq for TryFromFloatSecsError {}
impl fmt::Debug for FloatSecsErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            FloatSecsErrorKind::Negative => "Negative",
            FloatSecsErrorKind::OverflowOrNan => "OverflowOrNan",
        })
    }
}
impl fmt::Debug for TryFromFloatSecsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TryFromFloatSecsError")
            .field("kind", &self.kind)
            .finish()
    }
}
impl fmt::Display for TryFromFloatSecsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            FloatSecsErrorKind::Negative => {
                f.write_str("cannot convert float seconds to Duration: value is negative")
            }
            FloatSecsErrorKind::OverflowOrNan => f.write_str(
                "cannot convert float seconds to Duration: value is either too big or NaN",
            ),
        }
    }
}
impl crate::error::Error for TryFromFloatSecsError {}

impl Duration {
    pub const ZERO: Duration = Duration { secs: 0, nanos: Nanoseconds(0) };
    pub const MAX: Duration = Duration {
        secs: u64::MAX,
        nanos: Nanoseconds(NANOS_PER_SEC - 1),
    };
    pub const SECOND: Duration = Duration::from_secs(1);
    pub const MILLISECOND: Duration = Duration::from_millis(1);
    pub const MICROSECOND: Duration = Duration::from_micros(1);
    pub const NANOSECOND: Duration = Duration::from_nanos(1);

    #[inline]
    pub const fn new(secs: u64, nanos: u32) -> Duration {
        if nanos < NANOS_PER_SEC {
            Duration { secs, nanos: Nanoseconds(nanos) }
        } else {
            let extra_secs = (nanos / NANOS_PER_SEC) as u64;
            let rem_nanos = nanos % NANOS_PER_SEC;
            if secs > u64::MAX - extra_secs {
                crate::panicking::panic("overflow in Duration::new");
            }
            Duration {
                secs: secs + extra_secs,
                nanos: Nanoseconds(rem_nanos),
            }
        }
    }

    #[inline]
    pub const fn from_secs(secs: u64) -> Duration {
        Duration { secs, nanos: Nanoseconds(0) }
    }

    #[inline]
    pub const fn from_millis(millis: u64) -> Duration {
        Duration {
            secs: millis / MILLIS_PER_SEC,
            nanos: Nanoseconds(((millis % MILLIS_PER_SEC) as u32) * NANOS_PER_MILLI),
        }
    }

    #[inline]
    pub const fn from_micros(micros: u64) -> Duration {
        Duration {
            secs: micros / MICROS_PER_SEC,
            nanos: Nanoseconds(((micros % MICROS_PER_SEC) as u32) * NANOS_PER_MICRO),
        }
    }

    #[inline]
    pub const fn from_nanos(nanos: u64) -> Duration {
        Duration {
            secs: nanos / (NANOS_PER_SEC as u64),
            nanos: Nanoseconds((nanos % (NANOS_PER_SEC as u64)) as u32),
        }
    }

    #[inline]
    pub const fn is_zero(&self) -> bool {
        self.secs == 0 && self.nanos.0 == 0
    }

    #[inline]
    pub const fn as_secs(&self) -> u64 {
        self.secs
    }

    #[inline]
    pub const fn subsec_millis(&self) -> u32 {
        self.nanos.0 / NANOS_PER_MILLI
    }

    #[inline]
    pub const fn subsec_micros(&self) -> u32 {
        self.nanos.0 / NANOS_PER_MICRO
    }

    #[inline]
    pub const fn subsec_nanos(&self) -> u32 {
        self.nanos.0
    }

    #[inline]
    pub const fn as_millis(&self) -> u128 {
        (self.secs as u128) * (MILLIS_PER_SEC as u128) + ((self.nanos.0 / NANOS_PER_MILLI) as u128)
    }

    #[inline]
    pub const fn as_micros(&self) -> u128 {
        (self.secs as u128) * (MICROS_PER_SEC as u128) + ((self.nanos.0 / NANOS_PER_MICRO) as u128)
    }

    #[inline]
    pub const fn as_nanos(&self) -> u128 {
        (self.secs as u128) * (NANOS_PER_SEC as u128) + (self.nanos.0 as u128)
    }

    #[inline]
    pub const fn checked_add(self, rhs: Duration) -> Option<Duration> {
        if self.secs > u64::MAX - rhs.secs {
            return None;
        }
        let mut secs = self.secs + rhs.secs;
        let mut nanos = self.nanos.0 + rhs.nanos.0;
        if nanos >= NANOS_PER_SEC {
            nanos -= NANOS_PER_SEC;
            if secs == u64::MAX {
                return None;
            }
            secs += 1;
        }
        Some(Duration { secs, nanos: Nanoseconds(nanos) })
    }

    #[inline]
    pub const fn saturating_add(self, rhs: Duration) -> Duration {
        match self.checked_add(rhs) {
            Some(d) => d,
            None => Duration::MAX,
        }
    }

    #[inline]
    pub const fn checked_sub(self, rhs: Duration) -> Option<Duration> {
        if self.secs < rhs.secs {
            return None;
        }
        let mut secs = self.secs - rhs.secs;
        let nanos = if self.nanos.0 >= rhs.nanos.0 {
            self.nanos.0 - rhs.nanos.0
        } else {
            if secs == 0 {
                return None;
            }
            secs -= 1;
            self.nanos.0 + NANOS_PER_SEC - rhs.nanos.0
        };
        Some(Duration { secs, nanos: Nanoseconds(nanos) })
    }

    #[inline]
    pub const fn saturating_sub(self, rhs: Duration) -> Duration {
        match self.checked_sub(rhs) {
            Some(d) => d,
            None => Duration::ZERO,
        }
    }

    #[inline]
    pub const fn checked_mul(self, rhs: u32) -> Option<Duration> {
        let total_nanos = (self.nanos.0 as u64) * (rhs as u64);
        let extra_secs = total_nanos / (NANOS_PER_SEC as u64);
        let nanos = (total_nanos % (NANOS_PER_SEC as u64)) as u32;
        if rhs != 0 && self.secs > u64::MAX / (rhs as u64) {
            return None;
        }
        let mul_secs = self.secs * (rhs as u64);
        if mul_secs > u64::MAX - extra_secs {
            return None;
        }
        Some(Duration {
            secs: mul_secs + extra_secs,
            nanos: Nanoseconds(nanos),
        })
    }

    #[inline]
    pub const fn saturating_mul(self, rhs: u32) -> Duration {
        match self.checked_mul(rhs) {
            Some(d) => d,
            None => Duration::MAX,
        }
    }

    #[inline]
    pub const fn checked_div(self, rhs: u32) -> Option<Duration> {
        if rhs == 0 {
            return None;
        }
        let r64 = rhs as u64;
        let secs = self.secs / r64;
        let extra_secs = self.secs % r64;
        let extra_nanos = (extra_secs * (NANOS_PER_SEC as u64)) + (self.nanos.0 as u64);
        let nanos = (extra_nanos / r64) as u32;
        Some(Duration { secs, nanos: Nanoseconds(nanos) })
    }

    #[inline]
    pub const fn as_secs_f64(&self) -> f64 {
        (self.secs as f64) + (self.nanos.0 as f64) / (NANOS_PER_SEC as f64)
    }

    #[inline]
    pub const fn as_secs_f32(&self) -> f32 {
        (self.secs as f32) + (self.nanos.0 as f32) / (NANOS_PER_SEC as f32)
    }

    #[inline]
    pub fn try_from_secs_f64(secs: f64) -> Result<Duration, TryFromFloatSecsError> {
        if secs.is_nan() {
            return Err(TryFromFloatSecsError {
                kind: FloatSecsErrorKind::OverflowOrNan,
            });
        }
        if secs < 0.0 {
            return Err(TryFromFloatSecsError {
                kind: FloatSecsErrorKind::Negative,
            });
        }
        if secs >= 18_446_744_073_709_551_616.0 {
            return Err(TryFromFloatSecsError {
                kind: FloatSecsErrorKind::OverflowOrNan,
            });
        }
        let whole_secs = secs as u64;
        let frac = secs - (whole_secs as f64);
        let nanos = (frac * 1_000_000_000.0 + 0.5) as u32;
        if nanos >= NANOS_PER_SEC {
            if whole_secs == u64::MAX {
                return Err(TryFromFloatSecsError {
                    kind: FloatSecsErrorKind::OverflowOrNan,
                });
            }
            Ok(Duration {
                secs: whole_secs + 1,
                nanos: Nanoseconds(nanos - NANOS_PER_SEC),
            })
        } else {
            Ok(Duration {
                secs: whole_secs,
                nanos: Nanoseconds(nanos),
            })
        }
    }

    #[inline]
    pub fn try_from_secs_f32(secs: f32) -> Result<Duration, TryFromFloatSecsError> {
        Self::try_from_secs_f64(secs as f64)
    }

    #[inline]
    pub fn from_secs_f64(secs: f64) -> Duration {
        match Self::try_from_secs_f64(secs) {
            Ok(d) => d,
            Err(e) => crate::panicking::panic_display(&e),
        }
    }

    #[inline]
    pub fn from_secs_f32(secs: f32) -> Duration {
        Self::from_secs_f64(secs as f64)
    }
}

impl Default for Duration {
    #[inline]
    fn default() -> Self {
        Duration::ZERO
    }
}

impl PartialEq for Duration {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.secs == other.secs && self.nanos.0 == other.nanos.0
    }
}

impl Eq for Duration {}

impl PartialOrd for Duration {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> crate::cmp::CmpOption<Ordering> {
        crate::cmp::to_cmp_opt(Some(self.cmp(other)))
    }
}

impl Ord for Duration {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        if self.secs < other.secs {
            Ordering::Less
        } else if self.secs > other.secs {
            Ordering::Greater
        } else if self.nanos.0 < other.nanos.0 {
            Ordering::Less
        } else if self.nanos.0 > other.nanos.0 {
            Ordering::Greater
        } else {
            Ordering::Equal
        }
    }
}

impl Hash for Duration {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.secs.hash(state);
        self.nanos.0.hash(state);
    }
}

impl Add for Duration {
    type Output = Duration;
    #[inline]
    fn add(self, rhs: Duration) -> Duration {
        match self.checked_add(rhs) {
            Some(d) => d,
            None => crate::panicking::panic("overflow when adding durations"),
        }
    }
}

impl AddAssign for Duration {
    #[inline]
    fn add_assign(&mut self, rhs: Duration) {
        *self = *self + rhs;
    }
}

impl Sub for Duration {
    type Output = Duration;
    #[inline]
    fn sub(self, rhs: Duration) -> Duration {
        match self.checked_sub(rhs) {
            Some(d) => d,
            None => crate::panicking::panic("overflow when subtracting durations"),
        }
    }
}

impl SubAssign for Duration {
    #[inline]
    fn sub_assign(&mut self, rhs: Duration) {
        *self = *self - rhs;
    }
}

impl Mul<u32> for Duration {
    type Output = Duration;
    #[inline]
    fn mul(self, rhs: u32) -> Duration {
        match self.checked_mul(rhs) {
            Some(d) => d,
            None => crate::panicking::panic("overflow when multiplying duration by scalar"),
        }
    }
}

impl Mul<Duration> for u32 {
    type Output = Duration;
    #[inline]
    fn mul(self, rhs: Duration) -> Duration {
        rhs * self
    }
}

impl MulAssign<u32> for Duration {
    #[inline]
    fn mul_assign(&mut self, rhs: u32) {
        *self = *self * rhs;
    }
}

impl Div<u32> for Duration {
    type Output = Duration;
    #[inline]
    fn div(self, rhs: u32) -> Duration {
        match self.checked_div(rhs) {
            Some(d) => d,
            None => crate::panicking::panic("divide by zero error when dividing duration by scalar"),
        }
    }
}

impl DivAssign<u32> for Duration {
    #[inline]
    fn div_assign(&mut self, rhs: u32) {
        *self = *self / rhs;
    }
}

impl Sum for Duration {
    fn sum<I: Iterator<Item = Duration>>(iter: I) -> Duration {
        iter.fold(Duration::ZERO, |a, b| a + b)
    }
}

impl<'a> Sum<&'a Duration> for Duration {
    fn sum<I: Iterator<Item = &'a Duration>>(iter: I) -> Duration {
        iter.fold(Duration::ZERO, |a, &b| a + b)
    }
}

impl fmt::Debug for Duration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.secs == 0 && self.nanos.0 == 0 {
            return f.write_str("0ns");
        }
        if self.secs > 0 {
            try_res!(fmt::Display::fmt(&self.secs, f));
            if self.nanos.0 > 0 {
                try_res!(f.write_str("."));
                let mut buf = [b'0'; 9];
                let mut n = self.nanos.0;
                let mut idx = 9;
                while idx > 0 {
                    idx -= 1;
                    buf[idx] = b'0' + (n % 10) as u8;
                    n /= 10;
                }
                let mut end = 9;
                while end > 0 && buf[end - 1] == b'0' {
                    end -= 1;
                }
                let s = unsafe { crate::str::from_utf8_unchecked(&buf[..end]) };
                try_res!(f.write_str(s));
            }
            f.write_str("s")
        } else if self.nanos.0 >= NANOS_PER_MILLI {
            let ms = self.nanos.0 / NANOS_PER_MILLI;
            try_res!(fmt::Display::fmt(&ms, f));
            f.write_str("ms")
        } else if self.nanos.0 >= NANOS_PER_MICRO {
            let us = self.nanos.0 / NANOS_PER_MICRO;
            try_res!(fmt::Display::fmt(&us, f));
            f.write_str("µs")
        } else {
            try_res!(fmt::Display::fmt(&self.nanos.0, f));
            f.write_str("ns")
        }
    }
}
