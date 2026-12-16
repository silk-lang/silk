use alloc_crate::vec::Vec;

use crate::ffi::{OsStr, OsString};

pub trait OsStrExt {
    fn from_bytes(slice: &[u8]) -> &Self;
    fn as_bytes(&self) -> &[u8];
}

impl OsStrExt for OsStr {
    #[inline]
    fn from_bytes(slice: &[u8]) -> &Self {
        OsStr::from_bytes_internal(slice)
    }

    #[inline]
    fn as_bytes(&self) -> &[u8] {
        self.as_encoded_bytes()
    }
}

pub trait OsStringExt {
    fn from_vec(vec: Vec<u8>) -> Self;
    fn into_vec(self) -> Vec<u8>;
}

impl OsStringExt for OsString {
    #[inline]
    fn from_vec(vec: Vec<u8>) -> Self {
        OsString::from_vec_internal(vec)
    }

    #[inline]
    fn into_vec(self) -> Vec<u8> {
        self.into_vec_internal()
    }
}
