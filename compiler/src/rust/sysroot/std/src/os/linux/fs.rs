//! What Linux tells about files.

use crate::fs::Metadata;
use crate::os::unix::fs as unix;

/// The fields of `stat`, under their names in C.
pub trait MetadataExt {
    fn st_dev(&self) -> u64;
    fn st_ino(&self) -> u64;
    fn st_mode(&self) -> u32;
    fn st_nlink(&self) -> u64;
    fn st_uid(&self) -> u32;
    fn st_gid(&self) -> u32;
    fn st_rdev(&self) -> u64;
    fn st_size(&self) -> u64;
    fn st_atime(&self) -> i64;
    fn st_atime_nsec(&self) -> i64;
    fn st_mtime(&self) -> i64;
    fn st_mtime_nsec(&self) -> i64;
    fn st_ctime(&self) -> i64;
    fn st_ctime_nsec(&self) -> i64;
    fn st_blksize(&self) -> u64;
    fn st_blocks(&self) -> u64;
}

impl MetadataExt for Metadata {
    #[inline]
    fn st_dev(&self) -> u64 {
        unix::MetadataExt::dev(self)
    }

    #[inline]
    fn st_ino(&self) -> u64 {
        unix::MetadataExt::ino(self)
    }

    #[inline]
    fn st_mode(&self) -> u32 {
        unix::MetadataExt::mode(self)
    }

    #[inline]
    fn st_nlink(&self) -> u64 {
        unix::MetadataExt::nlink(self)
    }

    #[inline]
    fn st_uid(&self) -> u32 {
        unix::MetadataExt::uid(self)
    }

    #[inline]
    fn st_gid(&self) -> u32 {
        unix::MetadataExt::gid(self)
    }

    #[inline]
    fn st_rdev(&self) -> u64 {
        unix::MetadataExt::rdev(self)
    }

    #[inline]
    fn st_size(&self) -> u64 {
        unix::MetadataExt::size(self)
    }

    #[inline]
    fn st_atime(&self) -> i64 {
        unix::MetadataExt::atime(self)
    }

    #[inline]
    fn st_atime_nsec(&self) -> i64 {
        unix::MetadataExt::atime_nsec(self)
    }

    #[inline]
    fn st_mtime(&self) -> i64 {
        unix::MetadataExt::mtime(self)
    }

    #[inline]
    fn st_mtime_nsec(&self) -> i64 {
        unix::MetadataExt::mtime_nsec(self)
    }

    #[inline]
    fn st_ctime(&self) -> i64 {
        unix::MetadataExt::ctime(self)
    }

    #[inline]
    fn st_ctime_nsec(&self) -> i64 {
        unix::MetadataExt::ctime_nsec(self)
    }

    #[inline]
    fn st_blksize(&self) -> u64 {
        unix::MetadataExt::blksize(self)
    }

    #[inline]
    fn st_blocks(&self) -> u64 {
        unix::MetadataExt::blocks(self)
    }
}
