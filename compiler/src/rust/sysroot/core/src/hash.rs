//! Generic hashing support (`Hash`, `Hasher`, `BuildHasher`, `BuildHasherDefault`, `SipHasher`, `SipHasher13`).

use crate::clone::Clone;
use crate::cmp::{Eq, PartialEq};
use crate::default::Default;
use crate::fmt;
use crate::marker::{Copy, PhantomData, Sized};
use crate::mem;

/// A hashable type.
pub trait Hash {
    /// Feeds this value into the given `Hasher`.
    fn hash<H: Hasher>(&self, state: &mut H);

    /// Feeds a slice of this type into the given `Hasher`.
    #[inline]
    fn hash_slice<H: Hasher>(data: &[Self], state: &mut H)
    where
        Self: Sized,
    {
        let mut i = 0;
        while i < data.len() {
            data[i].hash(state);
            i += 1;
        }
    }
}

/// A trait for hashing an arbitrary stream of bytes.
pub trait Hasher {
    /// Returns the hash value for the values written so far.
    fn finish(&self) -> u64;

    /// Writes some data into this `Hasher`.
    fn write(&mut self, bytes: &[u8]);

    #[inline]
    fn write_u8(&mut self, i: u8) {
        self.write(&[i]);
    }

    #[inline]
    fn write_u16(&mut self, i: u16) {
        self.write(&i.to_ne_bytes());
    }

    #[inline]
    fn write_u32(&mut self, i: u32) {
        self.write(&i.to_ne_bytes());
    }

    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.write(&i.to_ne_bytes());
    }

    #[inline]
    fn write_u128(&mut self, i: u128) {
        self.write(&i.to_ne_bytes());
    }

    #[inline]
    fn write_usize(&mut self, i: usize) {
        self.write(&i.to_ne_bytes());
    }

    #[inline]
    fn write_i8(&mut self, i: i8) {
        self.write_u8(i as u8);
    }

    #[inline]
    fn write_i16(&mut self, i: i16) {
        self.write_u16(i as u16);
    }

    #[inline]
    fn write_i32(&mut self, i: i32) {
        self.write_u32(i as u32);
    }

    #[inline]
    fn write_i64(&mut self, i: i64) {
        self.write_u64(i as u64);
    }

    #[inline]
    fn write_i128(&mut self, i: i128) {
        self.write_u128(i as u128);
    }

    #[inline]
    fn write_isize(&mut self, i: isize) {
        self.write_usize(i as usize);
    }

    #[inline]
    fn write_length_prefix(&mut self, len: usize) {
        self.write_usize(len);
    }

    #[inline]
    fn write_str(&mut self, s: &str) {
        self.write(s.as_bytes());
        self.write_u8(0xff);
    }
}

/// A trait for creating instances of `Hasher`.
pub trait BuildHasher {
    type Hasher: Hasher;

    /// Creates a new hasher.
    fn build_hasher(&self) -> Self::Hasher;

    /// Calculates the hash of a single value.
    #[inline]
    fn hash_one<T: Hash>(&self, x: T) -> u64
    where
        Self: Sized,
        Self::Hasher: Sized,
    {
        let mut hasher = self.build_hasher();
        x.hash(&mut hasher);
        hasher.finish()
    }
}

/// Used to create a default `BuildHasher` instance for types that implement `Default + Hasher`.
pub struct BuildHasherDefault<H>(PhantomData<fn() -> H>);

impl<H> BuildHasherDefault<H> {
    #[inline]
    pub const fn new() -> Self {
        BuildHasherDefault(PhantomData)
    }
}

impl<H> Clone for BuildHasherDefault<H> {
    #[inline]
    fn clone(&self) -> Self {
        BuildHasherDefault(PhantomData)
    }
}

impl<H> Copy for BuildHasherDefault<H> {}

impl<H> Default for BuildHasherDefault<H> {
    #[inline]
    fn default() -> Self {
        BuildHasherDefault(PhantomData)
    }
}

impl<H> PartialEq for BuildHasherDefault<H> {
    #[inline]
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl<H> Eq for BuildHasherDefault<H> {}

impl<H> fmt::Debug for BuildHasherDefault<H> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BuildHasherDefault").finish()
    }
}

impl<H: Default + Hasher> BuildHasher for BuildHasherDefault<H> {
    type Hasher = H;

    #[inline]
    fn build_hasher(&self) -> H {
        H::default()
    }
}

// --- SipHash-c-d Core State ---

#[derive(Clone, Copy)]
struct SipState {
    v0: u64,
    v1: u64,
    v2: u64,
    v3: u64,
}

#[inline(always)]
fn sip_round(state: &mut SipState) {
    state.v0 = state.v0.wrapping_add(state.v1);
    state.v1 = state.v1.rotate_left(13);
    state.v1 ^= state.v0;
    state.v0 = state.v0.rotate_left(32);

    state.v2 = state.v2.wrapping_add(state.v3);
    state.v3 = state.v3.rotate_left(16);
    state.v3 ^= state.v2;

    state.v0 = state.v0.wrapping_add(state.v3);
    state.v3 = state.v3.rotate_left(21);
    state.v3 ^= state.v0;

    state.v2 = state.v2.wrapping_add(state.v1);
    state.v1 = state.v1.rotate_left(17);
    state.v1 ^= state.v2;
    state.v2 = state.v2.rotate_left(32);
}

#[inline(always)]
fn load_le_u64(bytes: &[u8], start: usize, len: usize) -> u64 {
    let mut acc: u64 = 0;
    let mut i = 0;
    while i < len {
        acc |= (bytes[start + i] as u64) << (i * 8);
        i += 1;
    }
    acc
}

struct SipCore {
    k0: u64,
    k1: u64,
    length: usize,
    state: SipState,
    tail: u64,
    ntail: usize,
}

impl SipCore {
    #[inline]
    fn new_with_keys(k0: u64, k1: u64) -> Self {
        let mut s = SipCore {
            k0,
            k1,
            length: 0,
            state: SipState {
                v0: k0 ^ 0x736f_6d65_7073_6575,
                v1: k1 ^ 0x646f_7261_6e64_6f6d,
                v2: k0 ^ 0x6c79_6765_6e65_7261,
                v3: k1 ^ 0x7465_6462_7974_6573,
            },
            tail: 0,
            ntail: 0,
        };
        let _ = (s.k0, s.k1);
        s
    }

    #[inline]
    fn write_rounds(&mut self, msg: &[u8], c_rounds: usize) {
        let len = msg.len();
        self.length = self.length.wrapping_add(len);

        let mut needed = 0usize;
        if self.ntail != 0 {
            needed = 8 - self.ntail;
            let take = if len < needed { len } else { needed };
            self.tail |= load_le_u64(msg, 0, take) << (8 * self.ntail);
            if len < needed {
                self.ntail += len;
                return;
            }
            self.state.v3 ^= self.tail;
            let mut r = 0;
            while r < c_rounds {
                sip_round(&mut self.state);
                r += 1;
            }
            self.state.v0 ^= self.tail;
            self.ntail = 0;
        }

        let rem = len - needed;
        let left = rem & 7;
        let mut i = needed;
        let full_end = len - left;
        while i < full_end {
            let m = load_le_u64(msg, i, 8);
            self.state.v3 ^= m;
            let mut r = 0;
            while r < c_rounds {
                sip_round(&mut self.state);
                r += 1;
            }
            self.state.v0 ^= m;
            i += 8;
        }

        self.tail = load_le_u64(msg, full_end, left);
        self.ntail = left;
    }

    #[inline]
    fn finish_rounds(&self, c_rounds: usize, d_rounds: usize) -> u64 {
        let mut state = self.state;
        let b: u64 = ((self.length as u64 & 0xff) << 56) | self.tail;
        state.v3 ^= b;
        let mut r = 0;
        while r < c_rounds {
            sip_round(&mut state);
            r += 1;
        }
        state.v0 ^= b;
        state.v2 ^= 0xff;
        r = 0;
        while r < d_rounds {
            sip_round(&mut state);
            r += 1;
        }
        state.v0 ^ state.v1 ^ state.v2 ^ state.v3
    }
}

/// An implementation of SipHash 2-4.
pub struct SipHasher {
    core: SipCore,
}

impl SipHasher {
    #[inline]
    pub fn new() -> SipHasher {
        SipHasher::new_with_keys(0, 0)
    }

    #[inline]
    pub fn new_with_keys(key0: u64, key1: u64) -> SipHasher {
        SipHasher {
            core: SipCore::new_with_keys(key0, key1),
        }
    }
}

impl Default for SipHasher {
    #[inline]
    fn default() -> SipHasher {
        SipHasher::new()
    }
}

impl Clone for SipHasher {
    #[inline]
    fn clone(&self) -> SipHasher {
        SipHasher {
            core: SipCore {
                k0: self.core.k0,
                k1: self.core.k1,
                length: self.core.length,
                state: self.core.state,
                tail: self.core.tail,
                ntail: self.core.ntail,
            },
        }
    }
}

impl Hasher for SipHasher {
    #[inline]
    fn write(&mut self, msg: &[u8]) {
        self.core.write_rounds(msg, 2);
    }

    #[inline]
    fn finish(&self) -> u64 {
        self.core.finish_rounds(2, 4)
    }
}

impl fmt::Debug for SipHasher {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SipHasher").finish_non_exhaustive()
    }
}

/// An implementation of SipHash 1-3.
pub struct SipHasher13 {
    core: SipCore,
}

impl SipHasher13 {
    #[inline]
    pub fn new() -> SipHasher13 {
        SipHasher13::new_with_keys(0, 0)
    }

    #[inline]
    pub fn new_with_keys(key0: u64, key1: u64) -> SipHasher13 {
        SipHasher13 {
            core: SipCore::new_with_keys(key0, key1),
        }
    }
}

impl Default for SipHasher13 {
    #[inline]
    fn default() -> SipHasher13 {
        SipHasher13::new()
    }
}

impl Clone for SipHasher13 {
    #[inline]
    fn clone(&self) -> SipHasher13 {
        SipHasher13 {
            core: SipCore {
                k0: self.core.k0,
                k1: self.core.k1,
                length: self.core.length,
                state: self.core.state,
                tail: self.core.tail,
                ntail: self.core.ntail,
            },
        }
    }
}

impl Hasher for SipHasher13 {
    #[inline]
    fn write(&mut self, msg: &[u8]) {
        self.core.write_rounds(msg, 1);
    }

    #[inline]
    fn finish(&self) -> u64 {
        self.core.finish_rounds(1, 3)
    }
}

impl fmt::Debug for SipHasher13 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SipHasher13").finish_non_exhaustive()
    }
}

// --- Primitive Hash Impls ---

macro_rules! impl_hash_int {
    ($($ty:ty => $meth:ident),* $(,)?) => {
        $(
            impl Hash for $ty {
                #[inline]
                fn hash<H: Hasher>(&self, state: &mut H) {
                    state.$meth(*self);
                }

                #[inline]
                fn hash_slice<H: Hasher>(data: &[$ty], state: &mut H) {
                    let bytes = unsafe {
                        crate::slice::from_raw_parts(
                            data.as_ptr() as *const u8,
                            data.len() * mem::size_of::<$ty>(),
                        )
                    };
                    state.write(bytes);
                }
            }
        )*
    };
}

impl_hash_int!(
    u8 => write_u8,
    u16 => write_u16,
    u32 => write_u32,
    u64 => write_u64,
    u128 => write_u128,
    usize => write_usize,
    i8 => write_i8,
    i16 => write_i16,
    i32 => write_i32,
    i64 => write_i64,
    i128 => write_i128,
    isize => write_isize,
);

impl Hash for bool {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u8(*self as u8);
    }
}

impl Hash for char {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u32(*self as u32);
    }
}

impl Hash for str {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_str(self);
    }
}

impl<T: Hash> Hash for [T] {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_length_prefix(self.len());
        T::hash_slice(self, state);
    }
}

impl<T: Hash, const N: usize> Hash for [T; N] {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        T::hash_slice(self, state);
    }
}

impl<T: ?Sized + Hash> Hash for &T {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        (**self).hash(state);
    }
}

impl<T: ?Sized + Hash> Hash for &mut T {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        (**self).hash(state);
    }
}

impl<T: ?Sized> Hash for *const T {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        ((*self as *const u8) as usize).hash(state);
    }
}

impl<T: ?Sized> Hash for *mut T {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        ((*self as *const u8) as usize).hash(state);
    }
}

impl Hash for () {
    #[inline]
    fn hash<H: Hasher>(&self, _state: &mut H) {}
}

macro_rules! impl_hash_tuple {
    ($(($($name:ident),+)),+ $(,)?) => {
        $(
            impl<$($name: Hash),+> Hash for ($($name,)+) {
                #[inline]
                fn hash<__H: Hasher>(&self, state: &mut __H) {
                    #[allow(non_snake_case)]
                    let ($($name,)+) = self;
                    $($name.hash(state);)+
                }
            }
        )+
    };
}

impl_hash_tuple!(
    (A),
    (A, B),
    (A, B, C),
    (A, B, C, D),
    (A, B, C, D, E),
    (A, B, C, D, E, F),
    (A, B, C, D, E, F, G),
    (A, B, C, D, E, F, G, H),
    (A, B, C, D, E, F, G, H, I),
    (A, B, C, D, E, F, G, H, I, J),
    (A, B, C, D, E, F, G, H, I, J, K),
    (A, B, C, D, E, F, G, H, I, J, K, L),
);

#[cfg(silk_rustc)]
impl<F: crate::marker::FnPtr> Hash for F {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.addr().hash(state);
    }
}

macro_rules! forward_hasher {
    ($($method:ident: $int:ty,)*) => {
        impl<H: Hasher + ?Sized> Hasher for &mut H {
            fn finish(&self) -> u64 {
                (**self).finish()
            }
            fn write(&mut self, bytes: &[u8]) {
                (**self).write(bytes)
            }
            $(fn $method(&mut self, i: $int) {
                (**self).$method(i)
            })*
        }
    };
}

forward_hasher! {
    write_u8: u8, write_u16: u16, write_u32: u32, write_u64: u64, write_u128: u128, write_usize: usize,
    write_i8: i8, write_i16: i16, write_i32: i32, write_i64: i64, write_i128: i128, write_isize: isize,
}
