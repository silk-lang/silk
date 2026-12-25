use crate::ffi::c_int;
use crate::io;
use crate::ffi::OsStr;
use crate::process::{Command, ExitStatus};

pub trait CommandExt {
    fn uid(&mut self, id: u32) -> &mut Command;
    fn gid(&mut self, id: u32) -> &mut Command;
    unsafe fn pre_exec<F>(&mut self, f: F) -> &mut Command
    where
        F: FnMut() -> io::Result<()> + Send + Sync + 'static;
    fn exec(&mut self) -> io::Error;
    /// Sets the first argument, which is the name of the program otherwise.
    fn arg0<S>(&mut self, arg: S) -> &mut Command
    where
        S: AsRef<OsStr>;
    /// Sets the process group, or makes a new one with 0.
    fn process_group(&mut self, pgroup: i32) -> &mut Command;
}

impl CommandExt for Command {
    #[inline]
    fn uid(&mut self, id: u32) -> &mut Command {
        self.set_uid(id)
    }

    #[inline]
    fn gid(&mut self, id: u32) -> &mut Command {
        self.set_gid(id)
    }

    #[inline]
    unsafe fn pre_exec<F>(&mut self, f: F) -> &mut Command
    where
        F: FnMut() -> io::Result<()> + Send + Sync + 'static,
    {
        unsafe { self.add_pre_exec(f) }
    }

    #[inline]
    fn exec(&mut self) -> io::Error {
        self.exec_replace()
    }

    fn arg0<S>(&mut self, arg: S) -> &mut Command
    where
        S: AsRef<OsStr>,
    {
        self.set_arg0(arg.as_ref())
    }

    #[inline]
    fn process_group(&mut self, pgroup: i32) -> &mut Command {
        self.set_pgroup(pgroup)
    }
}

/// The process that started this one.
#[must_use]
pub fn parent_id() -> u32 {
    unsafe { crate::sys::unix::getppid() as u32 }
}

pub trait ExitStatusExt {
    fn from_raw(raw: c_int) -> Self;
    fn signal(&self) -> Option<i32>;
    fn core_dumped(&self) -> bool;
    fn stopped_signal(&self) -> Option<i32>;
    fn continued(&self) -> bool;
    fn into_raw(self) -> c_int;
}

impl ExitStatusExt for ExitStatus {
    #[inline]
    fn from_raw(raw: c_int) -> Self {
        ExitStatus::from_raw(raw)
    }

    #[inline]
    fn signal(&self) -> Option<i32> {
        ExitStatus::signal(self)
    }

    #[inline]
    fn core_dumped(&self) -> bool {
        ExitStatus::core_dumped(self)
    }

    #[inline]
    fn stopped_signal(&self) -> Option<i32> {
        ExitStatus::stopped_signal(self)
    }

    #[inline]
    fn continued(&self) -> bool {
        ExitStatus::continued(self)
    }

    #[inline]
    fn into_raw(self) -> c_int {
        ExitStatus::into_raw(self)
    }
}
