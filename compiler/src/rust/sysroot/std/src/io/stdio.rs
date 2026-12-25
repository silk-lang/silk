use alloc_crate::string::String;
use alloc_crate::sync::Arc;
use alloc_crate::vec::Vec;
use core::cell::{Cell, RefCell};
use core::fmt;
use core::marker::PhantomData;
use core::panic::RefUnwindSafe;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::ffi::{c_int, c_void};
use crate::io::{BufRead, BufReader, Error, IoSlice, LineWriter, Lines, Read, Result, Write};
use crate::sync::mutex::RawMutex;
use crate::sync::{Mutex, MutexGuard, OnceLock};
use crate::sys::unix;

/// A lock that the thread which holds it can take again, so that `println!` works while a
/// `StdoutLock` is alive.
struct ReentrantLock<T> {
    lock: RawMutex,
    // The thread that holds the lock, or zero.
    owner: AtomicUsize,
    count: Cell<u32>,
    data: RefCell<T>,
}

unsafe impl<T: Send> Sync for ReentrantLock<T> {}
impl<T> RefUnwindSafe for ReentrantLock<T> {}

struct ReentrantGuard<'a, T> {
    lock: &'a ReentrantLock<T>,
    // The guard belongs to its thread.
    _not_send: PhantomData<*const ()>,
}

impl<T> ReentrantLock<T> {
    fn new(data: T) -> Self {
        ReentrantLock { lock: RawMutex::new(), owner: AtomicUsize::new(0), count: Cell::new(0), data: RefCell::new(data) }
    }

    fn lock(&self) -> ReentrantGuard<'_, T> {
        let me = unsafe { unix::pthread_self() } as usize;
        if self.owner.load(Ordering::Relaxed) != me {
            self.lock.lock();
            self.owner.store(me, Ordering::Relaxed);
        }
        self.count.set(self.count.get().checked_add(1).expect("lock count overflow in reentrant mutex"));
        ReentrantGuard { lock: self, _not_send: PhantomData }
    }
}

impl<T> Drop for ReentrantGuard<'_, T> {
    fn drop(&mut self) {
        let left = self.lock.count.get() - 1;
        self.lock.count.set(left);
        if left == 0 {
            self.lock.owner.store(0, Ordering::Relaxed);
            unsafe { self.lock.lock.unlock() }
        }
    }
}

/// The result of an operation on a standard stream, where a closed descriptor counts as `value`.
fn ignore_closed<T>(result: Result<T>, value: T) -> Result<T> {
    match result {
        Err(e) if e.raw_os_error() == Some(unix::EBADF) => Ok(value),
        result => result,
    }
}

struct FdReader(c_int);

impl Read for FdReader {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let n = unsafe { unix::read(self.0, buf.as_mut_ptr() as *mut c_void, buf.len()) };
        if n < 0 {
            ignore_closed(Err(Error::last_os_error()), 0)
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
            ignore_closed(Err(Error::last_os_error()), buf.len())
        } else {
            Ok(n as usize)
        }
    }

    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}

static STDIN_LOCK: OnceLock<Mutex<BufReader<FdReader>>> = OnceLock::new();
static STDOUT_LOCK: OnceLock<ReentrantLock<LineWriter<FdWriter>>> = OnceLock::new();
static STDERR_LOCK: OnceLock<ReentrantLock<FdWriter>> = OnceLock::new();

#[inline]
fn get_stdin() -> &'static Mutex<BufReader<FdReader>> {
    STDIN_LOCK.get_or_init(|| Mutex::new(BufReader::new(FdReader(unix::STDIN_FILENO))))
}

#[inline]
fn get_stdout() -> &'static ReentrantLock<LineWriter<FdWriter>> {
    STDOUT_LOCK.get_or_init(|| ReentrantLock::new(LineWriter::new(FdWriter(unix::STDOUT_FILENO))))
}

#[inline]
fn get_stderr() -> &'static ReentrantLock<FdWriter> {
    STDERR_LOCK.get_or_init(|| ReentrantLock::new(FdWriter(unix::STDERR_FILENO)))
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

    /// The lines of the input.
    pub fn lines(self) -> Lines<StdinLock<'static>> {
        self.lock().lines()
    }
}

impl Read for Stdin {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        self.lock().read(buf)
    }

    fn read_to_end(&mut self, buf: &mut Vec<u8>) -> Result<usize> {
        self.lock().read_to_end(buf)
    }

    fn read_to_string(&mut self, buf: &mut String) -> Result<usize> {
        self.lock().read_to_string(buf)
    }

    fn read_exact(&mut self, buf: &mut [u8]) -> Result<()> {
        self.lock().read_exact(buf)
    }
}

impl Read for &Stdin {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        self.lock().read(buf)
    }

    fn read_to_end(&mut self, buf: &mut Vec<u8>) -> Result<usize> {
        self.lock().read_to_end(buf)
    }

    fn read_to_string(&mut self, buf: &mut String) -> Result<usize> {
        self.lock().read_to_string(buf)
    }

    fn read_exact(&mut self, buf: &mut [u8]) -> Result<()> {
        self.lock().read_exact(buf)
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
        f.debug_struct("Stdin").finish_non_exhaustive()
    }
}

impl fmt::Debug for StdinLock<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StdinLock").finish_non_exhaustive()
    }
}

pub struct Stdout {
    inner: &'static ReentrantLock<LineWriter<FdWriter>>,
}

pub struct StdoutLock<'a> {
    inner: ReentrantGuard<'a, LineWriter<FdWriter>>,
}

pub fn stdout() -> Stdout {
    Stdout {
        inner: get_stdout(),
    }
}

impl Stdout {
    pub fn lock(&self) -> StdoutLock<'static> {
        StdoutLock { inner: self.inner.lock() }
    }
}

impl Write for Stdout {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        (&*self).write(buf)
    }

    fn write_vectored(&mut self, bufs: &[IoSlice<'_>]) -> Result<usize> {
        (&*self).write_vectored(bufs)
    }

    fn flush(&mut self) -> Result<()> {
        (&*self).flush()
    }

    fn write_all(&mut self, buf: &[u8]) -> Result<()> {
        (&*self).write_all(buf)
    }

    fn write_fmt(&mut self, args: fmt::Arguments<'_>) -> Result<()> {
        (&*self).write_fmt(args)
    }
}

impl Write for &Stdout {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        self.lock().write(buf)
    }

    fn write_vectored(&mut self, bufs: &[IoSlice<'_>]) -> Result<usize> {
        self.lock().write_vectored(bufs)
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
        self.inner.lock.data.borrow_mut().write(buf)
    }

    fn flush(&mut self) -> Result<()> {
        self.inner.lock.data.borrow_mut().flush()
    }

    fn write_all(&mut self, buf: &[u8]) -> Result<()> {
        self.inner.lock.data.borrow_mut().write_all(buf)
    }
}

impl fmt::Debug for Stdout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Stdout").finish_non_exhaustive()
    }
}

impl fmt::Debug for StdoutLock<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StdoutLock").finish_non_exhaustive()
    }
}

pub struct Stderr {
    inner: &'static ReentrantLock<FdWriter>,
}

pub struct StderrLock<'a> {
    inner: ReentrantGuard<'a, FdWriter>,
}

pub fn stderr() -> Stderr {
    Stderr {
        inner: get_stderr(),
    }
}

impl Stderr {
    pub fn lock(&self) -> StderrLock<'static> {
        StderrLock { inner: self.inner.lock() }
    }
}

impl Write for Stderr {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        (&*self).write(buf)
    }

    fn write_vectored(&mut self, bufs: &[IoSlice<'_>]) -> Result<usize> {
        (&*self).write_vectored(bufs)
    }

    fn flush(&mut self) -> Result<()> {
        (&*self).flush()
    }

    fn write_all(&mut self, buf: &[u8]) -> Result<()> {
        (&*self).write_all(buf)
    }

    fn write_fmt(&mut self, args: fmt::Arguments<'_>) -> Result<()> {
        (&*self).write_fmt(args)
    }
}

impl Write for &Stderr {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        self.lock().write(buf)
    }

    fn write_vectored(&mut self, bufs: &[IoSlice<'_>]) -> Result<usize> {
        self.lock().write_vectored(bufs)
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
        self.inner.lock.data.borrow_mut().write(buf)
    }

    fn flush(&mut self) -> Result<()> {
        self.inner.lock.data.borrow_mut().flush()
    }

    fn write_all(&mut self, buf: &[u8]) -> Result<()> {
        self.inner.lock.data.borrow_mut().write_all(buf)
    }
}

impl fmt::Debug for Stderr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Stderr").finish_non_exhaustive()
    }
}

impl fmt::Debug for StderrLock<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StderrLock").finish_non_exhaustive()
    }
}

/// Writes what `print!` left in the buffer, at the end of the program.
pub(crate) fn flush_at_exit() {
    if let Some(out) = STDOUT_LOCK.get() {
        let _ = Stdout { inner: out }.flush();
    }
}

/// Where a test's `print!`, `eprint!` and panic messages go.
pub(crate) type Capture = Arc<Mutex<Vec<u8>>>;

static CAPTURE_USED: AtomicBool = AtomicBool::new(false);
crate::thread_local! {
    static CAPTURE: Cell<Option<Capture>> = const { Cell::new(None) };
}

/// Makes `capture` take what this thread prints, and returns what took it before.
pub(crate) fn set_output_capture(capture: Option<Capture>) -> Option<Capture> {
    if capture.is_none() && !CAPTURE_USED.load(Ordering::Relaxed) {
        return None;
    }
    CAPTURE_USED.store(true, Ordering::Relaxed);
    CAPTURE.try_with(move |c| c.replace(capture)).ok().flatten()
}

/// Writes to the capture of this thread; false when there is none.
pub(crate) fn write_captured(args: fmt::Arguments<'_>) -> bool {
    if !CAPTURE_USED.load(Ordering::Relaxed) {
        return false;
    }
    let written = CAPTURE.try_with(|c| match c.take() {
        Some(capture) => {
            let _ = capture.lock().unwrap_or_else(|e| e.into_inner()).write_fmt(args);
            c.set(Some(capture));
            true
        }
        None => false,
    });
    written.unwrap_or(false)
}

#[doc(hidden)]
#[track_caller]
pub fn _print(args: fmt::Arguments<'_>) {
    if write_captured(args) {
        return;
    }
    if let Err(e) = stdout().write_fmt(args) {
        panic!("failed printing to stdout: {e}");
    }
}

#[doc(hidden)]
#[track_caller]
pub fn _eprint(args: fmt::Arguments<'_>) {
    if write_captured(args) {
        return;
    }
    if let Err(e) = stderr().write_fmt(args) {
        panic!("failed printing to stderr: {e}");
    }
}
