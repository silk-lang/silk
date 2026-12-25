//! I/O trait impls for types that only wrap or forward.

use alloc_crate::collections::VecDeque;
use alloc_crate::string::String;
use alloc_crate::sync::Arc;
use alloc_crate::vec::Vec;
use core::fmt;

use super::{
    BufRead, Chain, Cursor, Empty, Error, ErrorKind, IoSlice, Read, Repeat, Result, Seek, SeekFrom, Sink, Take,
    Write,
};

impl fmt::Debug for Empty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Empty").finish_non_exhaustive()
    }
}

impl fmt::Debug for Sink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Sink").finish_non_exhaustive()
    }
}

impl fmt::Debug for Repeat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Repeat").finish_non_exhaustive()
    }
}

macro_rules! discard_writes {
    ($($ty:ty;)*) => {$(
        impl Write for $ty {
            #[inline]
            fn write(&mut self, buf: &[u8]) -> Result<usize> {
                Ok(buf.len())
            }

            #[inline]
            fn flush(&mut self) -> Result<()> {
                Ok(())
            }
        }
    )*};
}
discard_writes! {
    &Sink;
    Empty;
    &Empty;
}

impl Read for VecDeque<u8> {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        let (mut front, _) = self.as_slices();
        let n = Read::read(&mut front, buf)?;
        drop(self.drain(..n));
        Ok(n)
    }

    fn read_to_end(&mut self, buf: &mut Vec<u8>) -> Result<usize> {
        let len = self.len();
        buf.extend(self.drain(..));
        Ok(len)
    }
}

impl BufRead for VecDeque<u8> {
    fn fill_buf(&mut self) -> Result<&[u8]> {
        let (front, _) = self.as_slices();
        Ok(front)
    }

    fn consume(&mut self, amt: usize) {
        drop(self.drain(..amt));
    }
}

impl Write for VecDeque<u8> {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        self.extend(buf);
        Ok(buf.len())
    }

    fn write_vectored(&mut self, bufs: &[IoSlice<'_>]) -> Result<usize> {
        super::write_each(self, bufs)
    }

    #[inline]
    fn __is_write_vectored(&self) -> bool {
        true
    }

    #[inline]
    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}

impl<R: Read + ?Sized> Read for Arc<R>
where
    for<'a> &'a R: Read,
{
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        (&**self).read(buf)
    }

    fn read_to_end(&mut self, buf: &mut Vec<u8>) -> Result<usize> {
        (&**self).read_to_end(buf)
    }

    fn read_to_string(&mut self, buf: &mut String) -> Result<usize> {
        (&**self).read_to_string(buf)
    }
}

impl<W: Write + ?Sized> Write for Arc<W>
where
    for<'a> &'a W: Write,
{
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        (&**self).write(buf)
    }

    fn write_vectored(&mut self, bufs: &[IoSlice<'_>]) -> Result<usize> {
        (&**self).write_vectored(bufs)
    }

    fn flush(&mut self) -> Result<()> {
        (&**self).flush()
    }
}

impl<S: Seek + ?Sized> Seek for Arc<S>
where
    for<'a> &'a S: Seek,
{
    fn seek(&mut self, pos: SeekFrom) -> Result<u64> {
        (&**self).seek(pos)
    }
}

impl<const N: usize> Write for Cursor<[u8; N]> {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        let at = self.position();
        let start = at.min(N as u64) as usize;
        let n = Write::write(&mut &mut self.get_mut()[start..], buf)?;
        self.set_position(at + n as u64);
        Ok(n)
    }

    fn write_vectored(&mut self, bufs: &[IoSlice<'_>]) -> Result<usize> {
        super::write_each(self, bufs)
    }

    #[inline]
    fn __is_write_vectored(&self) -> bool {
        true
    }

    #[inline]
    fn flush(&mut self) -> Result<()> {
        Ok(())
    }
}

impl<T: BufRead, U: BufRead> BufRead for Chain<T, U> {
    fn fill_buf(&mut self) -> Result<&[u8]> {
        if !self.done_first {
            if self.first.fill_buf()?.is_empty() {
                self.done_first = true;
            } else {
                return self.first.fill_buf();
            }
        }
        self.second.fill_buf()
    }

    fn consume(&mut self, amt: usize) {
        if self.done_first { self.second.consume(amt) } else { self.first.consume(amt) }
    }
}

impl<T> Take<T> {
    /// How many bytes were read so far.
    fn at(&self) -> u64 {
        self.len - self.limit
    }
}

impl<T: Seek> Seek for Take<T> {
    /// Seeks between the start and the limit.
    fn seek(&mut self, pos: SeekFrom) -> Result<u64> {
        let to = match pos {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(n) => self.at().checked_add_signed(n),
            SeekFrom::End(n) => self.len.checked_add_signed(n),
        };
        let to = match to {
            Some(to) if to <= self.len => to,
            _ => return Err(ErrorKind::InvalidInput.into()),
        };
        let mut left = to.wrapping_sub(self.at()) as i64;
        if to >= self.at() && left < 0 {
            // Farther than one relative seek can go.
            self.inner.seek_relative(i64::MAX)?;
            left = (to - self.at() - i64::MAX as u64) as i64;
        }
        self.inner.seek_relative(left)?;
        self.limit = self.len - to;
        Ok(to)
    }

    fn stream_position(&mut self) -> Result<u64> {
        Ok(self.at())
    }
}
