use alloc_crate::string::String;
use alloc_crate::vec::Vec;
use core::fmt;

use crate::ffi::{c_int, c_void};
use crate::io::{BufRead, BufReader, Error, ErrorKind, LineWriter, Read, Result, Write};
use crate::sync::{Mutex, MutexGuard, OnceLock};
use crate::sys::unix;

struct FdReader(c_int);

impl Read for FdReader {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let n = unsafe { unix::read(self.0, buf.as_mut_ptr() as *mut c_void, buf.len()) };
        if n < 0 {
            Err(Error::last_os_error())
        } else {
            Ok(n as usize)
        }
    }
}

struct FdWriter(c_int);

impl Write for FdWriter {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let n = unsafe { unix::write(self.0, buf.as_ptr() as *const c_void, buf.len()) };
        if n < 0 {
            Err(Error::last_os_error())
        } else {
            Ok(n as usize)
        }
    }

    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}

static STDIN_LOCK: OnceLock<Mutex<BufReader<FdReader>>> = OnceLock::new();
static STDOUT_LOCK: OnceLock<Mutex<LineWriter<FdWriter>>> = OnceLock::new();
static STDERR_LOCK: OnceLock<Mutex<FdWriter>> = OnceLock::new();

#[inline]
fn get_stdin() -> &'static Mutex<BufReader<FdReader>> {
    STDIN_LOCK.get_or_init(|| Mutex::new(BufReader::new(FdReader(unix::STDIN_FILENO))))
}

#[inline]
fn get_stdout() -> &'static Mutex<LineWriter<FdWriter>> {
    STDOUT_LOCK.get_or_init(|| Mutex::new(LineWriter::new(FdWriter(unix::STDOUT_FILENO))))
}

#[inline]
fn get_stderr() -> &'static Mutex<FdWriter> {
    STDERR_LOCK.get_or_init(|| Mutex::new(FdWriter(unix::STDERR_FILENO)))
}

pub struct Stdin {
    inner: &'static Mutex<BufReader<FdReader>>,
}

pub struct StdinLock<'a> {
    inner: MutexGuard<'a, BufReader<FdReader>>,
}

pub fn stdin() -> Stdin {
    Stdin { inner: get_stdin() }
}

impl Stdin {
    pub fn lock(&self) -> StdinLock<'static> {
        let guard = match self.inner.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        StdinLock { inner: guard }
    }

    pub fn read_line(&self, buf: &mut String) -> Result<usize> {
        self.lock().read_line(buf)
    }
}

impl Read for Stdin {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        self.lock().read(buf)
    }
}

impl Read for StdinLock<'_> {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        self.inner.read(buf)
    }

    fn read_to_end(&mut self, buf: &mut Vec<u8>) -> Result<usize> {
        self.inner.read_to_end(buf)
    }

    fn read_to_string(&mut self, buf: &mut String) -> Result<usize> {
        self.inner.read_to_string(buf)
    }

    fn read_exact(&mut self, buf: &mut [u8]) -> Result<()> {
        self.inner.read_exact(buf)
    }
}

impl BufRead for StdinLock<'_> {
    fn fill_buf(&mut self) -> Result<&[u8]> {
        self.inner.fill_buf()
    }

    fn consume(&mut self, n: usize) {
        self.inner.consume(n)
    }

    fn read_until(&mut self, byte: u8, buf: &mut Vec<u8>) -> Result<usize> {
        self.inner.read_until(byte, buf)
    }

    fn read_line(&mut self, buf: &mut String) -> Result<usize> {
        self.inner.read_line(buf)
    }
}

impl fmt::Debug for Stdin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Stdin").finish()
    }
}

impl fmt::Debug for StdinLock<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StdinLock").finish()
    }
}

pub struct Stdout {
    inner: &'static Mutex<LineWriter<FdWriter>>,
}

pub struct StdoutLock<'a> {
    inner: MutexGuard<'a, LineWriter<FdWriter>>,
}

pub fn stdout() -> Stdout {
    Stdout {
        inner: get_stdout(),
    }
}

impl Stdout {
    pub fn lock(&self) -> StdoutLock<'static> {
        let guard = match self.inner.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        StdoutLock { inner: guard }
    }
}

impl Write for Stdout {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        self.lock().write(buf)
    }

    fn flush(&mut self) -> Result<()> {
        self.lock().flush()
    }

    fn write_all(&mut self, buf: &[u8]) -> Result<()> {
        self.lock().write_all(buf)
    }

    fn write_fmt(&mut self, args: fmt::Arguments<'_>) -> Result<()> {
        self.lock().write_fmt(args)
    }
}

impl Write for StdoutLock<'_> {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        self.inner.write(buf)
    }

    fn flush(&mut self) -> Result<()> {
        self.inner.flush()
    }

    fn write_all(&mut self, buf: &[u8]) -> Result<()> {
        self.inner.write_all(buf)
    }
}

impl fmt::Debug for Stdout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Stdout").finish()
    }
}

impl fmt::Debug for StdoutLock<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StdoutLock").finish()
    }
}

pub struct Stderr {
    inner: &'static Mutex<FdWriter>,
}

pub struct StderrLock<'a> {
    inner: MutexGuard<'a, FdWriter>,
}

pub fn stderr() -> Stderr {
    Stderr {
        inner: get_stderr(),
    }
}

impl Stderr {
    pub fn lock(&self) -> StderrLock<'static> {
        let guard = match self.inner.lock() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        StderrLock { inner: guard }
    }
}

impl Write for Stderr {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        self.lock().write(buf)
    }

    fn flush(&mut self) -> Result<()> {
        self.lock().flush()
    }

    fn write_all(&mut self, buf: &[u8]) -> Result<()> {
        self.lock().write_all(buf)
    }

    fn write_fmt(&mut self, args: fmt::Arguments<'_>) -> Result<()> {
        self.lock().write_fmt(args)
    }
}

impl Write for StderrLock<'_> {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        self.inner.write(buf)
    }

    fn flush(&mut self) -> Result<()> {
        self.inner.flush()
    }

    fn write_all(&mut self, buf: &[u8]) -> Result<()> {
        self.inner.write_all(buf)
    }
}

impl fmt::Debug for Stderr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Stderr").finish()
    }
}

impl fmt::Debug for StderrLock<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StderrLock").finish()
    }
}

#[doc(hidden)]
pub fn _print(args: fmt::Arguments<'_>) {
    let mut out = stdout().lock();
    if let Err(e) = out.write_fmt(args) {
        if e.kind() != ErrorKind::BrokenPipe {
            panic!("failed printing to stdout: {e}");
        }
    }
}

#[doc(hidden)]
pub fn _eprint(args: fmt::Arguments<'_>) {
    let mut err = stderr().lock();
    if let Err(e) = err.write_fmt(args) {
        if e.kind() != ErrorKind::BrokenPipe {
            panic!("failed printing to stderr: {e}");
        }
    }
}
