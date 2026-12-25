//! Backtraces of the running thread, which this library cannot capture yet.

use core::fmt;

/// The backtrace of a thread, or why there is none.
#[must_use]
pub struct Backtrace {
    status: BacktraceStatus,
}

/// Whether a backtrace was captured.
#[derive(Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum BacktraceStatus {
    /// Capturing is not possible here.
    Unsupported,
    /// The environment does not ask for backtraces.
    Disabled,
    /// The backtrace is there.
    Captured,
}

impl Backtrace {
    /// Captures a backtrace if `RUST_LIB_BACKTRACE` or `RUST_BACKTRACE` asks for it.
    pub fn capture() -> Backtrace {
        let wanted = match crate::env::var_os("RUST_LIB_BACKTRACE") {
            Some(value) => value != "0",
            None => crate::env::var_os("RUST_BACKTRACE").is_some_and(|value| value != "0"),
        };
        if wanted { Backtrace::force_capture() } else { Backtrace::disabled() }
    }

    /// Captures a backtrace whatever the environment says.
    pub fn force_capture() -> Backtrace {
        Backtrace { status: BacktraceStatus::Unsupported }
    }

    /// A backtrace that was not captured.
    pub const fn disabled() -> Backtrace {
        Backtrace { status: BacktraceStatus::Disabled }
    }

    /// Whether the backtrace was captured.
    #[must_use]
    pub fn status(&self) -> BacktraceStatus {
        match self.status {
            BacktraceStatus::Disabled => BacktraceStatus::Disabled,
            _ => BacktraceStatus::Unsupported,
        }
    }
}

impl fmt::Debug for Backtrace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.status {
            BacktraceStatus::Disabled => "<disabled>",
            _ => "<unsupported>",
        })
    }
}

impl fmt::Display for Backtrace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.status {
            BacktraceStatus::Disabled => "disabled backtrace",
            _ => "unsupported backtrace",
        })
    }
}
