pub use core::time::{Duration, TryFromFloatSecsError};

use core::fmt;
use core::num::niche_types::Nanoseconds;
use core::ops::{Add, AddAssign, Sub, SubAssign};

use crate::sys::unix::{clock_gettime, Timespec, CLOCK_MONOTONIC, CLOCK_REALTIME};

const NANOS_PER_SEC: u64 = 1_000_000_000;

#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct NanoTime {
    secs: i64,
    nanos: Nanoseconds,
}

impl NanoTime {
    #[inline]
    fn from_timespec(ts: Timespec) -> Self {
        let mut secs = ts.tv_sec;
        let mut nsec = ts.tv_nsec;
        if nsec >= NANOS_PER_SEC as i64 || nsec < 0 {
            secs += nsec.div_euclid(NANOS_PER_SEC as i64);
            nsec = nsec.rem_euclid(NANOS_PER_SEC as i64);
        }
        Self {
            secs,
            nanos: Nanoseconds(nsec as u32),
        }
    }

    fn checked_add_duration(&self, rhs: Duration) -> Option<Self> {
        let add_secs = i64::try_from(rhs.as_secs()).ok()?;
        let mut secs = self.secs.checked_add(add_secs)?;
        let mut nanos = self.nanos.0 + rhs.subsec_nanos();
        if nanos >= NANOS_PER_SEC as u32 {
            nanos -= NANOS_PER_SEC as u32;
            secs = secs.checked_add(1)?;
        }
        Some(Self { secs, nanos: Nanoseconds(nanos) })
    }

    fn checked_sub_duration(&self, rhs: Duration) -> Option<Self> {
        let sub_secs = i64::try_from(rhs.as_secs()).ok()?;
        let mut secs = self.secs.checked_sub(sub_secs)?;
        let sub_nanos = rhs.subsec_nanos();
        let nanos = if self.nanos.0 >= sub_nanos {
            self.nanos.0 - sub_nanos
        } else {
            secs = secs.checked_sub(1)?;
            self.nanos.0 + NANOS_PER_SEC as u32 - sub_nanos
        };
        Some(Self { secs, nanos: Nanoseconds(nanos) })
    }

    fn sub_nano_time(&self, earlier: &Self) -> Result<Duration, Duration> {
        if *self >= *earlier {
            let mut secs = (self.secs as i128 - earlier.secs as i128) as u64;
            let nanos = if self.nanos.0 >= earlier.nanos.0 {
                self.nanos.0 - earlier.nanos.0
            } else {
                secs -= 1;
                self.nanos.0 + NANOS_PER_SEC as u32 - earlier.nanos.0
            };
            Ok(Duration::new(secs, nanos))
        } else {
            let mut secs = (earlier.secs as i128 - self.secs as i128) as u64;
            let nanos = if earlier.nanos.0 >= self.nanos.0 {
                earlier.nanos.0 - self.nanos.0
            } else {
                secs -= 1;
                earlier.nanos.0 + NANOS_PER_SEC as u32 - self.nanos.0
            };
            Err(Duration::new(secs, nanos))
        }
    }
}

#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Instant(NanoTime);

impl Instant {
    #[must_use]
    pub fn now() -> Instant {
        let mut ts = Timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        let rc = unsafe { clock_gettime(CLOCK_MONOTONIC, &mut ts) };
        if rc != 0 {
            panic!("clock_gettime(CLOCK_MONOTONIC) failed");
        }
        Instant(NanoTime::from_timespec(ts))
    }

    #[inline]
    pub fn duration_since(&self, earlier: Instant) -> Duration {
        self.checked_duration_since(earlier).unwrap_or_default()
    }

    #[inline]
    pub fn checked_duration_since(&self, earlier: Instant) -> Option<Duration> {
        self.0.sub_nano_time(&earlier.0).ok()
    }

    #[inline]
    pub fn saturating_duration_since(&self, earlier: Instant) -> Duration {
        self.checked_duration_since(earlier).unwrap_or_default()
    }

    #[inline]
    pub fn elapsed(&self) -> Duration {
        Instant::now() - *self
    }

    #[inline]
    pub fn checked_add(&self, duration: Duration) -> Option<Instant> {
        self.0.checked_add_duration(duration).map(Instant)
    }

    #[inline]
    pub fn checked_sub(&self, duration: Duration) -> Option<Instant> {
        self.0.checked_sub_duration(duration).map(Instant)
    }
}

impl Add<Duration> for Instant {
    type Output = Instant;

    #[track_caller]
    fn add(self, other: Duration) -> Instant {
        self.checked_add(other)
            .expect("overflow when adding duration to instant")
    }
}

impl AddAssign<Duration> for Instant {
    fn add_assign(&mut self, other: Duration) {
        *self = *self + other;
    }
}

impl Sub<Duration> for Instant {
    type Output = Instant;

    #[track_caller]
    fn sub(self, other: Duration) -> Instant {
        self.checked_sub(other)
            .expect("overflow when subtracting duration from instant")
    }
}

impl SubAssign<Duration> for Instant {
    fn sub_assign(&mut self, other: Duration) {
        *self = *self - other;
    }
}

impl Sub<Instant> for Instant {
    type Output = Duration;

    fn sub(self, other: Instant) -> Duration {
        self.duration_since(other)
    }
}

impl fmt::Debug for Instant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Instant")
            .field("tv_sec", &self.0.secs)
            .field("tv_nsec", &self.0.nanos.0)
            .finish()
    }
}

#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SystemTime(NanoTime);

pub const UNIX_EPOCH: SystemTime = SystemTime(NanoTime { secs: 0, nanos: Nanoseconds(0) });

#[derive(Clone, Debug)]
pub struct SystemTimeError(Duration);

impl SystemTimeError {
    #[inline]
    pub fn duration(&self) -> Duration {
        self.0
    }
}

impl fmt::Display for SystemTimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "second time provided was later than self")
    }
}

impl core::error::Error for SystemTimeError {}

impl SystemTime {
    /// 1970-01-01 00:00:00 UTC.
    pub const UNIX_EPOCH: SystemTime = UNIX_EPOCH;

    #[must_use]
    pub fn now() -> SystemTime {
        let mut ts = Timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        let rc = unsafe { clock_gettime(CLOCK_REALTIME, &mut ts) };
        if rc != 0 {
            panic!("clock_gettime(CLOCK_REALTIME) failed");
        }
        SystemTime(NanoTime::from_timespec(ts))
    }

    #[inline]
    pub(crate) fn to_timespec(self) -> Timespec {
        Timespec { tv_sec: self.0.secs, tv_nsec: self.0.nanos.0 as i64 }
    }

    #[inline]
    pub(crate) fn from_unix_secs_nanos(secs: i64, nanos: i64) -> Self {
        SystemTime(NanoTime::from_timespec(Timespec {
            tv_sec: secs,
            tv_nsec: nanos,
        }))
    }

    #[inline]
    pub fn duration_since(&self, earlier: SystemTime) -> Result<Duration, SystemTimeError> {
        self.0.sub_nano_time(&earlier.0).map_err(SystemTimeError)
    }

    #[inline]
    pub fn elapsed(&self) -> Result<Duration, SystemTimeError> {
        SystemTime::now().duration_since(*self)
    }

    #[inline]
    pub fn checked_add(&self, duration: Duration) -> Option<SystemTime> {
        self.0.checked_add_duration(duration).map(SystemTime)
    }

    #[inline]
    pub fn checked_sub(&self, duration: Duration) -> Option<SystemTime> {
        self.0.checked_sub_duration(duration).map(SystemTime)
    }
}

impl Add<Duration> for SystemTime {
    type Output = SystemTime;

    #[track_caller]
    fn add(self, dur: Duration) -> SystemTime {
        self.checked_add(dur)
            .expect("overflow when adding duration to `SystemTime`")
    }
}

impl AddAssign<Duration> for SystemTime {
    fn add_assign(&mut self, other: Duration) {
        *self = *self + other;
    }
}

impl Sub<Duration> for SystemTime {
    type Output = SystemTime;

    #[track_caller]
    fn sub(self, dur: Duration) -> SystemTime {
        self.checked_sub(dur)
            .expect("overflow when subtracting duration from `SystemTime`")
    }
}

impl SubAssign<Duration> for SystemTime {
    fn sub_assign(&mut self, other: Duration) {
        *self = *self - other;
    }
}

impl fmt::Debug for SystemTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SystemTime")
            .field("tv_sec", &self.0.secs)
            .field("tv_nsec", &self.0.nanos.0)
            .finish()
    }
}
