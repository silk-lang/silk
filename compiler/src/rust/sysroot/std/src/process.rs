use alloc_crate::boxed::Box;
use alloc_crate::collections::BTreeMap;
use alloc_crate::string::String;
use alloc_crate::vec::Vec;
use core::convert::Infallible;
use core::fmt;
use core::mem::ManuallyDrop;
use core::ptr;

use crate::ffi::{c_char, c_int, c_void, CStr, CString, OsStr, OsString};
use crate::io::{self, Error, ErrorKind, IoSlice, IoSliceMut, Read, Result, Write};
use crate::os::unix::io::{AsRawFd, FromRawFd, IntoRawFd, OwnedFd, RawFd};
use crate::path::Path;
use crate::sys::unix;

#[derive(Copy, Clone, Default, PartialEq)]
pub struct ExitCode(u8);

impl fmt::Debug for ExitCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        struct UnixExitStatus(u8);
        impl fmt::Debug for UnixExitStatus {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_tuple("unix_exit_status").field(&self.0).finish()
            }
        }
        f.debug_tuple("ExitCode").field(&UnixExitStatus(self.0)).finish()
    }
}

impl ExitCode {
    pub const SUCCESS: ExitCode = ExitCode(0);
    pub const FAILURE: ExitCode = ExitCode(1);

    #[inline]
    pub(crate) fn to_i32(self) -> i32 {
        self.0 as i32
    }

    #[inline]
    pub fn exit_process(&self) -> ! {
        exit(self.0 as i32)
    }
}

impl From<u8> for ExitCode {
    #[inline]
    fn from(code: u8) -> Self {
        Self(code)
    }
}

pub trait Termination {
    fn report(self) -> ExitCode;
}

impl Termination for () {
    #[inline]
    fn report(self) -> ExitCode {
        ExitCode::SUCCESS
    }
}

impl Termination for ExitCode {
    #[inline]
    fn report(self) -> ExitCode {
        self
    }
}

impl Termination for Infallible {
    fn report(self) -> ExitCode {
        match self {}
    }
}

impl<T: Termination, E: fmt::Debug> Termination for core::result::Result<T, E> {
    fn report(self) -> ExitCode {
        match self {
            Ok(val) => val.report(),
            Err(err) => {
                crate::eprintln!("Error: {:?}", err);
                ExitCode::FAILURE
            }
        }
    }
}

#[inline]
pub fn exit(code: i32) -> ! {
    crate::io::stdio::flush_at_exit();
    unsafe { unix::exit(code as c_int) }
}

#[inline]
pub fn abort() -> ! {
    unsafe { unix::abort() }
}

#[inline]
pub fn id() -> u32 {
    unsafe { unix::getpid() as u32 }
}

#[derive(Copy, Clone, PartialEq, Eq, Default)]
pub struct ExitStatus(c_int);

impl fmt::Debug for ExitStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        struct UnixWaitStatus(c_int);
        impl fmt::Debug for UnixWaitStatus {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_tuple("unix_wait_status").field(&self.0).finish()
            }
        }
        f.debug_tuple("ExitStatus").field(&UnixWaitStatus(self.0)).finish()
    }
}

/// The name of a signal, with a space before it, or nothing.
fn signal_name(signal: i32) -> &'static str {
    match signal {
        1 => " (SIGHUP)",
        2 => " (SIGINT)",
        3 => " (SIGQUIT)",
        4 => " (SIGILL)",
        5 => " (SIGTRAP)",
        6 => " (SIGABRT)",
        8 => " (SIGFPE)",
        9 => " (SIGKILL)",
        11 => " (SIGSEGV)",
        13 => " (SIGPIPE)",
        14 => " (SIGALRM)",
        15 => " (SIGTERM)",
        #[cfg(target_os = "linux")]
        7 => " (SIGBUS)",
        #[cfg(target_os = "linux")]
        10 => " (SIGUSR1)",
        #[cfg(target_os = "linux")]
        12 => " (SIGUSR2)",
        #[cfg(target_os = "linux")]
        17 => " (SIGCHLD)",
        #[cfg(target_os = "linux")]
        18 => " (SIGCONT)",
        #[cfg(target_os = "linux")]
        19 => " (SIGSTOP)",
        #[cfg(target_os = "linux")]
        20 => " (SIGTSTP)",
        #[cfg(target_os = "linux")]
        23 => " (SIGURG)",
        #[cfg(target_os = "macos")]
        7 => " (SIGEMT)",
        #[cfg(target_os = "macos")]
        10 => " (SIGBUS)",
        #[cfg(target_os = "macos")]
        12 => " (SIGSYS)",
        #[cfg(target_os = "macos")]
        16 => " (SIGURG)",
        #[cfg(target_os = "macos")]
        17 => " (SIGSTOP)",
        #[cfg(target_os = "macos")]
        18 => " (SIGTSTP)",
        #[cfg(target_os = "macos")]
        19 => " (SIGCONT)",
        #[cfg(target_os = "macos")]
        20 => " (SIGCHLD)",
        #[cfg(target_os = "macos")]
        29 => " (SIGINFO)",
        #[cfg(target_os = "macos")]
        30 => " (SIGUSR1)",
        #[cfg(target_os = "macos")]
        31 => " (SIGUSR2)",
        21 => " (SIGTTIN)",
        22 => " (SIGTTOU)",
        24 => " (SIGXCPU)",
        25 => " (SIGXFSZ)",
        26 => " (SIGVTALRM)",
        27 => " (SIGPROF)",
        28 => " (SIGWINCH)",
        #[cfg(target_os = "linux")]
        29 => " (SIGIO)",
        #[cfg(target_os = "linux")]
        30 => " (SIGPWR)",
        #[cfg(target_os = "linux")]
        31 => " (SIGSYS)",
        #[cfg(target_os = "linux")]
        16 => " (SIGSTKFLT)",
        _ => "",
    }
}

impl ExitStatus {
    #[inline]
    pub fn success(&self) -> bool {
        self.code() == Some(0)
    }

    #[inline]
    pub fn code(&self) -> Option<i32> {
        if (self.0 & 0x7f) == 0 {
            Some(((self.0 >> 8) & 0xff) as i32)
        } else {
            None
        }
    }

    #[inline]
    pub(crate) fn into_raw(self) -> c_int {
        self.0
    }

    #[inline]
    pub(crate) fn from_raw(raw: c_int) -> Self {
        Self(raw)
    }

    #[inline]
    pub(crate) fn signal(&self) -> Option<i32> {
        let sig = self.0 & 0x7f;
        if sig != 0 && sig != 0x7f {
            Some(sig)
        } else {
            None
        }
    }

    #[inline]
    pub(crate) fn core_dumped(&self) -> bool {
        self.signal().is_some() && (self.0 & 0x80) != 0
    }

    #[inline]
    pub(crate) fn stopped_signal(&self) -> Option<i32> {
        if (self.0 & 0xff) == 0x7f {
            Some((self.0 >> 8) & 0xff)
        } else {
            None
        }
    }

    #[inline]
    pub(crate) fn continued(&self) -> bool {
        self.0 == 0xffff
    }
}

impl fmt::Display for ExitStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(code) = self.code() {
            write!(f, "exit status: {}", code)
        } else if let Some(sig) = self.signal() {
            let core = if self.core_dumped() { " (core dumped)" } else { "" };
            write!(f, "signal: {}{}{}", sig, signal_name(sig), core)
        } else if let Some(sig) = self.stopped_signal() {
            write!(f, "stopped (not terminated) by signal: {}{}", sig, signal_name(sig))
        } else if self.continued() {
            f.write_str("continued (WIFCONTINUED)")
        } else {
            write!(f, "unrecognised wait status: {} {:#x}", self.0, self.0)
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Output {
    pub status: ExitStatus,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

impl fmt::Debug for Output {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = f.debug_struct("Output");
        out.field("status", &self.status);
        for (name, bytes) in [("stdout", &self.stdout), ("stderr", &self.stderr)] {
            match core::str::from_utf8(bytes) {
                Ok(text) => out.field(name, &text),
                Err(_) => out.field(name, bytes),
            };
        }
        out.finish()
    }
}

enum StdioImp {
    Inherit,
    Null,
    MakePipe,
    Fd(OwnedFd),
    Borrowed(RawFd),
}

pub struct Stdio(StdioImp);

impl Stdio {
    #[must_use]
    pub fn piped() -> Stdio {
        Stdio(StdioImp::MakePipe)
    }

    #[must_use]
    pub fn inherit() -> Stdio {
        Stdio(StdioImp::Inherit)
    }

    #[must_use]
    pub fn null() -> Stdio {
        Stdio(StdioImp::Null)
    }

    /// The descriptor `fd` of this program, which stays open.
    pub(crate) fn inherit_fd(fd: RawFd) -> Stdio {
        Stdio(StdioImp::Borrowed(fd))
    }
}

impl FromRawFd for Stdio {
    unsafe fn from_raw_fd(fd: RawFd) -> Stdio {
        Stdio(StdioImp::Fd(unsafe { OwnedFd::from_raw_fd(fd) }))
    }
}

impl From<crate::fs::File> for Stdio {
    fn from(file: crate::fs::File) -> Stdio {
        Stdio(StdioImp::Fd(file.into()))
    }
}

impl From<ChildStdin> for Stdio {
    fn from(child: ChildStdin) -> Stdio {
        Stdio(StdioImp::Fd(child.into()))
    }
}

impl From<ChildStdout> for Stdio {
    fn from(child: ChildStdout) -> Stdio {
        Stdio(StdioImp::Fd(child.into()))
    }
}

impl From<ChildStderr> for Stdio {
    fn from(child: ChildStderr) -> Stdio {
        Stdio(StdioImp::Fd(child.into()))
    }
}

impl fmt::Debug for Stdio {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Stdio").finish_non_exhaustive()
    }
}

pub struct ChildStdin {
    fd: RawFd,
}

impl ChildStdin {
    pub(crate) fn from_owned(fd: OwnedFd) -> Self {
        ChildStdin { fd: fd.into_raw_fd() }
    }
}

impl Write for ChildStdin {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let n = unsafe { unix::write(self.fd, buf.as_ptr() as *const c_void, buf.len()) };
        if n < 0 {
            Err(Error::last_os_error())
        } else {
            Ok(n as usize)
        }
    }

    fn write_vectored(&mut self, bufs: &[IoSlice<'_>]) -> Result<usize> {
        crate::os::unix::io::write_vectored_fd(self.fd, bufs)
    }

    #[inline]
    fn __is_write_vectored(&self) -> bool {
        true
    }

    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}

impl Write for &ChildStdin {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        crate::os::unix::io::write_fd(self.fd, buf)
    }

    fn write_vectored(&mut self, bufs: &[IoSlice<'_>]) -> Result<usize> {
        crate::os::unix::io::write_vectored_fd(self.fd, bufs)
    }

    #[inline]
    fn __is_write_vectored(&self) -> bool {
        true
    }

    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}

impl Drop for ChildStdin {
    fn drop(&mut self) {
        if self.fd >= 0 {
            unsafe {
                let _ = unix::close(self.fd);
            }
        }
    }
}

impl AsRawFd for ChildStdin {
    fn as_raw_fd(&self) -> RawFd {
        self.fd
    }
}

impl IntoRawFd for ChildStdin {
    fn into_raw_fd(self) -> RawFd {
        let me = ManuallyDrop::new(self);
        me.fd
    }
}

impl fmt::Debug for ChildStdin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChildStdin").finish_non_exhaustive()
    }
}

pub struct ChildStdout {
    fd: RawFd,
}

impl ChildStdout {
    pub(crate) fn from_owned(fd: OwnedFd) -> Self {
        ChildStdout { fd: fd.into_raw_fd() }
    }
}

impl Read for ChildStdout {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let n = unsafe { unix::read(self.fd, buf.as_mut_ptr() as *mut c_void, buf.len()) };
        if n < 0 {
            Err(Error::last_os_error())
        } else {
            Ok(n as usize)
        }
    }

    fn read_vectored(&mut self, bufs: &mut [IoSliceMut<'_>]) -> Result<usize> {
        crate::os::unix::io::read_vectored_fd(self.fd, bufs)
    }
}

impl Drop for ChildStdout {
    fn drop(&mut self) {
        if self.fd >= 0 {
            unsafe {
                let _ = unix::close(self.fd);
            }
        }
    }
}

impl AsRawFd for ChildStdout {
    fn as_raw_fd(&self) -> RawFd {
        self.fd
    }
}

impl IntoRawFd for ChildStdout {
    fn into_raw_fd(self) -> RawFd {
        let me = ManuallyDrop::new(self);
        me.fd
    }
}

impl fmt::Debug for ChildStdout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChildStdout").finish_non_exhaustive()
    }
}

pub struct ChildStderr {
    fd: RawFd,
}

impl ChildStderr {
    pub(crate) fn from_owned(fd: OwnedFd) -> Self {
        ChildStderr { fd: fd.into_raw_fd() }
    }
}

impl Read for ChildStderr {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let n = unsafe { unix::read(self.fd, buf.as_mut_ptr() as *mut c_void, buf.len()) };
        if n < 0 {
            Err(Error::last_os_error())
        } else {
            Ok(n as usize)
        }
    }

    fn read_vectored(&mut self, bufs: &mut [IoSliceMut<'_>]) -> Result<usize> {
        crate::os::unix::io::read_vectored_fd(self.fd, bufs)
    }
}

impl Drop for ChildStderr {
    fn drop(&mut self) {
        if self.fd >= 0 {
            unsafe {
                let _ = unix::close(self.fd);
            }
        }
    }
}

impl AsRawFd for ChildStderr {
    fn as_raw_fd(&self) -> RawFd {
        self.fd
    }
}

impl IntoRawFd for ChildStderr {
    fn into_raw_fd(self) -> RawFd {
        let me = ManuallyDrop::new(self);
        me.fd
    }
}

impl fmt::Debug for ChildStderr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChildStderr").finish_non_exhaustive()
    }
}

pub struct Child {
    pid: c_int,
    status: Option<ExitStatus>,
    pub stdin: Option<ChildStdin>,
    pub stdout: Option<ChildStdout>,
    pub stderr: Option<ChildStderr>,
}

impl Child {
    #[inline]
    pub fn id(&self) -> u32 {
        self.pid as u32
    }

    pub fn kill(&mut self) -> Result<()> {
        if self.status.is_some() {
            return Err(Error::new_const(
                ErrorKind::InvalidInput,
                "invalid argument: can't kill an exited process",
            ));
        }
        if unsafe { unix::kill(self.pid, unix::SIGKILL) } != 0 {
            Err(Error::last_os_error())
        } else {
            Ok(())
        }
    }

    pub fn wait(&mut self) -> Result<ExitStatus> {
        if let Some(status) = self.status {
            return Ok(status);
        }
        drop(self.stdin.take());
        let mut status: c_int = 0;
        loop {
            let r = unsafe { unix::waitpid(self.pid, &mut status, 0) };
            if r < 0 {
                let e = Error::last_os_error();
                if e.kind() == ErrorKind::Interrupted {
                    continue;
                }
                return Err(e);
            }
            let es = ExitStatus(status);
            self.status = Some(es);
            return Ok(es);
        }
    }

    pub fn try_wait(&mut self) -> Result<Option<ExitStatus>> {
        if let Some(status) = self.status {
            return Ok(Some(status));
        }
        let mut status: c_int = 0;
        loop {
            let r = unsafe { unix::waitpid(self.pid, &mut status, unix::WNOHANG) };
            if r < 0 {
                let e = Error::last_os_error();
                if e.kind() == ErrorKind::Interrupted {
                    continue;
                }
                return Err(e);
            }
            if r == 0 {
                return Ok(None);
            }
            let es = ExitStatus(status);
            self.status = Some(es);
            return Ok(Some(es));
        }
    }

    pub fn wait_with_output(mut self) -> Result<Output> {
        drop(self.stdin.take());
        let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
        let out_pipe = self.stdout.take();
        let err_pipe = self.stderr.take();

        match (out_pipe, err_pipe) {
            (Some(mut out), Some(mut err)) => {
                read2(&mut out, &mut stdout, &mut err, &mut stderr)?;
            }
            (Some(mut out), None) => {
                out.read_to_end(&mut stdout)?;
            }
            (None, Some(mut err)) => {
                err.read_to_end(&mut stderr)?;
            }
            (None, None) => {}
        }

        let status = self.wait()?;
        Ok(Output {
            status,
            stdout,
            stderr,
        })
    }
}

impl fmt::Debug for Child {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Child")
            .field("stdin", &self.stdin)
            .field("stdout", &self.stdout)
            .field("stderr", &self.stderr)
            .finish_non_exhaustive()
    }
}

fn read2(
    out: &mut ChildStdout,
    out_buf: &mut Vec<u8>,
    err: &mut ChildStderr,
    err_buf: &mut Vec<u8>,
) -> Result<()> {
    let fds = [
        unix::PollFd {
            fd: out.as_raw_fd(),
            events: unix::POLLIN,
            revents: 0,
        },
        unix::PollFd {
            fd: err.as_raw_fd(),
            events: unix::POLLIN,
            revents: 0,
        },
    ];
    let mut chunk = [0u8; 4096];
    let mut alive = [true, true];
    while alive[0] || alive[1] {
        let mut active = [
            if alive[0] {
                fds[0]
            } else {
                unix::PollFd {
                    fd: -1,
                    events: 0,
                    revents: 0,
                }
            },
            if alive[1] {
                fds[1]
            } else {
                unix::PollFd {
                    fd: -1,
                    events: 0,
                    revents: 0,
                }
            },
        ];
        let rc = unsafe { unix::poll(active.as_mut_ptr(), 2, -1) };
        if rc < 0 {
            let e = Error::last_os_error();
            if e.kind() == ErrorKind::Interrupted {
                continue;
            }
            return Err(e);
        }
        if alive[0] && (active[0].revents & (unix::POLLIN | unix::POLLHUP | unix::POLLERR)) != 0 {
            match out.read(&mut chunk) {
                Ok(0) => alive[0] = false,
                Ok(n) => out_buf.extend_from_slice(&chunk[..n]),
                Err(ref e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        if alive[1] && (active[1].revents & (unix::POLLIN | unix::POLLHUP | unix::POLLERR)) != 0 {
            match err.read(&mut chunk) {
                Ok(0) => alive[1] = false,
                Ok(n) => err_buf.extend_from_slice(&chunk[..n]),
                Err(ref e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
    }
    Ok(())
}

pub struct Command {
    program: OsString,
    args: Vec<OsString>,
    env_clear: bool,
    envs: BTreeMap<OsString, Option<OsString>>,
    cwd: Option<OsString>,
    stdin: Option<Stdio>,
    stdout: Option<Stdio>,
    stderr: Option<Stdio>,
    pre_execs: Vec<Box<dyn FnMut() -> io::Result<()> + Send + Sync>>,
    uid: Option<u32>,
    gid: Option<u32>,
    pgroup: Option<c_int>,
}

impl Command {
    pub fn new<S: AsRef<OsStr>>(program: S) -> Command {
        let prog = program.as_ref().to_os_string();
        let mut args = Vec::new();
        args.push(prog.clone());
        Command {
            program: prog,
            args,
            env_clear: false,
            envs: BTreeMap::new(),
            cwd: None,
            stdin: None,
            stdout: None,
            stderr: None,
            pre_execs: Vec::new(),
            uid: None,
            gid: None,
            pgroup: None,
        }
    }

    pub fn arg<S: AsRef<OsStr>>(&mut self, arg: S) -> &mut Command {
        self.args.push(arg.as_ref().to_os_string());
        self
    }

    pub fn args<I, S>(&mut self, args: I) -> &mut Command
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        for a in args {
            self.arg(a);
        }
        self
    }

    pub fn env<K, V>(&mut self, key: K, val: V) -> &mut Command
    where
        K: AsRef<OsStr>,
        V: AsRef<OsStr>,
    {
        self.envs
            .insert(key.as_ref().to_os_string(), Some(val.as_ref().to_os_string()));
        self
    }

    pub fn envs<I, K, V>(&mut self, vars: I) -> &mut Command
    where
        I: IntoIterator<Item = (K, V)>,
        K: AsRef<OsStr>,
        V: AsRef<OsStr>,
    {
        for (k, v) in vars {
            self.env(k, v);
        }
        self
    }

    pub fn env_remove<K: AsRef<OsStr>>(&mut self, key: K) -> &mut Command {
        if self.env_clear {
            self.envs.remove(key.as_ref());
        } else {
            self.envs.insert(key.as_ref().to_os_string(), None);
        }
        self
    }

    pub fn env_clear(&mut self) -> &mut Command {
        self.env_clear = true;
        self.envs.clear();
        self
    }

    pub fn current_dir<P: AsRef<Path>>(&mut self, dir: P) -> &mut Command {
        self.cwd = Some(dir.as_ref().as_os_str().to_os_string());
        self
    }

    pub fn stdin<T: Into<Stdio>>(&mut self, cfg: T) -> &mut Command {
        self.stdin = Some(cfg.into());
        self
    }

    pub fn stdout<T: Into<Stdio>>(&mut self, cfg: T) -> &mut Command {
        self.stdout = Some(cfg.into());
        self
    }

    pub fn stderr<T: Into<Stdio>>(&mut self, cfg: T) -> &mut Command {
        self.stderr = Some(cfg.into());
        self
    }

    pub(crate) unsafe fn add_pre_exec<F>(&mut self, f: F) -> &mut Command
    where
        F: FnMut() -> io::Result<()> + Send + Sync + 'static,
    {
        let raw = Box::into_raw(Box::new(f));
        let boxed = unsafe {
            Box::from_raw(raw as *mut (dyn FnMut() -> io::Result<()> + Send + Sync + 'static))
        };
        self.pre_execs.push(boxed);
        self
    }

    pub(crate) fn set_uid(&mut self, id: u32) -> &mut Command {
        self.uid = Some(id);
        self
    }

    pub(crate) fn set_gid(&mut self, id: u32) -> &mut Command {
        self.gid = Some(id);
        self
    }

    pub(crate) fn set_arg0(&mut self, arg: &OsStr) -> &mut Command {
        self.args[0] = arg.to_os_string();
        self
    }

    pub(crate) fn set_pgroup(&mut self, group: c_int) -> &mut Command {
        self.pgroup = Some(group);
        self
    }

    /// Changes the group and the user of the process that is started, or tells the error number.
    fn apply_ids(&self) -> core::result::Result<(), c_int> {
        unsafe {
            if self.gid.is_some_and(|gid| unix::setgid(gid) != 0) {
                return Err(unix::errno());
            }
            if let Some(uid) = self.uid {
                // Without privileges of its own, the program must not keep the other groups.
                if unix::getuid() == 0 && self.gid.is_none() {
                    let _ = unix::setgroups(0, ptr::null());
                }
                if unix::setuid(uid) != 0 {
                    return Err(unix::errno());
                }
            }
            if self.pgroup.is_some_and(|group| unix::setpgid(0, group) != 0) {
                return Err(unix::errno());
            }
        }
        Ok(())
    }

    pub fn get_program(&self) -> &OsStr {
        &self.program
    }

    pub fn get_args(&self) -> CommandArgs<'_> {
        CommandArgs {
            inner: self.args[1..].iter(),
        }
    }

    pub fn get_envs(&self) -> CommandEnvs<'_> {
        CommandEnvs {
            iter: self.envs.iter(),
        }
    }

    pub fn get_current_dir(&self) -> Option<&Path> {
        self.cwd.as_deref().map(Path::new)
    }

    pub fn spawn(&mut self) -> Result<Child> {
        self.spawn_inner(Stdio(StdioImp::Inherit), true)
    }

    pub fn output(&mut self) -> Result<Output> {
        let child = self.spawn_inner(Stdio(StdioImp::MakePipe), false)?;
        child.wait_with_output()
    }

    pub fn status(&mut self) -> Result<ExitStatus> {
        let mut child = self.spawn_inner(Stdio(StdioImp::Inherit), true)?;
        child.wait()
    }

    fn build_envp(&self) -> Result<Option<(Vec<CString>, Vec<*const c_char>)>> {
        if !self.env_clear && self.envs.is_empty() {
            return Ok(None);
        }
        let mut map: BTreeMap<OsString, OsString> = BTreeMap::new();
        if !self.env_clear {
            for (k, v) in crate::env::vars_os() {
                map.insert(k, v);
            }
        }
        for (k, v) in &self.envs {
            match v {
                Some(val) => {
                    map.insert(k.clone(), val.clone());
                }
                None => {
                    map.remove(k);
                }
            }
        }
        let mut cstrings = Vec::with_capacity(map.len());
        let mut ptrs = Vec::with_capacity(map.len() + 1);
        for (k, v) in map {
            let kb = k.as_encoded_bytes();
            let vb = v.as_encoded_bytes();
            let mut combined = Vec::with_capacity(kb.len() + 1 + vb.len());
            combined.extend_from_slice(kb);
            combined.push(b'=');
            combined.extend_from_slice(vb);
            let cs = CString::new(combined).map_err(|_| {
                Error::new_const(ErrorKind::InvalidInput, "nul byte found in environment")
            })?;
            ptrs.push(cs.as_ptr());
            cstrings.push(cs);
        }
        ptrs.push(ptr::null());
        Ok(Some((cstrings, ptrs)))
    }

    fn build_argv(&self) -> Result<(CString, Vec<CString>, Vec<*const c_char>)> {
        let c_prog = CString::new(self.program.as_encoded_bytes()).map_err(|_| {
            Error::new_const(ErrorKind::InvalidInput, "nul byte found in program name")
        })?;
        let mut c_args = Vec::with_capacity(self.args.len());
        let mut ptrs = Vec::with_capacity(self.args.len() + 1);
        for a in &self.args {
            let cs = CString::new(a.as_encoded_bytes()).map_err(|_| {
                Error::new_const(ErrorKind::InvalidInput, "nul byte found in argument")
            })?;
            ptrs.push(cs.as_ptr());
            c_args.push(cs);
        }
        ptrs.push(ptr::null());
        Ok((c_prog, c_args, ptrs))
    }

    fn resolve_program_with_path(&self) -> Option<CString> {
        let prog_bytes = self.program.as_encoded_bytes();
        if prog_bytes.contains(&b'/') {
            return None;
        }
        let path_val: Option<OsString> = if let Some(custom) = self.envs.get(OsStr::new("PATH")) {
            custom.clone()
        } else if self.env_clear {
            None
        } else {
            crate::env::var_os("PATH")
        };
        // Without a PATH, `execvp` searches the system's default path.
        let path_val = path_val.unwrap_or_else(|| OsString::from("/bin:/usr/bin"));
        let mut last = None;
        for dir in crate::env::split_paths(&path_val) {
            let candidate = if dir.as_os_str().is_empty() {
                Path::new(".").join(Path::new(&self.program))
            } else {
                dir.join(Path::new(&self.program))
            };
            if let Ok(cs) = CString::new(candidate.as_os_str().as_encoded_bytes()) {
                if candidate.is_file() {
                    return Some(cs);
                }
                last = Some(cs);
            }
        }
        last
    }

    fn spawn_inner(&mut self, default_io: Stdio, needs_stdin: bool) -> Result<Child> {
        let (c_prog, _c_args, argv_ptrs) = self.build_argv()?;
        let env_storage = self.build_envp()?;
        let resolved_prog = if env_storage.is_some() {
            self.resolve_program_with_path()
        } else {
            None
        };
        let exec_prog = resolved_prog.as_ref().unwrap_or(&c_prog);
        let c_cwd = match self.cwd {
            Some(ref d) => Some(CString::new(d.as_encoded_bytes()).map_err(|_| {
                Error::new_const(ErrorKind::InvalidInput, "nul byte found in current_dir")
            })?),
            None => None,
        };

        let mut in_pipe = [-1i32; 2];
        let mut out_pipe = [-1i32; 2];
        let mut err_pipe = [-1i32; 2];
        let mut status_pipe = [-1i32; 2];

        make_cloexec_pipe(&mut status_pipe)?;

        let in_setup = setup_stdio(
            self.stdin.as_ref(),
            if needs_stdin { &Stdio(StdioImp::Inherit) } else { &Stdio(StdioImp::Null) },
            &mut in_pipe,
            true,
        )?;
        let out_setup = setup_stdio(self.stdout.as_ref(), &default_io, &mut out_pipe, false)?;
        let err_setup = setup_stdio(self.stderr.as_ref(), &default_io, &mut err_pipe, false)?;

        let pid = unsafe { unix::fork() };
        if pid < 0 {
            let e = Error::last_os_error();
            close_fd(status_pipe[0]);
            close_fd(status_pipe[1]);
            close_fd(in_pipe[0]);
            close_fd(in_pipe[1]);
            close_fd(out_pipe[0]);
            close_fd(out_pipe[1]);
            close_fd(err_pipe[0]);
            close_fd(err_pipe[1]);
            return Err(e);
        }

        if pid == 0 {
            close_fd(status_pipe[0]);
            close_fd(in_pipe[1]);
            close_fd(out_pipe[0]);
            close_fd(err_pipe[0]);

            if let Err(err) = child_setup_stdio(in_setup, unix::STDIN_FILENO, true) {
                write_errno_and_exit(status_pipe[1], err);
            }
            if let Err(err) = child_setup_stdio(out_setup, unix::STDOUT_FILENO, false) {
                write_errno_and_exit(status_pipe[1], err);
            }
            if let Err(err) = child_setup_stdio(err_setup, unix::STDERR_FILENO, false) {
                write_errno_and_exit(status_pipe[1], err);
            }

            if let Some(ref cwd) = c_cwd {
                if unsafe { unix::chdir(cwd.as_ptr()) } != 0 {
                    write_errno_and_exit(status_pipe[1], unix::errno());
                }
            }

            unsafe {
                let _ = unix::signal(unix::SIGPIPE, unix::SIG_DFL);
            }

            if let Err(err) = self.apply_ids() {
                write_errno_and_exit(status_pipe[1], err);
            }

            for cb in &mut self.pre_execs {
                if let Err(e) = cb() {
                    write_errno_and_exit(
                        status_pipe[1],
                        e.raw_os_error().unwrap_or(unix::EINVAL),
                    );
                }
            }

            unsafe {
                match env_storage {
                    Some((_, ref envp_ptrs)) => {
                        unix::execve(exec_prog.as_ptr(), argv_ptrs.as_ptr(), envp_ptrs.as_ptr());
                    }
                    None => {
                        unix::execvp(c_prog.as_ptr(), argv_ptrs.as_ptr());
                    }
                }
                write_errno_and_exit(status_pipe[1], unix::errno());
            }
        }

        // Parent
        close_fd(status_pipe[1]);
        close_fd(in_pipe[0]);
        close_fd(out_pipe[1]);
        close_fd(err_pipe[1]);

        let mut err_bytes = [0u8; 4];
        let mut read_total = 0usize;
        while read_total < 4 {
            let n = unsafe {
                unix::read(
                    status_pipe[0],
                    err_bytes.as_mut_ptr().add(read_total) as *mut c_void,
                    4 - read_total,
                )
            };
            if n < 0 {
                let e = Error::last_os_error();
                if e.kind() == ErrorKind::Interrupted {
                    continue;
                }
                break;
            }
            if n == 0 {
                break;
            }
            read_total += n as usize;
        }
        close_fd(status_pipe[0]);

        if read_total == 4 {
            let child_errno = i32::from_ne_bytes(err_bytes);
            close_fd(in_pipe[1]);
            close_fd(out_pipe[0]);
            close_fd(err_pipe[0]);
            let mut st: c_int = 0;
            loop {
                let wr = unsafe { unix::waitpid(pid, &mut st, 0) };
                if wr < 0 && unix::errno() == unix::EINTR {
                    continue;
                }
                break;
            }
            return Err(Error::from_raw_os_error(child_errno));
        }

        Ok(Child {
            pid,
            status: None,
            stdin: if in_pipe[1] >= 0 {
                Some(ChildStdin { fd: in_pipe[1] })
            } else {
                None
            },
            stdout: if out_pipe[0] >= 0 {
                Some(ChildStdout { fd: out_pipe[0] })
            } else {
                None
            },
            stderr: if err_pipe[0] >= 0 {
                Some(ChildStderr { fd: err_pipe[0] })
            } else {
                None
            },
        })
    }

    pub(crate) fn exec_replace(&mut self) -> io::Error {
        let Ok((c_prog, _c_args, argv_ptrs)) = self.build_argv() else {
            return Error::new_const(ErrorKind::InvalidInput, "nul byte found in argument");
        };
        let env_storage = match self.build_envp() {
            Ok(e) => e,
            Err(e) => return e,
        };
        let resolved_prog = if env_storage.is_some() {
            self.resolve_program_with_path()
        } else {
            None
        };
        let exec_prog = resolved_prog.as_ref().unwrap_or(&c_prog);
        if let Some(ref d) = self.cwd {
            if let Ok(c_cwd) = CString::new(d.as_encoded_bytes()) {
                if unsafe { unix::chdir(c_cwd.as_ptr()) } != 0 {
                    return Error::last_os_error();
                }
            }
        }
        unsafe {
            match env_storage {
                Some((_, ref envp_ptrs)) => {
                    unix::execve(exec_prog.as_ptr(), argv_ptrs.as_ptr(), envp_ptrs.as_ptr());
                }
                None => {
                    unix::execvp(c_prog.as_ptr(), argv_ptrs.as_ptr());
                }
            }
        }
        Error::last_os_error()
    }
}

/// The changes to the environment of a command, for `Debug`.
struct EnvChanges<'a>(&'a Command);

impl fmt::Debug for EnvChanges<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CommandEnv")
            .field("clear", &self.0.env_clear)
            .field("vars", &self.0.envs)
            .finish()
    }
}

/// What a stream of a command is set to, for `Debug`.
struct StdioName<'a>(&'a Stdio);

impl fmt::Debug for StdioName<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &(self.0).0 {
            StdioImp::Inherit => f.write_str("Inherit"),
            StdioImp::Null => f.write_str("Null"),
            StdioImp::MakePipe => f.write_str("MakePipe"),
            StdioImp::Fd(fd) => f.debug_tuple("Fd").field(fd).finish(),
            StdioImp::Borrowed(fd) => f.debug_tuple("StaticFd").field(fd).finish(),
        }
    }
}

impl fmt::Debug for Command {
    /// Shows the command as a line for a shell, which is only roughly right, or with `{:#?}` its fields.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if f.alternate() {
            let mut out = f.debug_struct("Command");
            out.field("program", &self.program).field("args", &self.args);
            if self.env_clear || !self.envs.is_empty() {
                out.field("env", &EnvChanges(self));
            }
            if self.cwd.is_some() {
                out.field("cwd", &self.cwd);
            }
            if self.uid.is_some() {
                out.field("uid", &self.uid);
            }
            if self.gid.is_some() {
                out.field("gid", &self.gid);
            }
            if self.stdin.is_some() {
                out.field("stdin", &self.stdin.as_ref().map(StdioName));
            }
            if self.stdout.is_some() {
                out.field("stdout", &self.stdout.as_ref().map(StdioName));
            }
            if self.stderr.is_some() {
                out.field("stderr", &self.stderr.as_ref().map(StdioName));
            }
            if self.pgroup.is_some() {
                out.field("pgroup", &self.pgroup);
            }
            return out.field("create_pidfd", &false).finish();
        }
        if let Some(cwd) = &self.cwd {
            write!(f, "cd {cwd:?} && ")?;
        }
        if self.env_clear {
            f.write_str("env -i ")?;
        } else {
            let mut first = true;
            for (key, _) in self.envs.iter().filter(|(_, value)| value.is_none()) {
                if first {
                    f.write_str("env ")?;
                    first = false;
                }
                write!(f, "-u {} ", key.to_string_lossy())?;
            }
        }
        for (key, value) in &self.envs {
            if let Some(value) = value {
                write!(f, "{}={value:?} ", key.to_string_lossy())?;
            }
        }
        if self.args.first() != Some(&self.program) {
            write!(f, "[{:?}] ", self.program)?;
        }
        for (at, arg) in self.args.iter().enumerate() {
            if at > 0 {
                f.write_str(" ")?;
            }
            write!(f, "{arg:?}")?;
        }
        Ok(())
    }
}

impl fmt::Debug for CommandArgs<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CommandArgs").field("inner", &self.inner.as_slice()).finish()
    }
}

pub struct CommandArgs<'a> {
    inner: core::slice::Iter<'a, OsString>,
}

impl<'a> Iterator for CommandArgs<'a> {
    type Item = &'a OsStr;
    fn next(&mut self) -> Option<&'a OsStr> {
        self.inner.next().map(|s| s.as_os_str())
    }
}

impl ExactSizeIterator for CommandArgs<'_> {
    fn len(&self) -> usize {
        self.inner.len()
    }
}

#[derive(Debug)]
pub struct CommandEnvs<'a> {
    iter: alloc_crate::collections::btree_map::Iter<'a, OsString, Option<OsString>>,
}

impl<'a> Iterator for CommandEnvs<'a> {
    type Item = (&'a OsStr, Option<&'a OsStr>);
    fn next(&mut self) -> Option<Self::Item> {
        self.iter
            .next()
            .map(|(k, v)| (k.as_os_str(), v.as_deref()))
    }
}

impl ExactSizeIterator for CommandEnvs<'_> {
    fn len(&self) -> usize {
        self.iter.len()
    }
}

#[derive(Copy, Clone)]
enum ChildStdioTarget {
    Inherit,
    Null,
    Fd(RawFd),
}

fn setup_stdio(
    explicit: Option<&Stdio>,
    default: &Stdio,
    pipe_fds: &mut [i32; 2],
    is_stdin: bool,
) -> Result<ChildStdioTarget> {
    let spec = explicit.unwrap_or(default);
    match &spec.0 {
        StdioImp::Inherit => Ok(ChildStdioTarget::Inherit),
        StdioImp::Null => Ok(ChildStdioTarget::Null),
        StdioImp::Fd(fd) => Ok(ChildStdioTarget::Fd(fd.as_raw_fd())),
        StdioImp::Borrowed(fd) => Ok(ChildStdioTarget::Fd(*fd)),
        StdioImp::MakePipe => {
            make_cloexec_pipe(pipe_fds)?;
            Ok(ChildStdioTarget::Fd(if is_stdin {
                pipe_fds[0]
            } else {
                pipe_fds[1]
            }))
        }
    }
}

fn make_cloexec_pipe(fds: &mut [i32; 2]) -> Result<()> {
    if unsafe { unix::pipe(fds.as_mut_ptr()) } != 0 {
        return Err(Error::last_os_error());
    }
    unsafe {
        let _ = unix::fcntl(fds[0], unix::F_SETFD, unix::FD_CLOEXEC);
        let _ = unix::fcntl(fds[1], unix::F_SETFD, unix::FD_CLOEXEC);
    }
    Ok(())
}

fn close_fd(fd: RawFd) {
    if fd >= 0 {
        unsafe {
            let _ = unix::close(fd);
        }
    }
}

fn child_setup_stdio(target: ChildStdioTarget, dst_fd: RawFd, is_stdin: bool) -> core::result::Result<(), c_int> {
    match target {
        ChildStdioTarget::Inherit => Ok(()),
        ChildStdioTarget::Null => {
            let dev_null = b"/dev/null\0".as_ptr() as *const c_char;
            let flags = if is_stdin { unix::O_RDONLY } else { unix::O_RDWR };
            let fd = unsafe { unix::open(dev_null, flags, 0) };
            if fd < 0 {
                return Err(unix::errno());
            }
            if fd != dst_fd {
                if unsafe { unix::dup2(fd, dst_fd) } < 0 {
                    let e = unix::errno();
                    close_fd(fd);
                    return Err(e);
                }
                close_fd(fd);
            }
            Ok(())
        }
        ChildStdioTarget::Fd(fd) => {
            // The copy stays open in the new program, which `fd` itself does not.
            let result = unsafe {
                if fd != dst_fd { unix::dup2(fd, dst_fd) } else { unix::fcntl(fd, unix::F_SETFD, 0 as c_int) }
            };
            if result < 0 { Err(unix::errno()) } else { Ok(()) }
        }
    }
}

fn write_errno_and_exit(fd: RawFd, err: c_int) -> ! {
    let bytes = err.to_ne_bytes();
    unsafe {
        let _ = unix::write(fd, bytes.as_ptr() as *const c_void, 4);
        unix::_exit(127);
    }
}

const _: () = {
    let _ = core::mem::size_of::<&CStr>();
    let _ = core::mem::size_of::<String>();
};
