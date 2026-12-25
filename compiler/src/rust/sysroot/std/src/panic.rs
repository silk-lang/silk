pub use core::panic::{AssertUnwindSafe, Location, RefUnwindSafe, UnwindSafe};

use core::any::Any;
use alloc_crate::boxed::Box;
use alloc_crate::string::String;
use alloc_crate::vec::Vec;
use core::fmt;
use core::mem::{ManuallyDrop, MaybeUninit};
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use crate::ffi::{c_int, c_void};
use crate::sync::RwLock;
use crate::sys::unix::{self, pthread_key_t};

#[repr(C)]
pub struct SilkPanicInfo {
    pub payload_ptr: *const u8,
    pub payload_len: usize,
    pub file_ptr: *const u8,
    pub file_len: usize,
    pub line: u32,
    pub col: u32,
}

extern "C" {
    fn __silk_rust_start_panic(
        payload_ptr: *const u8,
        payload_len: usize,
        file_ptr: *const u8,
        file_len: usize,
        line: u32,
        col: u32,
    ) -> !;
    fn __silk_rust_catch_unwind(
        fn_ptr: extern "C-unwind" fn(*mut u8),
        data_ptr: *mut u8,
        payload_out: *mut u8,
    ) -> c_int;
    fn __silk_rust_set_panic_hook(hook: Option<extern "C" fn(*const SilkPanicInfo)>);
    fn __silk_rust_set_check_hook(hook: Option<CheckPanicFn>);
}

/// Receives the panics of compiler-inserted checks from the runtime's `__silk_rust_check_panic`:
/// `(kind, msg_ptr, msg_len, file_ptr, file_len, line, col, index, len)`.
type CheckPanicFn =
    extern "C-unwind" fn(u32, *const u8, usize, *const u8, usize, u32, u32, usize, usize) -> !;

/// `__silk_rust_check_panic` kinds besides a message panic (0): a bounds check (`index`, `len`),
/// and panics that must not unwind: from `CHECK_PANIC_NOUNWIND` on (escaping a function that cannot
/// unwind, a cleanup, a null pointer), a misaligned pointer (the alignment and the address in
/// `index` and `len`) and an invalid enum value (in `index`).
const CHECK_PANIC_BOUNDS: u32 = 1;
const CHECK_PANIC_NOUNWIND: u32 = 2;
const CHECK_PANIC_MISALIGNED: u32 = 3;
const CHECK_PANIC_ENUM: u32 = 4;
/// No panic but a failed allocation, whose size is in `index`.
const CHECK_ALLOC_ERROR: u32 = 5;

/// The panics of a thread.
struct TlsPanicState {
    /// How many are under way: each `catch_unwind` that ends one takes it off.
    count: usize,
    /// Whether the panic hook runs, or the message for it is made.
    in_hook: bool,
    /// The payloads of those that unwind, the last one on top.
    payloads: Vec<Box<dyn Any + Send>>,
}

static PANIC_TLS_KEY_STATE: AtomicU32 = AtomicU32::new(0); // 0=uninit, 1=initing, 2=ready
static mut PANIC_TLS_KEY: pthread_key_t = 0;

unsafe extern "C" fn drop_tls_panic_state(ptr: *mut c_void) {
    if !ptr.is_null() {
        unsafe {
            drop(Box::from_raw(ptr as *mut TlsPanicState));
        }
    }
}

fn get_panic_key() -> pthread_key_t {
    loop {
        match PANIC_TLS_KEY_STATE.load(Ordering::Acquire) {
            2 => return unsafe { PANIC_TLS_KEY },
            0 => {
                if PANIC_TLS_KEY_STATE
                    .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire)
                    .is_ok()
                {
                    let mut key: pthread_key_t = 0;
                    let rc = unsafe { unix::pthread_key_create(&mut key, Some(drop_tls_panic_state)) };
                    assert_eq!(rc, 0, "pthread_key_create failed");
                    unsafe {
                        PANIC_TLS_KEY = key;
                    }
                    PANIC_TLS_KEY_STATE.store(2, Ordering::Release);
                    return key;
                }
            }
            _ => core::hint::spin_loop(),
        }
    }
}

fn tls_panic_state_mut() -> *mut TlsPanicState {
    let key = get_panic_key();
    let ptr = unsafe { unix::pthread_getspecific(key) } as *mut TlsPanicState;
    if ptr.is_null() {
        let boxed = Box::new(TlsPanicState {
            count: 0,
            in_hook: false,
            payloads: Vec::new(),
        });
        let raw = Box::into_raw(boxed);
        unsafe {
            let _ = unix::pthread_setspecific(key, raw as *const c_void);
        }
        raw
    } else {
        ptr
    }
}

#[inline]
pub(crate) fn is_panicking() -> bool {
    if PANIC_TLS_KEY_STATE.load(Ordering::Acquire) != 2 {
        return false;
    }
    let key = unsafe { PANIC_TLS_KEY };
    let ptr = unsafe { unix::pthread_getspecific(key) } as *const TlsPanicState;
    if ptr.is_null() {
        false
    } else {
        unsafe { (*ptr).count > 0 }
    }
}

pub struct PanicHookInfo<'a> {
    payload: &'a (dyn Any + Send),
    location: Option<&'a Location<'a>>,
    can_unwind: bool,
}

pub type PanicInfo<'a> = PanicHookInfo<'a>;

impl<'a> PanicHookInfo<'a> {
    #[inline]
    pub fn payload(&self) -> &(dyn Any + Send) {
        self.payload
    }

    #[inline]
    pub fn payload_as_str(&self) -> Option<&str> {
        if let Some(s) = self.payload.downcast_ref::<&str>() {
            Some(*s)
        } else if let Some(s) = self.payload.downcast_ref::<String>() {
            Some(s.as_str())
        } else {
            None
        }
    }

    #[inline]
    pub fn location(&self) -> Option<&Location<'_>> {
        self.location
    }

    #[inline]
    pub fn can_unwind(&self) -> bool {
        self.can_unwind
    }
}

impl fmt::Display for PanicHookInfo<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("panicked at ")?;
        if let Some(loc) = self.location {
            write!(f, "{}:{}:{}:\n", loc.file(), loc.line(), loc.column())?;
        } else {
            f.write_str("unknown:\n")?;
        }
        if let Some(msg) = self.payload_as_str() {
            f.write_str(msg)?;
        } else {
            f.write_str("Box<dyn Any>")?;
        }
        Ok(())
    }
}

impl fmt::Debug for PanicHookInfo<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PanicHookInfo")
            .field("payload", &self.payload_as_str().unwrap_or("Box<dyn Any>"))
            .field("location", &self.location)
            .field("can_unwind", &self.can_unwind)
            .finish()
    }
}

type HookFn = Box<dyn Fn(&PanicHookInfo<'_>) + Sync + Send + 'static>;

static HOOK: RwLock<Option<HookFn>> = RwLock::new(None);

/// Prints a panic the way rustc's default hook does when backtraces are off: a blank line,
/// `thread '<name>' (<os tid>) panicked at <file>:<line>:<col>:`, the message, and on the first
/// panic of the process a note about `RUST_BACKTRACE`. Backtraces themselves are not captured.
fn default_panic_hook(info: &PanicHookInfo<'_>) {
    static FIRST_PANIC: AtomicBool = AtomicBool::new(true);
    let msg = payload_message(info.payload);
    let tid = crate::thread::current_os_id();
    let mut out = crate::thread::with_current_name(|name| {
        let name = name.unwrap_or("<unnamed>");
        match info.location {
            Some(loc) => alloc_crate::fmt::format(format_args!(
                "\nthread '{}' ({}) panicked at {}:\n{}\n",
                name, tid, loc, msg
            )),
            None => alloc_crate::fmt::format(format_args!(
                "\nthread '{}' ({}) panicked:\n{}\n",
                name, tid, msg
            )),
        }
    });
    if backtrace_off() && FIRST_PANIC.swap(false, Ordering::Relaxed) {
        out.push_str(BACKTRACE_NOTE);
    }
    if !crate::io::stdio::write_captured(format_args!("{out}")) {
        print_raw(format_args!("{out}"));
    }
}

const BACKTRACE_NOTE: &str =
    "note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace\n";

fn payload_message(payload: &(dyn Any + Send)) -> &str {
    if let Some(s) = payload.downcast_ref::<&'static str>() {
        s
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.as_str()
    } else {
        "Box<dyn Any>"
    }
}

/// Writes to stderr without its lock, which the panicking thread or one that waits for it may hold.
fn print_raw(args: fmt::Arguments<'_>) {
    struct RawStderr;
    impl crate::io::Write for RawStderr {
        fn write(&mut self, buf: &[u8]) -> crate::io::Result<usize> {
            let n = unsafe { unix::write(unix::STDERR_FILENO, buf.as_ptr() as *const c_void, buf.len()) };
            if n < 0 { Err(crate::io::Error::last_os_error()) } else { Ok(n as usize) }
        }
        fn flush(&mut self) -> crate::io::Result<()> {
            Ok(())
        }
    }
    let _ = crate::io::Write::write_fmt(&mut RawStderr, args);
}

/// Ends the program because of an error that the library cannot handle.
pub(crate) fn runtime_abort(message: &str) -> ! {
    print_raw(format_args!("fatal runtime error: {message}, aborting\n"));
    crate::process::abort()
}

/// Whether `RUST_BACKTRACE` asks for no backtrace (unset or `0`), read once like rustc does.
fn backtrace_off() -> bool {
    static STYLE: AtomicU32 = AtomicU32::new(0); // 0 = unread, 1 = off, 2 = on
    let mut style = STYLE.load(Ordering::Relaxed);
    if style == 0 {
        style = match crate::env::var_os("RUST_BACKTRACE") {
            Some(v) if v.as_encoded_bytes() != b"0" => 2,
            _ => 1,
        };
        STYLE.store(style, Ordering::Relaxed);
    }
    style == 1
}

/// The runtime calls this when a panic finds no `catch_unwind` in its thread.
extern "C" fn uncaught_panic(_info: *const SilkPanicInfo) {
    runtime_abort("failed to initiate panic, error 5")
}

pub fn set_hook(hook: Box<dyn Fn(&PanicHookInfo<'_>) + Sync + Send + 'static>) {
    if crate::thread::panicking() {
        panic!("cannot modify the panic hook from a panicking thread");
    }
    let mut g = match HOOK.write() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    let old = g.replace(hook);
    drop(g);
    // Its destructor may use the hook.
    drop(old);
}

pub fn take_hook() -> Box<dyn Fn(&PanicHookInfo<'_>) + Sync + Send + 'static> {
    if crate::thread::panicking() {
        panic!("cannot modify the panic hook from a panicking thread");
    }
    let mut g = match HOOK.write() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    let prev = g.take();
    prev.unwrap_or_else(|| {
        let raw = Box::into_raw(Box::new(|info: &PanicHookInfo<'_>| default_panic_hook(info)));
        unsafe { Box::from_raw(raw as *mut (dyn Fn(&PanicHookInfo<'_>) + Sync + Send + 'static)) }
    })
}

pub fn update_hook<F>(hook_fn: F)
where
    F: Fn(&(dyn Fn(&PanicHookInfo<'_>) + Sync + Send + 'static), &PanicHookInfo<'_>)
        + Sync
        + Send
        + 'static,
{
    let prev = take_hook();
    let raw = Box::into_raw(Box::new(move |info: &PanicHookInfo<'_>| hook_fn(&*prev, info)));
    set_hook(unsafe {
        Box::from_raw(raw as *mut (dyn Fn(&PanicHookInfo<'_>) + Sync + Send + 'static))
    });
}

/// Counts a panic of this thread. A panic of the hook, or of the message for it, is not counted:
/// the answer is false then and the program has to end.
fn count_panic(run_hook: bool) -> bool {
    let st = unsafe { &mut *tls_panic_state_mut() };
    if st.in_hook {
        return false;
    }
    st.count += 1;
    st.in_hook = run_hook;
    true
}

/// The way of every panic: runs the hook and unwinds. `make` gives the payload, `text` the message
/// when no code of the program is needed to print it.
fn panic_with_hook(
    make: impl FnOnce() -> Box<dyn Any + Send>,
    text: Option<&str>,
    location: &Location<'_>,
    can_unwind: bool,
) -> ! {
    if !count_panic(true) {
        print_raw(format_args!(
            "panicked at {location}:\n{}\nthread panicked while processing panic. aborting.\n",
            text.unwrap_or("")
        ));
        crate::process::abort();
    }
    let payload = make();
    {
        let info = PanicHookInfo { payload: &*payload, location: Some(location), can_unwind };
        let hook = match HOOK.read() {
            Ok(g) => g,
            Err(p) => p.into_inner(),
        };
        match &*hook {
            Some(hook) => hook(&info),
            None => default_panic_hook(&info),
        }
    }
    unsafe { (*tls_panic_state_mut()).in_hook = false };
    if !can_unwind {
        print_raw(format_args!("thread caused non-unwinding panic. aborting.\n"));
        crate::process::abort();
    }
    begin_unwind_boxed(payload, location.file(), location.line(), location.column())
}

#[inline]
fn box_any_send<T: Any + Send + 'static>(val: T) -> Box<dyn Any + Send> {
    let raw = Box::into_raw(Box::new(val));
    unsafe { Box::from_raw(raw as *mut (dyn Any + Send)) }
}

#[cold]
#[inline(never)]
#[track_caller]
pub fn panic_any<M: Any + Send + 'static>(msg: M) -> ! {
    let loc = Location::caller();
    panic_with_hook(move || box_any_send(msg), None, loc, true)
}

#[cold]
pub fn resume_unwind(payload: Box<dyn Any + Send>) -> ! {
    if !count_panic(false) {
        print_raw(format_args!("thread panicked while processing panic. aborting.\n"));
        crate::process::abort();
    }
    let loc = Location::caller();
    begin_unwind_boxed(payload, loc.file(), loc.line(), loc.column())
}

fn begin_unwind_boxed(payload: Box<dyn Any + Send>, file: &str, line: u32, col: u32) -> ! {
    let message = payload_message(&*payload);
    let (message, len) = (message.as_ptr(), message.len());
    unsafe {
        (*tls_panic_state_mut()).payloads.push(payload);
        __silk_rust_set_panic_hook(Some(uncaught_panic));
        __silk_rust_start_panic(message, len, file.as_ptr(), file.len(), line, col)
    }
}

#[cold]
#[inline(never)]
extern "C-unwind" fn check_panic_entry(
    kind: u32,
    msg_ptr: *const u8,
    msg_len: usize,
    file_ptr: *const u8,
    file_len: usize,
    line: u32,
    col: u32,
    index: usize,
    len: usize,
) -> ! {
    let (msg, file): (&'static str, &'static str) = unsafe {
        (
            core::str::from_utf8_unchecked(core::slice::from_raw_parts(msg_ptr, msg_len)),
            core::str::from_utf8_unchecked(core::slice::from_raw_parts(file_ptr, file_len)),
        )
    };
    if kind == CHECK_ALLOC_ERROR {
        allocation_failed(index);
    }
    let loc = check_location(file, line, col);
    let make = || -> Box<dyn Any + Send> {
        match kind {
            CHECK_PANIC_BOUNDS => box_any_send(alloc_crate::format!(
                "index out of bounds: the len is {} but the index is {}",
                len, index
            )),
            CHECK_PANIC_MISALIGNED => box_any_send(alloc_crate::format!(
                "{}: address must be a multiple of {:#x} but is {:#x}",
                msg, index, len
            )),
            CHECK_PANIC_ENUM => box_any_send(alloc_crate::format!("{} {:#x}", msg, index)),
            _ => box_any_send(msg),
        }
    };
    let text = matches!(kind, 0 | CHECK_PANIC_NOUNWIND).then_some(msg);
    panic_with_hook(make, text, &loc, kind < CHECK_PANIC_NOUNWIND)
}

/// Ends the program after an allocation of `size` bytes has failed.
fn allocation_failed(size: usize) -> ! {
    static BEFORE: AtomicBool = AtomicBool::new(false);
    print_raw(format_args!("memory allocation of {size} bytes failed\n"));
    if BEFORE.swap(true, Ordering::Relaxed) {
        print_raw(format_args!("skipping backtrace printing to avoid potential recursion\n"));
    } else if backtrace_off() {
        print_raw(format_args!("{BACKTRACE_NOTE}"));
    }
    crate::process::abort()
}

#[cfg(silk_rustc)]
fn check_location(file: &'static str, line: u32, col: u32) -> Location<'static> {
    Location::internal_constructor(file, line, col)
}

#[cfg(not(silk_rustc))]
fn check_location(_file: &'static str, _line: u32, _col: u32) -> Location<'static> {
    *Location::caller()
}

/// Routes the panics of compiler-inserted checks through the panic hook and payload machinery.
#[doc(hidden)]
pub fn __silk_install_check_hook() {
    unsafe {
        __silk_rust_set_check_hook(Some(check_panic_entry));
    }
}

#[doc(hidden)]
#[inline(never)]
pub fn __silk_take_caught_panic_payload(ptr: *const u8, len: usize) -> Box<dyn Any + Send> {
    let took = unsafe {
        let st = &mut *tls_panic_state_mut();
        st.count = st.count.saturating_sub(1);
        st.payloads.pop()
    };
    if let Some(payload) = took {
        payload
    } else if !ptr.is_null() && len > 0 {
        let bytes = unsafe { core::slice::from_raw_parts(ptr, len) };
        box_any_send(String::from_utf8_lossy(bytes).into_owned())
    } else {
        box_any_send(String::from("panicked"))
    }
}

pub fn catch_unwind<F: FnOnce() -> R + UnwindSafe, R>(f: F) -> crate::thread::Result<R> {
    struct CatchData<F, R> {
        f: ManuallyDrop<F>,
        res: MaybeUninit<R>,
    }

    extern "C-unwind" fn trampoline<F: FnOnce() -> R, R>(data_ptr: *mut u8) {
        unsafe {
            let data = &mut *(data_ptr as *mut CatchData<F, R>);
            let f = ManuallyDrop::take(&mut data.f);
            let r = f();
            data.res.write(r);
        }
    }

    let mut data = CatchData {
        f: ManuallyDrop::new(f),
        res: MaybeUninit::uninit(),
    };
    let mut payload_out = [0usize; 2];
    let rc = unsafe {
        __silk_rust_catch_unwind(
            trampoline::<F, R>,
            &mut data as *mut CatchData<F, R> as *mut u8,
            payload_out.as_mut_ptr() as *mut u8,
        )
    };
    if rc == 0 {
        Ok(unsafe { data.res.assume_init() })
    } else {
        Err(__silk_take_caught_panic_payload(
            payload_out[0] as *const u8,
            payload_out[1],
        ))
    }
}

#[cfg(silk_rustc)]
#[panic_handler]
#[no_mangle]
pub extern "Rust" fn rust_begin_unwind(info: &core::panic::PanicInfo<'_>) -> ! {
    let message = info.message();
    let text = message.as_str();
    let make = || match text {
        Some(s) => box_any_send(s),
        None => box_any_send(alloc_crate::fmt::format(format_args!("{message}"))),
    };
    let unknown = check_location("<unknown>", 0, 0);
    panic_with_hook(make, text, info.location().unwrap_or(&unknown), info.can_unwind())
}
