pub mod local;
pub mod scoped;

pub use local::{AccessError, LocalKey};
pub use scoped::{scope, Scope, ScopedJoinHandle};

use core::any::Any;
use alloc_crate::borrow::Cow;
use alloc_crate::boxed::Box;
use alloc_crate::string::String;
use alloc_crate::sync::Arc;
use core::fmt;
use core::marker::PhantomData;
use core::num::NonZeroUsize;
use core::panic::AssertUnwindSafe;
use core::mem::ManuallyDrop;
use core::ptr::{self, NonNull};
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use core::time::Duration;

use crate::alloc::{GlobalAlloc, Layout, System};
use crate::ffi::{c_int, c_void, CString};
use crate::io::stdio::{set_output_capture, Capture};
use crate::io::{self, Error};
use crate::sync::Mutex;
use crate::sys::unix::{self, futex_wait, futex_wake_one, pthread_key_t, pthread_t, Timespec};
use crate::time::Instant;

pub type Result<T> = core::result::Result<T, Box<dyn Any + Send + 'static>>;

#[derive(Eq, PartialEq, Copy, Clone, Hash, Debug)]
pub struct ThreadId(u64);

impl ThreadId {
    #[inline]
    pub(crate) fn as_u64(&self) -> NonZeroUsize {
        unsafe { NonZeroUsize::new_unchecked(self.0 as usize) }
    }
}

/// The main thread has the first one.
static NEXT_THREAD_ID: AtomicU64 = AtomicU64::new(2);

fn alloc_thread_id() -> ThreadId {
    let id = NEXT_THREAD_ID.fetch_add(1, Ordering::Relaxed);
    ThreadId(id)
}

struct ThreadInner {
    /// The handles there are.
    handles: AtomicUsize,
    id: ThreadId,
    name: Option<Cow<'static, str>>,
    park_state: AtomicU32, // 0 = EMPTY, 1 = PARKED, 2 = NOTIFIED
}

const PARK_EMPTY: u32 = 0;
const PARK_PARKED: u32 = 1;
const PARK_NOTIFIED: u32 = 2;

/// The memory comes from the system, so that a global allocator can ask for the current thread.
pub struct Thread {
    inner: NonNull<ThreadInner>,
}

unsafe impl Send for Thread {}
unsafe impl Sync for Thread {}
impl core::panic::UnwindSafe for Thread {}
impl core::panic::RefUnwindSafe for Thread {}

impl Clone for Thread {
    fn clone(&self) -> Self {
        self.inner().handles.fetch_add(1, Ordering::Relaxed);
        Thread { inner: self.inner }
    }
}

impl Drop for Thread {
    fn drop(&mut self) {
        if self.inner().handles.fetch_sub(1, Ordering::Release) == 1 {
            core::sync::atomic::fence(Ordering::Acquire);
            unsafe {
                ptr::drop_in_place(self.inner.as_ptr());
                System.dealloc(self.inner.as_ptr() as *mut u8, Layout::new::<ThreadInner>());
            }
        }
    }
}

impl Thread {
    fn new(id: ThreadId, name: Option<Cow<'static, str>>) -> Self {
        let layout = Layout::new::<ThreadInner>();
        let Some(inner) = NonNull::new(unsafe { System.alloc(layout) } as *mut ThreadInner) else {
            crate::alloc::handle_alloc_error(layout)
        };
        unsafe {
            inner.write(ThreadInner {
                handles: AtomicUsize::new(1),
                id,
                name,
                park_state: AtomicU32::new(PARK_EMPTY),
            });
        }
        Thread { inner }
    }

    #[inline]
    fn inner(&self) -> &ThreadInner {
        unsafe { self.inner.as_ref() }
    }

    #[inline]
    pub fn id(&self) -> ThreadId {
        self.inner().id
    }

    #[inline]
    pub fn name(&self) -> Option<&str> {
        self.inner().name.as_deref()
    }

    pub fn unpark(&self) {
        if self
            .inner()
            .park_state
            .swap(PARK_NOTIFIED, Ordering::Release)
            == PARK_PARKED
        {
            #[cfg(target_os = "linux")]
            unsafe {
                let _ = futex_wake_one(&self.inner().park_state);
            }
        }
    }
}

impl fmt::Debug for Thread {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Thread")
            .field("id", &self.id())
            .field("name", &self.name())
            .finish_non_exhaustive()
    }
}

static CURRENT_THREAD_KEY_STATE: AtomicU32 = AtomicU32::new(0);
static mut CURRENT_THREAD_KEY: pthread_key_t = 0;

unsafe extern "C" fn drop_current_thread(ptr: *mut c_void) {
    if !ptr.is_null() {
        unsafe {
            drop(Thread { inner: NonNull::new_unchecked(ptr as *mut ThreadInner) });
        }
    }
}

fn current_thread_key() -> pthread_key_t {
    loop {
        match CURRENT_THREAD_KEY_STATE.load(Ordering::Acquire) {
            2 => return unsafe { CURRENT_THREAD_KEY },
            0 => {
                if CURRENT_THREAD_KEY_STATE
                    .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire)
                    .is_ok()
                {
                    let mut key: pthread_key_t = 0;
                    let rc =
                        unsafe { unix::pthread_key_create(&mut key, Some(drop_current_thread)) };
                    assert_eq!(rc, 0, "pthread_key_create failed");
                    unsafe {
                        CURRENT_THREAD_KEY = key;
                    }
                    CURRENT_THREAD_KEY_STATE.store(2, Ordering::Release);
                    return key;
                }
            }
            _ => core::hint::spin_loop(),
        }
    }
}

fn set_current_thread(t: Thread) {
    let key = current_thread_key();
    let old = unsafe { unix::pthread_getspecific(key) };
    let t = ManuallyDrop::new(t);
    unsafe {
        let _ = unix::pthread_setspecific(key, t.inner.as_ptr() as *const c_void);
        drop_current_thread(old);
    }
}

#[must_use]
pub fn current() -> Thread {
    let key = current_thread_key();
    let ptr = unsafe { unix::pthread_getspecific(key) } as *mut ThreadInner;
    if let Some(inner) = NonNull::new(ptr) {
        let current = ManuallyDrop::new(Thread { inner });
        return Thread::clone(&current);
    }
    let t = if is_main_thread() {
        Thread::new(ThreadId(1), Some(Cow::Borrowed("main")))
    } else {
        Thread::new(alloc_thread_id(), None)
    };
    set_current_thread(t.clone());
    t
}

/// The `pthread_t` of the thread that ran `main`, recorded by `lang_start` (0 before that).
static MAIN_THREAD: AtomicU64 = AtomicU64::new(0);
static MAIN_THREAD_SET: AtomicBool = AtomicBool::new(false);

pub(crate) fn set_main_thread() {
    MAIN_THREAD.store(unsafe { unix::pthread_self() } as u64, Ordering::Relaxed);
    MAIN_THREAD_SET.store(true, Ordering::Release);
}

fn is_main_thread() -> bool {
    if MAIN_THREAD_SET.load(Ordering::Acquire) {
        MAIN_THREAD.load(Ordering::Relaxed) == unsafe { unix::pthread_self() } as u64
    } else {
        NEXT_THREAD_ID.load(Ordering::Relaxed) == 1
    }
}

/// Calls `f` with the current thread's name (`main` for the main thread) without allocating.
pub(crate) fn with_current_name<R>(f: impl FnOnce(Option<&str>) -> R) -> R {
    if CURRENT_THREAD_KEY_STATE.load(Ordering::Acquire) == 2 {
        let ptr = unsafe { unix::pthread_getspecific(CURRENT_THREAD_KEY) } as *const ThreadInner;
        if !ptr.is_null() {
            return f(unsafe { (*ptr).name.as_deref() });
        }
    }
    if is_main_thread() {
        f(Some("main"))
    } else {
        f(None)
    }
}

/// The OS identifier of the current thread, as the default panic hook prints it.
pub(crate) fn current_os_id() -> u64 {
    #[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        unsafe { unix::syscall(unix::SYS_GETTID) as u64 }
    }
    #[cfg(target_os = "macos")]
    {
        let mut tid: u64 = 0;
        unsafe {
            let _ = unix::pthread_threadid_np(0, &mut tid);
        }
        tid
    }
    #[cfg(not(any(
        all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")),
        target_os = "macos"
    )))]
    {
        0
    }
}

pub fn park() {
    let cur = current();
    if cur
        .inner()
        .park_state
        .compare_exchange(PARK_NOTIFIED, PARK_EMPTY, Ordering::Acquire, Ordering::Relaxed)
        .is_ok()
    {
        return;
    }
    if cur
        .inner()
        .park_state
        .compare_exchange(PARK_EMPTY, PARK_PARKED, Ordering::Relaxed, Ordering::Relaxed)
        .is_err()
    {
        let _ = cur.inner().park_state.swap(PARK_EMPTY, Ordering::Acquire);
        return;
    }
    loop {
        if cur.inner().park_state.load(Ordering::Acquire) == PARK_NOTIFIED {
            cur.inner().park_state.store(PARK_EMPTY, Ordering::Relaxed);
            return;
        }
        #[cfg(target_os = "linux")]
        unsafe {
            let _ = futex_wait(&cur.inner().park_state, PARK_PARKED, None);
        }
        #[cfg(not(target_os = "linux"))]
        {
            yield_now();
        }
        if cur
            .inner()
            .park_state
            .compare_exchange(PARK_NOTIFIED, PARK_EMPTY, Ordering::Acquire, Ordering::Relaxed)
            .is_ok()
        {
            return;
        }
    }
}

pub fn park_timeout(dur: Duration) {
    let cur = current();
    if cur
        .inner()
        .park_state
        .compare_exchange(PARK_NOTIFIED, PARK_EMPTY, Ordering::Acquire, Ordering::Relaxed)
        .is_ok()
    {
        return;
    }
    if dur.is_zero() {
        return;
    }
    if cur
        .inner()
        .park_state
        .compare_exchange(PARK_EMPTY, PARK_PARKED, Ordering::Relaxed, Ordering::Relaxed)
        .is_err()
    {
        let _ = cur.inner().park_state.swap(PARK_EMPTY, Ordering::Acquire);
        return;
    }
    let deadline = Instant::now().checked_add(dur);
    loop {
        if cur.inner().park_state.load(Ordering::Acquire) == PARK_NOTIFIED {
            cur.inner().park_state.store(PARK_EMPTY, Ordering::Relaxed);
            return;
        }
        let rem = match deadline {
            Some(d) => d.saturating_duration_since(Instant::now()),
            None => dur,
        };
        if rem.is_zero() {
            let _ = cur.inner().park_state.swap(PARK_EMPTY, Ordering::Acquire);
            return;
        }
        #[cfg(target_os = "linux")]
        {
            let ts = Timespec {
                tv_sec: i64::try_from(rem.as_secs()).unwrap_or(i64::MAX / 2),
                tv_nsec: rem.subsec_nanos() as i64,
            };
            let rc = unsafe { futex_wait(&cur.inner().park_state, PARK_PARKED, Some(&ts)) };
            if rc == -unix::ETIMEDOUT {
                let _ = cur.inner().park_state.swap(PARK_EMPTY, Ordering::Acquire);
                return;
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            yield_now();
        }
    }
}

pub fn sleep(dur: Duration) {
    if dur.is_zero() {
        return;
    }
    let mut req = Timespec {
        tv_sec: i64::try_from(dur.as_secs()).unwrap_or(i64::MAX / 2),
        tv_nsec: dur.subsec_nanos() as i64,
    };
    let mut rem = Timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    unsafe {
        while unix::nanosleep(&req, &mut rem) != 0 {
            if unix::errno() != unix::EINTR {
                break;
            }
            req = rem;
        }
    }
}

#[inline]
/// Sleeps for `ms` milliseconds.
#[deprecated(since = "1.6.0", note = "replaced by `std::thread::sleep`")]
pub fn sleep_ms(ms: u32) {
    sleep(Duration::from_millis(ms as u64))
}

/// Parks for at most `ms` milliseconds.
#[deprecated(since = "1.6.0", note = "replaced by `std::thread::park_timeout`")]
pub fn park_timeout_ms(ms: u32) {
    park_timeout(Duration::from_millis(ms as u64))
}

pub fn yield_now() {
    unsafe {
        let _ = unix::sched_yield();
    }
}

pub fn available_parallelism() -> io::Result<NonZeroUsize> {
    let n = unsafe { unix::sysconf(unix::_SC_NPROCESSORS_ONLN) };
    if n > 0 {
        Ok(unsafe { NonZeroUsize::new_unchecked(n as usize) })
    } else {
        Err(Error::last_os_error())
    }
}

#[inline]
pub fn panicking() -> bool {
    crate::panic::is_panicking()
}

pub struct Builder {
    name: Option<String>,
    stack_size: Option<usize>,
}

impl Builder {
    #[must_use]
    pub fn new() -> Builder {
        Builder {
            name: None,
            stack_size: None,
        }
    }

    #[must_use]
    pub fn name(mut self, name: String) -> Builder {
        self.name = Some(name);
        self
    }

    #[must_use]
    pub fn stack_size(mut self, size: usize) -> Builder {
        self.stack_size = Some(size);
        self
    }

    pub fn spawn<F, T>(self, f: F) -> io::Result<JoinHandle<T>>
    where
        F: FnOnce() -> T + Send + 'static,
        T: Send + 'static,
    {
        unsafe { self.spawn_unchecked_(f, None) }
    }

    /// Like `spawn`, for closures whose borrows the caller keeps alive until the thread ends.
    pub unsafe fn spawn_unchecked<F, T>(self, f: F) -> io::Result<JoinHandle<T>>
    where
        F: FnOnce() -> T,
        F: Send,
        T: Send,
    {
        let (inner, thread) = unsafe { self.spawn_unchecked_raw(f, None) }?;
        Ok(JoinHandle { inner: unsafe { core::mem::transmute(inner) }, thread })
    }

    pub fn spawn_scoped<'scope, 'env, F, T>(
        self,
        scope: &'scope Scope<'scope, 'env>,
        f: F,
    ) -> io::Result<ScopedJoinHandle<'scope, T>>
    where
        F: FnOnce() -> T + Send + 'scope,
        T: Send + 'scope,
    {
        let (inner, thread) = unsafe { self.spawn_unchecked_raw(f, Some(Arc::clone(scope.data()))) }?;
        Ok(ScopedJoinHandle { inner, thread })
    }

    unsafe fn spawn_unchecked_<F, T>(
        self,
        f: F,
        scope_data: Option<Arc<scoped::ScopeData>>,
    ) -> io::Result<JoinHandle<T>>
    where
        F: FnOnce() -> T + 'static,
        T: 'static,
    {
        let (inner, thread) = unsafe { self.spawn_unchecked_raw(f, scope_data) }?;
        Ok(JoinHandle { inner, thread })
    }

    unsafe fn spawn_unchecked_raw<'scope, F, T>(
        self,
        f: F,
        scope_data: Option<Arc<scoped::ScopeData>>,
    ) -> io::Result<(JoinInner<'scope, T>, Thread)>
    where
        F: FnOnce() -> T + 'scope,
        T: 'scope,
    {
        let Builder { name, stack_size } = self;
        if let Some(ref n) = name {
            assert!(!n.contains('\0'), "thread name may not contain interior null bytes");
        }
        let my_thread = Thread::new(alloc_thread_id(), name.map(Cow::Owned));
        let packet = Arc::new(Packet {
            scope: scope_data,
            result: Mutex::new(None),
            finished: AtomicBool::new(false),
        });

        // Balanced by `Packet::drop`, which runs once both the thread and its
        // join handle have released the packet (also when spawning fails).
        if let Some(ref sd) = packet.scope {
            sd.increment_num_running_threads(false);
        }

        struct StartArg<F, T> {
            f: F,
            packet: Arc<Packet<T>>,
            thread: Thread,
            capture: Option<Capture>,
        }

        extern "C" fn thread_start<F: FnOnce() -> T, T>(arg: *mut c_void) -> *mut c_void {
            // Before anything uses the allocator, which may ask for the current thread.
            set_current_thread(unsafe { (*(arg as *mut StartArg<F, T>)).thread.clone() });
            let boxed = unsafe { Box::from_raw(arg as *mut StartArg<F, T>) };
            let StartArg { f, packet, thread, capture } = Box::into_inner(boxed);

            #[cfg(target_os = "linux")]
            if let Some(name) = thread.name() {
                if let Ok(cname) = CString::new(name) {
                    let bytes = cname.as_bytes_with_nul();
                    if bytes.len() <= 16 {
                        unsafe {
                            let _ = unix::pthread_setname_np(unix::pthread_self(), cname.as_ptr());
                        }
                    } else {
                        let mut trunc = [0u8; 16];
                        trunc[..15].copy_from_slice(&bytes[..15]);
                        unsafe {
                            let _ = unix::pthread_setname_np(
                                unix::pthread_self(),
                                trunc.as_ptr() as *const crate::ffi::c_char,
                            );
                        }
                    }
                }
            }

            drop(thread);
            set_output_capture(capture);

            let res = crate::panic::catch_unwind(AssertUnwindSafe(f));
            *packet.result.lock().unwrap() = Some(res);
            packet.finished.store(true, Ordering::Release);
            // Release this thread's reference. If the join handle is already
            // gone this runs `Packet::drop`, which tells the scope (if any)
            // that the thread is done and whether its panic went unobserved.
            drop(packet);
            ptr::null_mut()
        }

        let start_arg = Box::new(StartArg {
            f,
            packet: Arc::clone(&packet),
            thread: my_thread.clone(),
            capture: {
                let capture = set_output_capture(None);
                set_output_capture(capture.clone());
                capture
            },
        });
        let raw_arg = Box::into_raw(start_arg);

        let mut tid: pthread_t = 0;
        let rc = unsafe {
            if let Some(sz) = stack_size {
                let mut attr: unix::PthreadAttr = core::mem::zeroed();
                let irc = unix::pthread_attr_init(&mut attr);
                if irc != 0 {
                    drop(Box::from_raw(raw_arg));
                    return Err(Error::from_raw_os_error(irc));
                }
                let src = unix::pthread_attr_setstacksize(&mut attr, sz.max(16 * 1024));
                let crc = if src == 0 {
                    unix::pthread_create(&mut tid, &attr, thread_start::<F, T>, raw_arg as *mut c_void)
                } else {
                    src
                };
                let _ = unix::pthread_attr_destroy(&mut attr);
                crc
            } else {
                unix::pthread_create(
                    &mut tid,
                    ptr::null(),
                    thread_start::<F, T>,
                    raw_arg as *mut c_void,
                )
            }
        };

        if rc != 0 {
            unsafe {
                drop(Box::from_raw(raw_arg));
            }
            return Err(Error::from_raw_os_error(rc));
        }

        Ok((
            JoinInner {
                native: Some(tid),
                packet,
                _scope: PhantomData,
                _t: PhantomData,
            },
            my_thread,
        ))
    }
}

impl Default for Builder {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for Builder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Builder")
            .field("name", &self.name)
            .field("stack_size", &self.stack_size)
            .finish()
    }
}

struct Packet<T> {
    scope: Option<Arc<scoped::ScopeData>>,
    result: Mutex<Option<Result<T>>>,
    finished: AtomicBool,
}

impl<T> Drop for Packet<T> {
    fn drop(&mut self) {
        let slot = match self.result.get_mut() {
            Ok(slot) => slot,
            Err(poisoned) => poisoned.into_inner(),
        };
        // A panic payload that is still here was never taken by `join`: for a
        // scoped thread that makes the scope itself panic.
        let unhandled_panic = matches!(slot, Some(Err(_)));
        // Drop the result before the scope is told the thread is done, since
        // dropping it may still use what it borrowed from the scope.
        if crate::panic::catch_unwind(AssertUnwindSafe(|| *slot = None)).is_err() {
            crate::process::abort();
        }
        if let Some(scope) = &self.scope {
            scope.decrement_num_running_threads(unhandled_panic);
        }
    }
}

pub(crate) struct JoinInner<'scope, T> {
    native: Option<pthread_t>,
    packet: Arc<Packet<T>>,
    _scope: PhantomData<&'scope ()>,
    _t: PhantomData<T>,
}

impl<T> JoinInner<'_, T> {
    pub(crate) fn is_finished(&self) -> bool {
        self.packet.finished.load(Ordering::Acquire)
    }

    pub(crate) fn join(mut self) -> Result<T> {
        if let Some(tid) = self.native.take() {
            let mut ret: *mut c_void = ptr::null_mut();
            let rc = unsafe { unix::pthread_join(tid, &mut ret) };
            assert_eq!(rc, 0, "pthread_join failed");
        }
        self.packet
            .result
            .lock()
            .unwrap()
            .take()
            .expect("thread finished without storing result")
    }
}

impl<T> Drop for JoinInner<'_, T> {
    fn drop(&mut self) {
        if let Some(tid) = self.native.take() {
            unsafe {
                let _ = unix::pthread_detach(tid);
            }
        }
    }
}

pub struct JoinHandle<T> {
    inner: JoinInner<'static, T>,
    thread: Thread,
}

impl<T> JoinHandle<T> {
    pub(crate) fn raw_handle(&self) -> pthread_t {
        self.inner.native.expect("the thread is not joined")
    }

    pub(crate) fn into_raw_handle(mut self) -> pthread_t {
        self.inner.native.take().expect("the thread is not joined")
    }

    #[inline]
    pub fn thread(&self) -> &Thread {
        &self.thread
    }

    #[inline]
    pub fn is_finished(&self) -> bool {
        self.inner.is_finished()
    }

    #[inline]
    pub fn join(self) -> Result<T> {
        self.inner.join()
    }

    #[inline]
    pub(crate) fn native_id(&self) -> pthread_t {
        self.inner.native.unwrap()
    }

    /// Gives up the handle: nothing joins or detaches the thread any more.
    #[inline]
    pub(crate) fn into_native_id(mut self) -> pthread_t {
        self.inner.native.take().unwrap()
    }
}

impl<T> fmt::Debug for JoinHandle<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("JoinHandle").finish_non_exhaustive()
    }
}

pub fn spawn<F, T>(f: F) -> JoinHandle<T>
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    Builder::new().spawn(f).expect("failed to spawn thread")
}

const _: () = {
    let _ = 0 as c_int;
    let _ = core::mem::size_of::<core::mem::ManuallyDrop<u8>>();
};

unsafe impl<T> Send for JoinHandle<T> {}
unsafe impl<T> Sync for JoinHandle<T> {}
impl<T> !core::panic::UnwindSafe for JoinHandle<T> {}
impl<T> !core::panic::RefUnwindSafe for JoinHandle<T> {}
