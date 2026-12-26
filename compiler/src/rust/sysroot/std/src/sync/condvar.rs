use core::fmt;
use core::sync::atomic::{AtomicU32, Ordering};
use core::time::Duration;

use crate::sync::{LockResult, MutexGuard, PoisonError};
use crate::sys::unix::{self, futex_wait, futex_wake_all, futex_wake_one, Timespec};
use crate::time::Instant;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct WaitTimeoutResult(bool);

impl WaitTimeoutResult {
    #[inline]
    pub fn timed_out(&self) -> bool {
        self.0
    }
}

pub struct Condvar {
    #[cfg(target_os = "linux")]
    seq: AtomicU32,
    #[cfg(not(target_os = "linux"))]
    inner: MutexCompatCondvar,
}

#[cfg(not(target_os = "linux"))]
struct MutexCompatCondvar {
    seq: AtomicU32,
}

impl Condvar {
    #[inline]
    pub const fn new() -> Condvar {
        Condvar {
            #[cfg(target_os = "linux")]
            seq: AtomicU32::new(0),
            #[cfg(not(target_os = "linux"))]
            inner: MutexCompatCondvar {
                seq: AtomicU32::new(0),
            },
        }
    }

    pub fn notify_one(&self) {
        #[cfg(target_os = "linux")]
        {
            self.seq.fetch_add(1, Ordering::Relaxed);
            unsafe {
                let _ = futex_wake_one(&self.seq);
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            self.inner.seq.fetch_add(1, Ordering::Release);
        }
    }

    pub fn notify_all(&self) {
        #[cfg(target_os = "linux")]
        {
            self.seq.fetch_add(1, Ordering::Relaxed);
            unsafe {
                let _ = futex_wake_all(&self.seq);
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            self.inner.seq.fetch_add(1, Ordering::Release);
        }
    }

    pub fn wait<'a, T>(&self, guard: MutexGuard<'a, T>) -> LockResult<MutexGuard<'a, T>> {
        let seq = {
            #[cfg(target_os = "linux")]
            {
                self.seq.load(Ordering::Relaxed)
            }
            #[cfg(not(target_os = "linux"))]
            {
                self.inner.seq.load(Ordering::Acquire)
            }
        };
        let lock = unsafe { guard.unlock_raw() };
        #[cfg(target_os = "linux")]
        {
            loop {
                let rc = unsafe { futex_wait(&self.seq, seq, None) };
                if rc == -unix::EINTR && self.seq.load(Ordering::Relaxed) == seq {
                    continue;
                }
                break;
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            while self.inner.seq.load(Ordering::Acquire) == seq {
                crate::thread::yield_now();
            }
        }
        lock.lock()
    }

    pub fn wait_while<'a, T, F>(
        &self,
        mut guard: MutexGuard<'a, T>,
        mut condition: F,
    ) -> LockResult<MutexGuard<'a, T>>
    where
        F: FnMut(&mut T) -> bool,
    {
        while condition(&mut *guard) {
            guard = self.wait(guard)?;
        }
        Ok(guard)
    }

    pub fn wait_timeout<'a, T>(
        &self,
        guard: MutexGuard<'a, T>,
        dur: Duration,
    ) -> LockResult<(MutexGuard<'a, T>, WaitTimeoutResult)> {
        let seq = {
            #[cfg(target_os = "linux")]
            {
                self.seq.load(Ordering::Relaxed)
            }
            #[cfg(not(target_os = "linux"))]
            {
                self.inner.seq.load(Ordering::Acquire)
            }
        };
        let lock = unsafe { guard.unlock_raw() };
        let timed_out;
        #[cfg(target_os = "linux")]
        {
            if dur.is_zero() {
                timed_out = true;
            } else {
                let deadline = Instant::now().checked_add(dur);
                loop {
                    let rem = match deadline {
                        Some(d) => d.saturating_duration_since(Instant::now()),
                        None => dur,
                    };
                    if rem.is_zero() {
                        timed_out = self.seq.load(Ordering::Relaxed) == seq;
                        break;
                    }
                    let ts = Timespec {
                        tv_sec: i64::try_from(rem.as_secs()).unwrap_or(i64::MAX / 2),
                        tv_nsec: rem.subsec_nanos() as i64,
                    };
                    let rc = unsafe { futex_wait(&self.seq, seq, Some(&ts)) };
                    if rc == -unix::ETIMEDOUT {
                        timed_out = true;
                        break;
                    }
                    if rc == -unix::EINTR && self.seq.load(Ordering::Relaxed) == seq {
                        continue;
                    }
                    timed_out = false;
                    break;
                }
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            let deadline = Instant::now().checked_add(dur);
            loop {
                if self.inner.seq.load(Ordering::Acquire) != seq {
                    timed_out = false;
                    break;
                }
                if let Some(d) = deadline {
                    if Instant::now() >= d {
                        timed_out = true;
                        break;
                    }
                }
                crate::thread::yield_now();
            }
        }
        match lock.lock() {
            Ok(g) => Ok((g, WaitTimeoutResult(timed_out))),
            Err(p) => Err(PoisonError::new((p.into_inner(), WaitTimeoutResult(timed_out)))),
        }
    }

    /// Like `wait_timeout` with milliseconds, and tells whether it was woken in time.
    #[deprecated(since = "1.6.0", note = "replaced by `std::sync::Condvar::wait_timeout`")]
    pub fn wait_timeout_ms<'a, T>(&self, guard: MutexGuard<'a, T>, ms: u32) -> LockResult<(MutexGuard<'a, T>, bool)> {
        match self.wait_timeout(guard, Duration::from_millis(ms as u64)) {
            Ok((guard, result)) => Ok((guard, !result.timed_out())),
            Err(e) => {
                let (guard, result) = e.into_inner();
                Err(PoisonError::new((guard, !result.timed_out())))
            }
        }
    }

    pub fn wait_timeout_while<'a, T, F>(
        &self,
        mut guard: MutexGuard<'a, T>,
        dur: Duration,
        mut condition: F,
    ) -> LockResult<(MutexGuard<'a, T>, WaitTimeoutResult)>
    where
        F: FnMut(&mut T) -> bool,
    {
        let start = Instant::now();
        loop {
            if !condition(&mut *guard) {
                return Ok((guard, WaitTimeoutResult(false)));
            }
            let elapsed = start.elapsed();
            let Some(rem) = dur.checked_sub(elapsed) else {
                return Ok((guard, WaitTimeoutResult(true)));
            };
            let (new_guard, res) = self.wait_timeout(guard, rem)?;
            guard = new_guard;
            if res.timed_out() {
                let timed_out = condition(&mut *guard);
                return Ok((guard, WaitTimeoutResult(timed_out)));
            }
        }
    }
}

impl Default for Condvar {
    #[inline]
    fn default() -> Condvar {
        Condvar::new()
    }
}

impl fmt::Debug for Condvar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Condvar").finish_non_exhaustive()
    }
}
