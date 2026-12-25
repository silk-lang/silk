//! The calls that led to a point of the program. Stack frames are not walked yet, so that a trace
//! that is asked for is `Unsupported`.

use core::fmt;

use crate::env;

pub struct Backtrace {
    status: BacktraceStatus,
}

#[non_exhaustive]
#[derive(Debug, PartialEq, Eq)]
pub enum BacktraceStatus {
    Unsupported,
    Disabled,
    Captured,
}

impl Backtrace {
    /// Captures a trace if `RUST_LIB_BACKTRACE`, or else `RUST_BACKTRACE`, asks for it.
    pub fn capture() -> Backtrace {
        let wanted = match env::var_os("RUST_LIB_BACKTRACE") {
            Some(s) => s != "0",
            None => match env::var_os("RUST_BACKTRACE") {
                Some(s) => s != "0",
                None => false,
            },
        };
        if wanted {
            Backtrace::force_capture()
        } else {
            Backtrace::disabled()
        }
    }

    pub fn force_capture() -> Backtrace {
        Backtrace {
            status: BacktraceStatus::Unsupported,
        }
    }

    pub const fn disabled() -> Backtrace {
        Backtrace {
            status: BacktraceStatus::Disabled,
        }
    }

    pub fn status(&self) -> BacktraceStatus {
        match self.status {
            BacktraceStatus::Unsupported => BacktraceStatus::Unsupported,
            BacktraceStatus::Disabled => BacktraceStatus::Disabled,
            BacktraceStatus::Captured => BacktraceStatus::Captured,
        }
    }
}

impl fmt::Debug for Backtrace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.status {
            BacktraceStatus::Unsupported => "<unsupported>",
            BacktraceStatus::Disabled => "<disabled>",
            BacktraceStatus::Captured => "Backtrace []",
        })
    }
}

impl fmt::Display for Backtrace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self.status {
            BacktraceStatus::Unsupported => "unsupported backtrace",
            BacktraceStatus::Disabled => "disabled backtrace",
            BacktraceStatus::Captured => "",
        })
    }
}
