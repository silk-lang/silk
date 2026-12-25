//! Sockets on top of the C library.

use alloc_crate::vec::Vec;
use core::mem;
use core::net::{Ipv4Addr, Ipv6Addr, SocketAddr, SocketAddrV4, SocketAddrV6};
use core::ptr;
use core::time::Duration;

use super::{errno, F_DUPFD_CLOEXEC, F_SETFD, FD_CLOEXEC, EINPROGRESS, EINTR, POLLERR, POLLHUP, POLLOUT};
use crate::ffi::{c_char, c_int, c_void, CStr};
use crate::io::{Error, ErrorKind, Result};
use crate::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};

pub const AF_UNIX: c_int = 1;
pub const AF_INET: c_int = 2;
pub const SOCK_STREAM: c_int = 1;
pub const SOCK_DGRAM: c_int = 2;
pub const IPPROTO_IP: c_int = 0;
pub const IPPROTO_TCP: c_int = 6;
pub const IPPROTO_IPV6: c_int = 41;
pub const TCP_NODELAY: c_int = 1;
pub const MSG_PEEK: c_int = 2;

#[cfg(target_os = "linux")]
mod consts {
    use crate::ffi::c_int;
    pub const AF_INET6: c_int = 10;
    pub const SOL_SOCKET: c_int = 1;
    pub const SO_REUSEADDR: c_int = 2;
    pub const SO_ERROR: c_int = 4;
    pub const SO_BROADCAST: c_int = 6;
    pub const SO_RCVTIMEO: c_int = 20;
    pub const SO_SNDTIMEO: c_int = 21;
    pub const IP_TTL: c_int = 2;
    pub const IP_MULTICAST_TTL: c_int = 33;
    pub const IP_MULTICAST_LOOP: c_int = 34;
    pub const IP_ADD_MEMBERSHIP: c_int = 35;
    pub const IP_DROP_MEMBERSHIP: c_int = 36;
    pub const IPV6_MULTICAST_LOOP: c_int = 19;
    pub const IPV6_ADD_MEMBERSHIP: c_int = 20;
    pub const IPV6_DROP_MEMBERSHIP: c_int = 21;
    pub const IPV6_V6ONLY: c_int = 26;
    pub const MSG_NOSIGNAL: c_int = 0x4000;
    pub const FIONBIO: u64 = 0x5421;
}
#[cfg(target_os = "macos")]
mod consts {
    use crate::ffi::c_int;
    pub const AF_INET6: c_int = 30;
    pub const SOL_SOCKET: c_int = 0xffff;
    pub const SO_REUSEADDR: c_int = 0x0004;
    pub const SO_ERROR: c_int = 0x1007;
    pub const SO_BROADCAST: c_int = 0x0020;
    pub const SO_RCVTIMEO: c_int = 0x1006;
    pub const SO_SNDTIMEO: c_int = 0x1005;
    pub const IP_TTL: c_int = 4;
    pub const IP_MULTICAST_TTL: c_int = 10;
    pub const IP_MULTICAST_LOOP: c_int = 11;
    pub const IP_ADD_MEMBERSHIP: c_int = 12;
    pub const IP_DROP_MEMBERSHIP: c_int = 13;
    pub const IPV6_MULTICAST_LOOP: c_int = 11;
    pub const IPV6_ADD_MEMBERSHIP: c_int = 12;
    pub const IPV6_DROP_MEMBERSHIP: c_int = 13;
    pub const IPV6_V6ONLY: c_int = 27;
    pub const MSG_NOSIGNAL: c_int = 0;
    pub const FIONBIO: u64 = 0x8004667e;
}
pub use consts::*;

/// The size of the largest socket address.
pub const STORAGE: usize = 128;

/// Room for any socket address.
#[repr(C, align(8))]
#[derive(Copy, Clone)]
pub struct Storage {
    pub bytes: [u8; STORAGE],
}

#[repr(C)]
#[cfg_attr(target_os = "macos", allow(dead_code))]
struct Timeval {
    sec: i64,
    #[cfg(target_os = "linux")]
    usec: i64,
    #[cfg(target_os = "macos")]
    usec: i32,
}

#[repr(C)]
struct AddrInfo {
    flags: c_int,
    family: c_int,
    socktype: c_int,
    protocol: c_int,
    addrlen: u32,
    #[cfg(target_os = "linux")]
    addr: *const u8,
    canonname: *const c_char,
    #[cfg(target_os = "macos")]
    addr: *const u8,
    next: *mut AddrInfo,
}

extern "C" {
    fn socket(domain: c_int, ty: c_int, protocol: c_int) -> c_int;
    fn socketpair(domain: c_int, ty: c_int, protocol: c_int, fds: *mut c_int) -> c_int;
    pub fn connect(fd: c_int, addr: *const u8, len: u32) -> c_int;
    pub fn bind(fd: c_int, addr: *const u8, len: u32) -> c_int;
    pub fn listen(fd: c_int, backlog: c_int) -> c_int;
    fn accept(fd: c_int, addr: *mut u8, len: *mut u32) -> c_int;
    pub fn getsockname(fd: c_int, addr: *mut u8, len: *mut u32) -> c_int;
    pub fn getpeername(fd: c_int, addr: *mut u8, len: *mut u32) -> c_int;
    fn setsockopt(fd: c_int, level: c_int, name: c_int, value: *const c_void, len: u32) -> c_int;
    fn getsockopt(fd: c_int, level: c_int, name: c_int, value: *mut c_void, len: *mut u32) -> c_int;
    fn send(fd: c_int, buf: *const c_void, len: usize, flags: c_int) -> isize;
    fn recv(fd: c_int, buf: *mut c_void, len: usize, flags: c_int) -> isize;
    fn sendto(fd: c_int, buf: *const c_void, len: usize, flags: c_int, addr: *const u8, addr_len: u32) -> isize;
    fn recvfrom(fd: c_int, buf: *mut c_void, len: usize, flags: c_int, addr: *mut u8, addr_len: *mut u32) -> isize;
    fn shutdown(fd: c_int, how: c_int) -> c_int;
    fn ioctl(fd: c_int, request: u64, ...) -> c_int;
    fn getaddrinfo(node: *const c_char, service: *const c_char, hints: *const AddrInfo, res: *mut *mut AddrInfo)
        -> c_int;
    fn freeaddrinfo(res: *mut AddrInfo);
    fn gai_strerror(code: c_int) -> *const c_char;
}

/// The error of a C function that returned a negative number.
pub fn check(result: c_int) -> Result<c_int> {
    if result < 0 { Err(Error::last_os_error()) } else { Ok(result) }
}

fn check_len(result: isize) -> Result<usize> {
    if result < 0 { Err(Error::last_os_error()) } else { Ok(result as usize) }
}

/// Calls `f` again as long as a signal interrupts it.
fn retry(mut f: impl FnMut() -> c_int) -> Result<c_int> {
    loop {
        match check(f()) {
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            result => return result,
        }
    }
}

/// The C form of an internet address and its length.
pub fn encode(addr: &SocketAddr) -> (Storage, u32) {
    let mut out = Storage { bytes: [0; STORAGE] };
    let (family, len) = match addr {
        SocketAddr::V4(a) => {
            out.bytes[4..8].copy_from_slice(&a.ip().octets());
            (AF_INET, 16)
        }
        SocketAddr::V6(a) => {
            out.bytes[4..8].copy_from_slice(&a.flowinfo().to_ne_bytes());
            out.bytes[8..24].copy_from_slice(&a.ip().octets());
            out.bytes[24..28].copy_from_slice(&a.scope_id().to_ne_bytes());
            (AF_INET6, 28)
        }
    };
    #[cfg(target_os = "linux")]
    out.bytes[..2].copy_from_slice(&(family as u16).to_ne_bytes());
    #[cfg(target_os = "macos")]
    {
        out.bytes[0] = len as u8;
        out.bytes[1] = family as u8;
    }
    out.bytes[2..4].copy_from_slice(&addr.port().to_be_bytes());
    (out, len)
}

/// The address family of a C address.
pub fn family_of(bytes: &[u8]) -> c_int {
    #[cfg(target_os = "linux")]
    return u16::from_ne_bytes([bytes[0], bytes[1]]) as c_int;
    #[cfg(target_os = "macos")]
    return bytes[1] as c_int;
}

/// The internet address with the C form `bytes`.
pub fn decode(bytes: &[u8]) -> Result<SocketAddr> {
    let port = u16::from_be_bytes([bytes[2], bytes[3]]);
    match family_of(bytes) {
        AF_INET => {
            Ok(SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::new(bytes[4], bytes[5], bytes[6], bytes[7]), port)))
        }
        AF_INET6 => {
            let mut ip = [0; 16];
            ip.copy_from_slice(&bytes[8..24]);
            let word = |at: usize| u32::from_ne_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
            Ok(SocketAddr::V6(SocketAddrV6::new(Ipv6Addr::from(ip), port, word(4), word(24))))
        }
        _ => Err(Error::new_const(ErrorKind::InvalidInput, "invalid argument")),
    }
}

/// The addresses of a host name.
pub fn lookup(host: &CStr, port: u16) -> Result<Vec<SocketAddr>> {
    let mut found = Vec::new();
    unsafe {
        let mut hints: AddrInfo = mem::zeroed();
        hints.socktype = SOCK_STREAM;
        let mut list = ptr::null_mut();
        let code = getaddrinfo(host.as_ptr(), ptr::null(), &hints, &mut list);
        if code != 0 {
            #[cfg(target_os = "linux")]
            const EAI_SYSTEM: c_int = -11;
            #[cfg(target_os = "macos")]
            const EAI_SYSTEM: c_int = 11;
            if code == EAI_SYSTEM {
                return Err(Error::last_os_error());
            }
            let detail = CStr::from_ptr(gai_strerror(code)).to_string_lossy();
            let text = alloc_crate::format!("failed to lookup address information: {detail}");
            return Err(Error::new(ErrorKind::Uncategorized, text));
        }
        let mut at = list;
        while !at.is_null() {
            let info = &*at;
            let bytes = core::slice::from_raw_parts(info.addr, info.addrlen as usize);
            if let Ok(mut addr) = decode(bytes) {
                addr.set_port(port);
                found.push(addr);
            }
            at = info.next;
        }
        freeaddrinfo(list);
    }
    Ok(found)
}

/// An open socket.
pub struct Socket(OwnedFd);

impl Socket {
    pub fn new(family: c_int, kind: c_int) -> Result<Socket> {
        Ok(Socket::owned(check(unsafe { socket(family, kind, 0) })?))
    }

    /// Two sockets that are connected to each other.
    pub fn pair(family: c_int, kind: c_int) -> Result<(Socket, Socket)> {
        let mut fds = [0; 2];
        check(unsafe { socketpair(family, kind, 0, fds.as_mut_ptr()) })?;
        Ok((Socket::owned(fds[0]), Socket::owned(fds[1])))
    }

    /// Takes the new descriptor `fd`, which programs that are started must not get.
    fn owned(fd: c_int) -> Socket {
        unsafe {
            let _ = super::fcntl(fd, F_SETFD, FD_CLOEXEC);
            Socket(OwnedFd::from_raw_fd(fd))
        }
    }

    pub fn from_fd(fd: OwnedFd) -> Socket {
        Socket(fd)
    }

    pub fn into_fd(self) -> OwnedFd {
        self.0
    }

    pub fn raw(&self) -> RawFd {
        self.0.as_raw_fd()
    }

    pub fn duplicate(&self) -> Result<Socket> {
        let fd = check(unsafe { super::fcntl(self.raw(), F_DUPFD_CLOEXEC, 3) })?;
        Ok(Socket(unsafe { OwnedFd::from_raw_fd(fd) }))
    }

    pub fn connect(&self, addr: *const u8, len: u32) -> Result<()> {
        match check(unsafe { connect(self.raw(), addr, len) }) {
            // The connection is made in the background after a signal.
            Err(e) if e.kind() == ErrorKind::Interrupted => self.wait_connected(None),
            result => result.map(drop),
        }
    }

    pub fn connect_timeout(&self, addr: &SocketAddr, timeout: Duration) -> Result<()> {
        if timeout.is_zero() {
            return Err(Error::new_const(ErrorKind::InvalidInput, "cannot set a 0 duration timeout"));
        }
        let (storage, len) = encode(addr);
        self.set_nonblocking(true)?;
        let result = check(unsafe { connect(self.raw(), storage.bytes.as_ptr(), len) });
        self.set_nonblocking(false)?;
        match result {
            Err(e) if e.raw_os_error() == Some(EINPROGRESS) => self.wait_connected(Some(timeout)),
            result => result.map(drop),
        }
    }

    fn wait_connected(&self, timeout: Option<Duration>) -> Result<()> {
        let start = crate::time::Instant::now();
        loop {
            let wait = match timeout {
                None => -1,
                Some(limit) => {
                    let Some(left) = limit.checked_sub(start.elapsed()) else {
                        return Err(Error::new_const(ErrorKind::TimedOut, "connection timed out"));
                    };
                    // Never zero, which would not wait.
                    (left.as_millis() as c_int).max(1)
                }
            };
            let mut poll = super::PollFd { fd: self.raw(), events: POLLOUT, revents: 0 };
            match unsafe { super::poll(&mut poll, 1, wait) } {
                -1 if errno() == EINTR => {}
                -1 => return Err(Error::last_os_error()),
                0 => {}
                _ => {
                    if poll.revents & (POLLOUT | POLLHUP | POLLERR) != 0 {
                        return match self.take_error()? {
                            Some(e) => Err(e),
                            None => Ok(()),
                        };
                    }
                }
            }
        }
    }

    pub fn accept(&self, addr: &mut Storage, len: &mut u32) -> Result<Socket> {
        let fd = retry(|| unsafe { accept(self.raw(), addr.bytes.as_mut_ptr(), &mut *len) })?;
        Ok(Socket::owned(fd))
    }

    /// The address that `get` tells for the socket.
    pub fn name(&self, get: unsafe extern "C" fn(c_int, *mut u8, *mut u32) -> c_int) -> Result<(Storage, u32)> {
        let mut storage = Storage { bytes: [0; STORAGE] };
        let mut len = STORAGE as u32;
        check(unsafe { get(self.raw(), storage.bytes.as_mut_ptr(), &mut len) })?;
        Ok((storage, len))
    }

    pub fn recv(&self, buf: &mut [u8], flags: c_int) -> Result<usize> {
        check_len(unsafe { recv(self.raw(), buf.as_mut_ptr() as *mut c_void, buf.len(), flags) })
    }

    pub fn recv_from(&self, buf: &mut [u8], flags: c_int) -> Result<(usize, Storage, u32)> {
        let mut storage = Storage { bytes: [0; STORAGE] };
        let mut len = STORAGE as u32;
        let data = buf.as_mut_ptr() as *mut c_void;
        let n = check_len(unsafe {
            recvfrom(self.raw(), data, buf.len(), flags, storage.bytes.as_mut_ptr(), &mut len)
        })?;
        Ok((n, storage, len))
    }

    pub fn send(&self, buf: &[u8]) -> Result<usize> {
        check_len(unsafe { send(self.raw(), buf.as_ptr() as *const c_void, buf.len(), MSG_NOSIGNAL) })
    }

    pub fn send_to(&self, buf: &[u8], addr: *const u8, len: u32) -> Result<usize> {
        let data = buf.as_ptr() as *const c_void;
        check_len(unsafe { sendto(self.raw(), data, buf.len(), MSG_NOSIGNAL, addr, len) })
    }

    pub fn shutdown(&self, how: crate::net::Shutdown) -> Result<()> {
        let how = match how {
            crate::net::Shutdown::Read => 0,
            crate::net::Shutdown::Write => 1,
            crate::net::Shutdown::Both => 2,
        };
        check(unsafe { shutdown(self.raw(), how) }).map(drop)
    }

    pub fn set_nonblocking(&self, nonblocking: bool) -> Result<()> {
        let mut value = nonblocking as c_int;
        check(unsafe { ioctl(self.raw(), FIONBIO, &mut value as *mut c_int) }).map(drop)
    }

    pub fn take_error(&self) -> Result<Option<Error>> {
        let code: c_int = self.option(SOL_SOCKET, SO_ERROR)?;
        Ok(if code == 0 { None } else { Some(Error::from_raw_os_error(code)) })
    }

    pub fn set_option<T>(&self, level: c_int, name: c_int, value: T) -> Result<()> {
        let data = &raw const value as *const c_void;
        check(unsafe { setsockopt(self.raw(), level, name, data, mem::size_of::<T>() as u32) }).map(drop)
    }

    pub fn option<T: Copy>(&self, level: c_int, name: c_int) -> Result<T> {
        unsafe {
            let mut value: T = mem::zeroed();
            let mut len = mem::size_of::<T>() as u32;
            check(getsockopt(self.raw(), level, name, &raw mut value as *mut c_void, &mut len))?;
            Ok(value)
        }
    }

    pub fn set_timeout(&self, timeout: Option<Duration>, name: c_int) -> Result<()> {
        let value = match timeout {
            Some(t) if t.is_zero() => {
                return Err(Error::new_const(ErrorKind::InvalidInput, "cannot set a 0 duration timeout"));
            }
            Some(t) => {
                let mut value = Timeval { sec: t.as_secs().min(i64::MAX as u64) as i64, usec: t.subsec_micros() as _ };
                if value.sec == 0 && value.usec == 0 {
                    value.usec = 1;
                }
                value
            }
            None => Timeval { sec: 0, usec: 0 },
        };
        self.set_option(SOL_SOCKET, name, value)
    }

    pub fn timeout(&self, name: c_int) -> Result<Option<Duration>> {
        let value: [i64; 2] = self.option(SOL_SOCKET, name)?;
        let usec = value[1] as i32;
        if value[0] == 0 && usec == 0 {
            Ok(None)
        } else {
            Ok(Some(Duration::new(value[0] as u64, usec as u32 * 1000)))
        }
    }
}
