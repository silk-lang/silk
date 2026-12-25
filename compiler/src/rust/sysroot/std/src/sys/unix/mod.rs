#![allow(dead_code, non_camel_case_types)]

pub mod net;

use crate::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void};

pub const O_RDONLY: c_int = 0;
pub const O_WRONLY: c_int = 1;
pub const O_RDWR: c_int = 2;

#[cfg(target_os = "linux")]
pub const O_CREAT: c_int = 64;
#[cfg(target_os = "linux")]
pub const O_EXCL: c_int = 128;
#[cfg(target_os = "linux")]
pub const O_TRUNC: c_int = 512;
#[cfg(target_os = "linux")]
pub const O_APPEND: c_int = 1024;
#[cfg(target_os = "linux")]
pub const O_NONBLOCK: c_int = 2048;
#[cfg(target_os = "linux")]
pub const O_CLOEXEC: c_int = 524288;

#[cfg(target_os = "macos")]
pub const O_CREAT: c_int = 0x0200;
#[cfg(target_os = "macos")]
pub const O_EXCL: c_int = 0x0800;
#[cfg(target_os = "macos")]
pub const O_TRUNC: c_int = 0x0400;
#[cfg(target_os = "macos")]
pub const O_APPEND: c_int = 0x0008;
#[cfg(target_os = "macos")]
pub const O_NONBLOCK: c_int = 0x0004;
#[cfg(target_os = "macos")]
pub const O_CLOEXEC: c_int = 0x1000000;

pub const SEEK_SET: c_int = 0;
pub const SEEK_CUR: c_int = 1;
pub const SEEK_END: c_int = 2;

pub const STDIN_FILENO: c_int = 0;
pub const STDOUT_FILENO: c_int = 1;
pub const STDERR_FILENO: c_int = 2;

pub const F_SETFD: c_int = 2;
pub const F_GETFL: c_int = 3;
pub const F_SETFL: c_int = 4;
pub const FD_CLOEXEC: c_int = 1;
#[cfg(target_os = "linux")]
pub const F_DUPFD_CLOEXEC: c_int = 1030;
#[cfg(target_os = "macos")]
pub const F_DUPFD_CLOEXEC: c_int = 67;

pub const POLLIN: i16 = 0x0001;
pub const POLLOUT: i16 = 0x0004;
pub const POLLERR: i16 = 0x0008;
pub const POLLHUP: i16 = 0x0010;
pub const POLLNVAL: i16 = 0x0020;

pub const S_IFMT: u32 = 0xF000;
pub const S_IFIFO: u32 = 0x1000;
pub const S_IFCHR: u32 = 0x2000;
pub const S_IFDIR: u32 = 0x4000;
pub const S_IFBLK: u32 = 0x6000;
pub const S_IFREG: u32 = 0x8000;
pub const S_IFLNK: u32 = 0xA000;
pub const S_IFSOCK: u32 = 0xC000;

pub const DT_UNKNOWN: u8 = 0;
pub const DT_FIFO: u8 = 1;
pub const DT_CHR: u8 = 2;
pub const DT_DIR: u8 = 4;
pub const DT_BLK: u8 = 6;
pub const DT_REG: u8 = 8;
pub const DT_LNK: u8 = 10;
pub const DT_SOCK: u8 = 12;

pub const SIGKILL: c_int = 9;
pub const SIGTERM: c_int = 15;
#[cfg(target_os = "linux")]
pub const UTIME_OMIT: i64 = 0x3fff_fffe;
#[cfg(target_os = "macos")]
pub const UTIME_OMIT: i64 = -2;
pub const SIGPIPE: c_int = 13;
pub const SIG_DFL: usize = 0;
pub const SIG_IGN: usize = 1;
pub const WNOHANG: c_int = 1;

#[cfg(target_os = "linux")]
pub const CLOCK_REALTIME: c_int = 0;
#[cfg(target_os = "linux")]
pub const CLOCK_MONOTONIC: c_int = 1;
#[cfg(target_os = "macos")]
pub const CLOCK_REALTIME: c_int = 0;
#[cfg(target_os = "macos")]
pub const CLOCK_MONOTONIC: c_int = 6;

#[cfg(target_os = "linux")]
pub const _SC_NPROCESSORS_ONLN: c_int = 84;
#[cfg(target_os = "macos")]
pub const _SC_NPROCESSORS_ONLN: c_int = 58;

#[cfg(target_os = "linux")]
pub mod errno_consts {
    use crate::ffi::c_int;
    pub const EPERM: c_int = 1;
    pub const ENOENT: c_int = 2;
    pub const ESRCH: c_int = 3;
    pub const EINTR: c_int = 4;
    pub const ECHILD: c_int = 10;
    pub const EAGAIN: c_int = 11;
    pub const EWOULDBLOCK: c_int = 11;
    pub const ENOMEM: c_int = 12;
    pub const EACCES: c_int = 13;
    pub const EBUSY: c_int = 16;
    pub const EEXIST: c_int = 17;
    pub const EXDEV: c_int = 18;
    pub const ENOTDIR: c_int = 20;
    pub const EISDIR: c_int = 21;
    pub const EINVAL: c_int = 22;
    pub const EMFILE: c_int = 24;
    pub const ESPIPE: c_int = 29;
    pub const EPIPE: c_int = 32;
    pub const ERANGE: c_int = 34;
    pub const ENAMETOOLONG: c_int = 36;
    pub const ENOTEMPTY: c_int = 39;
    pub const ELOOP: c_int = 40;
    pub const EBADF: c_int = 9;
    pub const EOPNOTSUPP: c_int = 95;
    pub const EADDRINUSE: c_int = 98;
    pub const EADDRNOTAVAIL: c_int = 99;
    pub const ECONNABORTED: c_int = 103;
    pub const ECONNRESET: c_int = 104;
    pub const ENOTCONN: c_int = 107;
    pub const ETIMEDOUT: c_int = 110;
    pub const ECONNREFUSED: c_int = 111;
    pub const E2BIG: c_int = 7;
    pub const EDEADLK: c_int = 35;
    pub const EDQUOT: c_int = 122;
    pub const EFBIG: c_int = 27;
    pub const EHOSTUNREACH: c_int = 113;
    pub const ENOSPC: c_int = 28;
    pub const EMLINK: c_int = 31;
    pub const ENETDOWN: c_int = 100;
    pub const ENETUNREACH: c_int = 101;
    pub const EROFS: c_int = 30;
    pub const ESTALE: c_int = 116;
    pub const ETXTBSY: c_int = 26;
    pub const EINPROGRESS: c_int = 115;
    pub const ENFILE: c_int = 23;
    pub const EIO: c_int = 5;
    pub const ENOSYS: c_int = 38;
}

#[cfg(target_os = "macos")]
pub mod errno_consts {
    use crate::ffi::c_int;
    pub const EPERM: c_int = 1;
    pub const ENOENT: c_int = 2;
    pub const ESRCH: c_int = 3;
    pub const EINTR: c_int = 4;
    pub const EBADF: c_int = 9;
    pub const ECHILD: c_int = 10;
    pub const ENOMEM: c_int = 12;
    pub const EACCES: c_int = 13;
    pub const EBUSY: c_int = 16;
    pub const EEXIST: c_int = 17;
    pub const EXDEV: c_int = 18;
    pub const ENOTDIR: c_int = 20;
    pub const EISDIR: c_int = 21;
    pub const EINVAL: c_int = 22;
    pub const EMFILE: c_int = 24;
    pub const ESPIPE: c_int = 29;
    pub const EPIPE: c_int = 32;
    pub const ERANGE: c_int = 34;
    pub const EAGAIN: c_int = 35;
    pub const EWOULDBLOCK: c_int = 35;
    pub const EOPNOTSUPP: c_int = 45;
    pub const EADDRINUSE: c_int = 48;
    pub const EADDRNOTAVAIL: c_int = 49;
    pub const ECONNABORTED: c_int = 53;
    pub const ECONNRESET: c_int = 54;
    pub const ENOTCONN: c_int = 57;
    pub const ETIMEDOUT: c_int = 60;
    pub const ECONNREFUSED: c_int = 61;
    pub const ELOOP: c_int = 62;
    pub const ENAMETOOLONG: c_int = 63;
    pub const ENOTEMPTY: c_int = 66;
    pub const E2BIG: c_int = 7;
    pub const EDEADLK: c_int = 11;
    pub const EDQUOT: c_int = 69;
    pub const EFBIG: c_int = 27;
    pub const EHOSTUNREACH: c_int = 65;
    pub const ENOSPC: c_int = 28;
    pub const EMLINK: c_int = 31;
    pub const ENETDOWN: c_int = 50;
    pub const ENETUNREACH: c_int = 51;
    pub const EROFS: c_int = 30;
    pub const ESTALE: c_int = 70;
    pub const ETXTBSY: c_int = 26;
    pub const EINPROGRESS: c_int = 36;
    pub const ENFILE: c_int = 23;
    pub const EIO: c_int = 5;
    pub const ENOSYS: c_int = 78;
}

pub use errno_consts::*;

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub const SYS_FUTEX: c_long = 202;
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
pub const SYS_FUTEX: c_long = 98;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub const SYS_GETTID: c_long = 186;
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
pub const SYS_GETTID: c_long = 178;
pub const FUTEX_WAIT_PRIVATE: usize = 128;
pub const FUTEX_WAKE_PRIVATE: usize = 129;

#[repr(C)]
#[derive(Copy, Clone)]
pub struct Timespec {
    pub tv_sec: i64,
    pub tv_nsec: i64,
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct PollFd {
    pub fd: c_int,
    pub events: i16,
    pub revents: i16,
}

pub type pthread_t = c_ulong;
pub type pthread_key_t = c_uint;

#[cfg(target_os = "linux")]
#[repr(C)]
pub struct PthreadAttr {
    pub raw: [u64; 7],
}
#[cfg(target_os = "macos")]
#[repr(C)]
pub struct PthreadAttr {
    pub raw: [u64; 8],
}

#[cfg(target_os = "linux")]
#[repr(C)]
pub struct PthreadMutex {
    pub raw: [u64; 5],
}
#[cfg(target_os = "linux")]
#[repr(C)]
pub struct PthreadCond {
    pub raw: [u64; 6],
}
#[cfg(target_os = "linux")]
#[repr(C)]
pub struct PthreadRwlock {
    pub raw: [u64; 7],
}

#[cfg(target_os = "macos")]
#[repr(C)]
pub struct PthreadMutex {
    pub sig: i64,
    pub opaque: [u8; 56],
}
#[cfg(target_os = "macos")]
#[repr(C)]
pub struct PthreadCond {
    pub sig: i64,
    pub opaque: [u8; 40],
}
#[cfg(target_os = "macos")]
#[repr(C)]
pub struct PthreadRwlock {
    pub sig: i64,
    pub opaque: [u8; 192],
}

#[cfg(target_os = "linux")]
impl PthreadMutex {
    pub const fn new() -> Self {
        Self { raw: [0; 5] }
    }
}
#[cfg(target_os = "macos")]
impl PthreadMutex {
    pub const fn new() -> Self {
        Self {
            sig: 0x32AAABA7,
            opaque: [0; 56],
        }
    }
}

#[cfg(target_os = "linux")]
impl PthreadCond {
    pub const fn new() -> Self {
        Self { raw: [0; 6] }
    }
}
#[cfg(target_os = "macos")]
impl PthreadCond {
    pub const fn new() -> Self {
        Self {
            sig: 0x3CB0B1BB,
            opaque: [0; 40],
        }
    }
}

#[cfg(target_os = "linux")]
impl PthreadRwlock {
    pub const fn new() -> Self {
        Self { raw: [0; 7] }
    }
}
#[cfg(target_os = "macos")]
impl PthreadRwlock {
    pub const fn new() -> Self {
        Self {
            sig: 0x2DA8B3B4,
            opaque: [0; 192],
        }
    }
}

extern "C" {
    #[cfg(target_os = "linux")]
    pub fn __errno_location() -> *mut c_int;
    #[cfg(target_os = "macos")]
    pub fn __error() -> *mut c_int;

    #[cfg(target_os = "linux")]
    pub static mut environ: *const *const c_char;
    #[cfg(target_os = "macos")]
    pub fn _NSGetEnviron() -> *mut *const *const c_char;
    #[cfg(target_os = "macos")]
    pub fn _NSGetExecutablePath(buf: *mut c_char, bufsize: *mut u32) -> c_int;

    pub fn open(path: *const c_char, flags: c_int, ...) -> c_int;
    pub fn read(fd: c_int, buf: *mut c_void, count: usize) -> isize;
    pub fn write(fd: c_int, buf: *const c_void, count: usize) -> isize;
    pub fn readv(fd: c_int, bufs: *const c_void, count: c_int) -> isize;
    pub fn writev(fd: c_int, bufs: *const c_void, count: c_int) -> isize;
    pub fn pread(fd: c_int, buf: *mut c_void, count: usize, offset: i64) -> isize;
    pub fn pwrite(fd: c_int, buf: *const c_void, count: usize, offset: i64) -> isize;
    pub fn close(fd: c_int) -> c_int;
    pub fn lseek(fd: c_int, offset: i64, whence: c_int) -> i64;
    pub fn fsync(fd: c_int) -> c_int;
    pub fn fdatasync(fd: c_int) -> c_int;
    pub fn ftruncate(fd: c_int, length: i64) -> c_int;
    pub fn fcntl(fd: c_int, cmd: c_int, ...) -> c_int;
    pub fn isatty(fd: c_int) -> c_int;
    pub fn poll(fds: *mut PollFd, nfds: c_ulong, timeout: c_int) -> c_int;
    pub fn pipe(fds: *mut c_int) -> c_int;
    pub fn dup(oldfd: c_int) -> c_int;
    pub fn dup2(oldfd: c_int, newfd: c_int) -> c_int;

    pub fn stat(path: *const c_char, buf: *mut c_void) -> c_int;
    pub fn lstat(path: *const c_char, buf: *mut c_void) -> c_int;
    pub fn fstat(fd: c_int, buf: *mut c_void) -> c_int;
    pub fn mkdir(path: *const c_char, mode: u32) -> c_int;
    pub fn rmdir(path: *const c_char) -> c_int;
    pub fn unlink(path: *const c_char) -> c_int;
    pub fn rename(old: *const c_char, new: *const c_char) -> c_int;
    pub fn chmod(path: *const c_char, mode: u32) -> c_int;
    pub fn link(oldpath: *const c_char, newpath: *const c_char) -> c_int;
    pub fn symlink(target: *const c_char, linkpath: *const c_char) -> c_int;
    pub fn readlink(path: *const c_char, buf: *mut c_char, bufsiz: usize) -> isize;
    pub fn realpath(path: *const c_char, resolved: *mut c_char) -> *mut c_char;
    pub fn opendir(name: *const c_char) -> *mut c_void;
    pub fn readdir(dirp: *mut c_void) -> *const u8;
    pub fn closedir(dirp: *mut c_void) -> c_int;

    pub fn getcwd(buf: *mut c_char, size: usize) -> *mut c_char;
    pub fn chdir(path: *const c_char) -> c_int;
    pub fn getenv(name: *const c_char) -> *const c_char;
    pub fn setenv(name: *const c_char, value: *const c_char, overwrite: c_int) -> c_int;
    pub fn unsetenv(name: *const c_char) -> c_int;

    pub fn fork() -> c_int;
    pub fn execvp(file: *const c_char, argv: *const *const c_char) -> c_int;
    pub fn execve(
        pathname: *const c_char,
        argv: *const *const c_char,
        envp: *const *const c_char,
    ) -> c_int;
    pub fn waitpid(pid: c_int, status: *mut c_int, options: c_int) -> c_int;
    pub fn kill(pid: c_int, sig: c_int) -> c_int;
    pub fn signal(sig: c_int, handler: usize) -> usize;
    pub fn getppid() -> c_int;
    #[cfg(target_os = "linux")]
    pub fn statx(dir: c_int, path: *const c_char, flags: c_int, mask: u32, out: *mut c_void) -> c_int;
    pub fn getuid() -> u32;
    fn getpwuid_r(uid: u32, record: *mut Passwd, buf: *mut c_char, len: usize, result: *mut *mut Passwd) -> c_int;
    pub fn setgroups(count: usize, groups: *const u32) -> c_int;
    pub fn setuid(uid: u32) -> c_int;
    pub fn setgid(gid: u32) -> c_int;
    pub fn setpgid(pid: c_int, pgid: c_int) -> c_int;
    pub fn chown(path: *const c_char, uid: u32, gid: u32) -> c_int;
    pub fn lchown(path: *const c_char, uid: u32, gid: u32) -> c_int;
    pub fn fchown(fd: c_int, uid: u32, gid: u32) -> c_int;
    pub fn chroot(path: *const c_char) -> c_int;
    pub fn fchmod(fd: c_int, mode: u32) -> c_int;
    pub fn flock(fd: c_int, operation: c_int) -> c_int;
    pub fn futimens(fd: c_int, times: *const Timespec) -> c_int;
    pub fn utimensat(dir: c_int, path: *const c_char, times: *const Timespec, flags: c_int) -> c_int;
    pub fn getpid() -> c_int;
    pub fn exit(status: c_int) -> !;
    pub fn _exit(status: c_int) -> !;
    pub fn abort() -> !;

    pub fn clock_gettime(clk_id: c_int, tp: *mut Timespec) -> c_int;
    pub fn nanosleep(req: *const Timespec, rem: *mut Timespec) -> c_int;
    pub fn sched_yield() -> c_int;
    pub fn sysconf(name: c_int) -> c_long;
    pub fn free(ptr: *mut c_void);
    pub fn strlen(s: *const c_char) -> usize;
    #[cfg(target_os = "linux")]
    #[link_name = "__xpg_strerror_r"]
    pub fn strerror_r(errnum: c_int, buf: *mut c_char, buflen: usize) -> c_int;
    #[cfg(target_os = "macos")]
    pub fn strerror_r(errnum: c_int, buf: *mut c_char, buflen: usize) -> c_int;

    pub fn pthread_create(
        thread: *mut pthread_t,
        attr: *const PthreadAttr,
        start_routine: extern "C" fn(*mut c_void) -> *mut c_void,
        arg: *mut c_void,
    ) -> c_int;
    pub fn pthread_join(thread: pthread_t, retval: *mut *mut c_void) -> c_int;
    pub fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    pub fn pthread_detach(thread: pthread_t) -> c_int;
    pub fn pthread_self() -> pthread_t;
    pub fn pthread_attr_init(attr: *mut PthreadAttr) -> c_int;
    pub fn pthread_attr_setstacksize(attr: *mut PthreadAttr, stacksize: usize) -> c_int;
    pub fn pthread_attr_destroy(attr: *mut PthreadAttr) -> c_int;
    #[cfg(target_os = "linux")]
    pub fn pthread_setname_np(thread: pthread_t, name: *const c_char) -> c_int;
    #[cfg(target_os = "macos")]
    pub fn pthread_setname_np(name: *const c_char) -> c_int;

    pub fn pthread_key_create(
        key: *mut pthread_key_t,
        destructor: Option<unsafe extern "C" fn(*mut c_void)>,
    ) -> c_int;
    pub fn pthread_key_delete(key: pthread_key_t) -> c_int;
    pub fn pthread_getspecific(key: pthread_key_t) -> *mut c_void;
    pub fn pthread_setspecific(key: pthread_key_t, value: *const c_void) -> c_int;

    pub fn pthread_mutex_init(mutex: *mut PthreadMutex, attr: *const c_void) -> c_int;
    pub fn pthread_mutex_destroy(mutex: *mut PthreadMutex) -> c_int;
    pub fn pthread_mutex_lock(mutex: *mut PthreadMutex) -> c_int;
    pub fn pthread_mutex_trylock(mutex: *mut PthreadMutex) -> c_int;
    pub fn pthread_mutex_unlock(mutex: *mut PthreadMutex) -> c_int;

    pub fn pthread_cond_init(cond: *mut PthreadCond, attr: *const c_void) -> c_int;
    pub fn pthread_cond_destroy(cond: *mut PthreadCond) -> c_int;
    pub fn pthread_cond_wait(cond: *mut PthreadCond, mutex: *mut PthreadMutex) -> c_int;
    pub fn pthread_cond_timedwait(
        cond: *mut PthreadCond,
        mutex: *mut PthreadMutex,
        abstime: *const Timespec,
    ) -> c_int;
    pub fn pthread_cond_signal(cond: *mut PthreadCond) -> c_int;
    pub fn pthread_cond_broadcast(cond: *mut PthreadCond) -> c_int;

    pub fn pthread_rwlock_init(rwlock: *mut PthreadRwlock, attr: *const c_void) -> c_int;
    pub fn pthread_rwlock_destroy(rwlock: *mut PthreadRwlock) -> c_int;
    pub fn pthread_rwlock_rdlock(rwlock: *mut PthreadRwlock) -> c_int;
    pub fn pthread_rwlock_tryrdlock(rwlock: *mut PthreadRwlock) -> c_int;
    pub fn pthread_rwlock_wrlock(rwlock: *mut PthreadRwlock) -> c_int;
    pub fn pthread_rwlock_trywrlock(rwlock: *mut PthreadRwlock) -> c_int;
    pub fn pthread_rwlock_unlock(rwlock: *mut PthreadRwlock) -> c_int;

    #[cfg(target_os = "linux")]
    pub fn syscall(num: c_long, ...) -> c_long;
    #[cfg(target_os = "macos")]
    pub fn pthread_threadid_np(thread: pthread_t, thread_id: *mut u64) -> c_int;
}

#[inline]
pub fn errno() -> c_int {
    unsafe {
        #[cfg(target_os = "linux")]
        {
            *__errno_location()
        }
        #[cfg(target_os = "macos")]
        {
            *__error()
        }
    }
}

#[inline]
pub fn set_errno(val: c_int) {
    unsafe {
        #[cfg(target_os = "linux")]
        {
            *__errno_location() = val;
        }
        #[cfg(target_os = "macos")]
        {
            *__error() = val;
        }
    }
}

pub unsafe fn c_environ() -> *const *const c_char {
    unsafe {
        #[cfg(target_os = "linux")]
        {
            environ
        }
        #[cfg(target_os = "macos")]
        {
            *_NSGetEnviron()
        }
    }
}

#[inline]
pub unsafe fn futex_wait(addr: &core::sync::atomic::AtomicU32, expected: u32, timeout: Option<&Timespec>) -> c_int {
    #[cfg(target_os = "linux")]
    unsafe {
        let ts_ptr = match timeout {
            Some(ts) => ts as *const Timespec as usize,
            None => 0usize,
        };
        let rc = syscall(
            SYS_FUTEX,
            addr as *const core::sync::atomic::AtomicU32 as usize,
            FUTEX_WAIT_PRIVATE,
            expected as usize,
            ts_ptr,
            0usize,
            0usize,
        );
        if rc == 0 {
            0
        } else {
            -errno()
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (addr, expected, timeout);
        -EINVAL
    }
}

#[inline]
pub unsafe fn futex_wake_one(addr: &core::sync::atomic::AtomicU32) -> c_int {
    #[cfg(target_os = "linux")]
    unsafe {
        syscall(
            SYS_FUTEX,
            addr as *const core::sync::atomic::AtomicU32 as usize,
            FUTEX_WAKE_PRIVATE,
            1usize,
            0usize,
            0usize,
            0usize,
        ) as c_int
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = addr;
        0
    }
}

#[inline]
pub unsafe fn futex_wake_all(addr: &core::sync::atomic::AtomicU32) -> c_int {
    #[cfg(target_os = "linux")]
    unsafe {
        syscall(
            SYS_FUTEX,
            addr as *const core::sync::atomic::AtomicU32 as usize,
            FUTEX_WAKE_PRIVATE,
            i32::MAX as usize,
            0usize,
            0usize,
            0usize,
        ) as c_int
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = addr;
        0
    }
}

/// The record of a user.
#[repr(C)]
struct Passwd {
    name: *const c_char,
    password: *const c_char,
    uid: u32,
    gid: u32,
    #[cfg(target_os = "macos")]
    change: i64,
    #[cfg(target_os = "macos")]
    class: *const c_char,
    gecos: *const c_char,
    dir: *const c_char,
    shell: *const c_char,
    #[cfg(target_os = "macos")]
    expire: i64,
}

/// The home directory in the record of the user `uid`.
pub unsafe fn home_of(uid: u32) -> Option<alloc_crate::ffi::CString> {
    let mut buf = alloc_crate::vec![0u8; 1024];
    loop {
        let mut record = core::mem::MaybeUninit::<Passwd>::uninit();
        let mut result = core::ptr::null_mut();
        let out = buf.as_mut_ptr() as *mut c_char;
        let code = unsafe { getpwuid_r(uid, record.as_mut_ptr(), out, buf.len(), &mut result) };
        if code == ERANGE && buf.len() < 1 << 20 {
            let len = buf.len() * 2;
            buf.resize(len, 0);
        } else if code != 0 || result.is_null() {
            return None;
        } else {
            return Some(alloc_crate::ffi::CString::from(unsafe { core::ffi::CStr::from_ptr((*result).dir) }));
        }
    }
}
