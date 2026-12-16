pub use core::panic::{AssertUnwindSafe, Location, RefUnwindSafe, UnwindSafe};

use core::any::Any;
use alloc_crate::boxed::Box;
use alloc_crate::string::String;
use core::fmt;
use core::mem::{ManuallyDrop, MaybeUninit};
use core::sync::atomic::{AtomicU32, Ordering};

use crate::ffi::{c_int, c_void};
use crate::sync::RwLock;
use crate::sys::unix::{self, pthread_key_t};

#[repr(C)]
pub struct VelPanicInfo {
    pub payload_ptr: *const u8,
    pub payload_len: usize,
    pub file_ptr: *const u8,
    pub file_len: usize,
    pub line: u32,
    pub col: u32,
}

extern "C" {
    fn __vel_rust_start_panic(
        payload_ptr: *const u8,
        payload_len: usize,
        file_ptr: *const u8,
        file_len: usize,
        line: u32,
        col: u32,
    ) -> !;
    fn __vel_rust_catch_unwind(
        fn_ptr: extern "C" fn(*mut u8),
        data_ptr: *mut u8,
        payload_out: *mut u8,
    ) -> c_int;
    fn __vel_rust_set_panic_hook(hook: Option<extern "C" fn(*const VelPanicInfo)>);
}

struct TlsPanicState {
    depth: usize,
    payload: Option<Box<dyn Any + Send>>,
    last_message: String,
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

fn with_tls_panic_state<R>(f: impl FnOnce(&mut TlsPanicState) -> R) -> R {
    let key = get_panic_key();
    let ptr = unsafe { unix::pthread_getspecific(key) } as *mut TlsPanicState;
    let state = if ptr.is_null() {
        let boxed = Box::new(TlsPanicState {
            depth: 0,
            payload: None,
            last_message: String::new(),
        });
        let raw = Box::into_raw(boxed);
        unsafe {
            let _ = unix::pthread_setspecific(key, raw as *const c_void);
            &mut *raw
        }
    } else {
        unsafe { &mut *ptr }
    };
    f(state)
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
        unsafe { (*ptr).depth > 0 }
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
            Some(s)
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

fn default_panic_hook(info: &PanicHookInfo<'_>) {
    crate::eprintln!("{}", info);
}

extern "C" fn silent_runtime_hook(_info: *const VelPanicInfo) {}

pub fn set_hook(hook: Box<dyn Fn(&PanicHookInfo<'_>) + Sync + Send + 'static>) {
    if crate::thread::panicking() {
        panic!("cannot modify the panic hook from a panicking thread");
    }
    let mut g = match HOOK.write() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    *g = Some(hook);
    unsafe {
        __vel_rust_set_panic_hook(Some(silent_runtime_hook));
    }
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
    unsafe {
        __vel_rust_set_panic_hook(None);
    }
    prev.unwrap_or_else(|| {
        let raw = Box::into_raw(Box::new(default_panic_hook as fn(&PanicHookInfo<'_>)));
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

fn invoke_custom_hook(payload: &(dyn Any + Send), location: Option<&Location<'_>>) {
    let g = match HOOK.read() {
        Ok(g) => g,
        Err(p) => p.into_inner(),
    };
    if let Some(ref hook) = *g {
        let info = PanicHookInfo {
            payload,
            location,
            can_unwind: true,
        };
        hook(&info);
    }
}

#[inline]
fn box_any_send<T: Any + Send + 'static>(val: T) -> Box<dyn Any + Send> {
    let raw = Box::into_raw(Box::new(val));
    unsafe { Box::from_raw(raw as *mut (dyn Any + Send)) }
}

#[cold]
#[track_caller]
pub fn panic_any<M: Any + Send + 'static>(msg: M) -> ! {
    let loc = Location::caller();
    let boxed = box_any_send(msg);
    invoke_custom_hook(&*boxed, Some(loc));
    begin_unwind_boxed(boxed, loc.file(), loc.line(), loc.column())
}

#[cold]
pub fn resume_unwind(payload: Box<dyn Any + Send>) -> ! {
    let loc = Location::caller();
    begin_unwind_boxed(payload, loc.file(), loc.line(), loc.column())
}

fn begin_unwind_boxed(
    payload: Box<dyn Any + Send>,
    file: &str,
    line: u32,
    col: u32,
) -> ! {
    let msg_slice: (*const u8, usize) = with_tls_panic_state(|st| {
        st.depth += 1;
        st.last_message.clear();
        if let Some(s) = payload.downcast_ref::<&str>() {
            st.last_message.push_str(s);
        } else if let Some(s) = payload.downcast_ref::<String>() {
            st.last_message.push_str(s.as_str());
        } else {
            st.last_message.push_str("Box<dyn Any>");
        }
        let ptr = st.last_message.as_ptr();
        let len = st.last_message.len();
        st.payload = Some(payload);
        (ptr, len)
    });
    unsafe {
        __vel_rust_start_panic(
            msg_slice.0,
            msg_slice.1,
            file.as_ptr(),
            file.len(),
            line,
            col,
        )
    }
}

pub fn catch_unwind<F: FnOnce() -> R + UnwindSafe, R>(f: F) -> crate::thread::Result<R> {
    struct CatchData<F, R> {
        f: ManuallyDrop<F>,
        res: MaybeUninit<R>,
    }

    extern "C" fn trampoline<F: FnOnce() -> R, R>(data_ptr: *mut u8) {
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
        __vel_rust_catch_unwind(
            trampoline::<F, R>,
            &mut data as *mut CatchData<F, R> as *mut u8,
            payload_out.as_mut_ptr() as *mut u8,
        )
    };
    if rc == 0 {
        Ok(unsafe { data.res.assume_init() })
    } else {
        let payload = with_tls_panic_state(|st| {
            st.depth = st.depth.saturating_sub(1);
            st.payload.take()
        });
        let boxed = match payload {
            Some(p) => p,
            None => {
                let ptr = payload_out[0] as *const u8;
                let len = payload_out[1];
                if !ptr.is_null() && len > 0 {
                    let bytes = unsafe { core::slice::from_raw_parts(ptr, len) };
                    box_any_send(String::from_utf8_lossy(bytes).into_owned())
                } else {
                    box_any_send(String::from("panicked"))
                }
            }
        };
        Err(boxed)
    }
}

#[cfg(vel_rustc)]
#[panic_handler]
#[no_mangle]
pub extern "Rust" fn rust_begin_unwind(info: &core::panic::PanicInfo<'_>) -> ! {
    let msg = alloc_crate::fmt::format(format_args!("{}", info.message()));
    let (file, line, col) = match info.location() {
        Some(loc) => (loc.file(), loc.line(), loc.column()),
        None => ("<unknown>", 0, 0),
    };
    let boxed = box_any_send(msg);
    invoke_custom_hook(&*boxed, info.location());
    begin_unwind_boxed(boxed, file, line, col)
}
