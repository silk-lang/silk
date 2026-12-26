use alloc_crate::boxed::Box;
use alloc_crate::vec;
use core::cmp;
use core::fmt;

use crate::io::{BufRead, Error, ErrorKind, IoSlice, Read, Result, Seek, SeekFrom, Write, DEFAULT_BUF_SIZE};

pub struct BufReader<R: ?Sized> {
    buf: Box<[u8]>,
    pos: usize,
    cap: usize,
    inner: R,
}

impl<R: Read> BufReader<R> {
    #[inline]
    pub fn new(inner: R) -> BufReader<R> {
        Self::with_capacity(DEFAULT_BUF_SIZE, inner)
    }

    pub fn with_capacity(capacity: usize, inner: R) -> BufReader<R> {
        let buf = vec![0u8; capacity].into_boxed_slice();
        BufReader {
            buf,
            pos: 0,
            cap: 0,
            inner,
        }
    }
}

impl<R: ?Sized> BufReader<R> {
    #[inline]
    pub fn get_ref(&self) -> &R {
        &self.inner
    }

    #[inline]
    pub fn get_mut(&mut self) -> &mut R {
        &mut self.inner
    }

    #[inline]
    pub fn buffer(&self) -> &[u8] {
        &self.buf[self.pos..self.cap]
    }

    #[inline]
    pub fn capacity(&self) -> usize {
        self.buf.len()
    }

    #[inline]
    pub fn into_inner(self) -> R
    where
        R: Sized,
    {
        self.inner
    }

    #[inline]
    fn discard_buffer(&mut self) {
        self.pos = 0;
        self.cap = 0;
    }
}

impl<R: Read + ?Sized> Read for BufReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        if self.pos == self.cap && buf.len() >= self.buf.len() {
            self.discard_buffer();
            return self.inner.read(buf);
        }
        let nread = {
            let mut rem = self.fill_buf()?;
            rem.read(buf)?
        };
        self.consume(nread);
        Ok(nread)
    }
}

impl<R: Read + ?Sized> BufRead for BufReader<R> {
    fn fill_buf(&mut self) -> Result<&[u8]> {
        if self.pos >= self.cap {
            debug_assert!(self.pos == self.cap);
            self.cap = self.inner.read(&mut self.buf)?;
            self.pos = 0;
        }
        Ok(&self.buf[self.pos..self.cap])
    }

    #[inline]
    fn consume(&mut self, amt: usize) {
        self.pos = cmp::min(self.pos + amt, self.cap);
    }
}

impl<R: Seek + ?Sized> BufReader<R> {
    /// Seeks from the current position, and keeps the buffer when the new one is inside it.
    pub fn seek_relative(&mut self, offset: i64) -> Result<()> {
        let pos = self.pos as u64;
        let to = if offset < 0 { pos.checked_sub(offset.unsigned_abs()) } else { pos.checked_add(offset as u64) };
        match to {
            Some(to) if to <= self.cap as u64 => {
                self.pos = to as usize;
                Ok(())
            }
            _ => self.seek(SeekFrom::Current(offset)).map(drop),
        }
    }
}

impl<R: Seek + ?Sized> Seek for BufReader<R> {
    fn seek(&mut self, pos: SeekFrom) -> Result<u64> {
        let result: u64;
        if let SeekFrom::Current(n) = pos {
            let remainder = (self.cap - self.pos) as i64;
            if let Some(offset) = n.checked_sub(remainder) {
                result = self.inner.seek(SeekFrom::Current(offset))?;
            } else {
                self.inner.seek(SeekFrom::Current(-remainder))?;
                self.discard_buffer();
                result = self.inner.seek(SeekFrom::Current(n))?;
            }
        } else {
            result = self.inner.seek(pos)?;
        }
        self.discard_buffer();
        Ok(result)
    }

    fn stream_position(&mut self) -> Result<u64> {
        let left = (self.cap - self.pos) as u64;
        let pos = self.inner.stream_position()?;
        Ok(pos.checked_sub(left).expect("overflow when subtracting remaining buffer size from inner stream position"))
    }

    fn seek_relative(&mut self, offset: i64) -> Result<()> {
        BufReader::seek_relative(self, offset)
    }
}

impl<R: ?Sized + fmt::Debug> fmt::Debug for BufReader<R> {
    fn fmt(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt.debug_struct("BufReader")
            .field("reader", &&self.inner)
            .field(
                "buffer",
                &format_args!("{}/{}", self.cap - self.pos, self.buf.len()),
            )
            .finish()
    }
}

#[derive(Debug)]
pub struct IntoInnerError<W>(W, Error);

impl<W> IntoInnerError<W> {
    #[inline]
    pub fn error(&self) -> &Error {
        &self.1
    }

    #[inline]
    pub fn into_inner(self) -> W {
        self.0
    }

    #[inline]
    pub fn into_error(self) -> Error {
        self.1
    }

    /// The error and what could not be unwrapped.
    #[inline]
    pub fn into_parts(self) -> (Error, W) {
        (self.1, self.0)
    }
}

impl<W> From<IntoInnerError<W>> for Error {
    fn from(e: IntoInnerError<W>) -> Error {
        e.1
    }
}

impl<W> fmt::Display for IntoInnerError<W> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self.error(), f)
    }
}

impl<W: Send + fmt::Debug> crate::error::Error for IntoInnerError<W> {}

/// The bytes that a `BufWriter` had not written when its writer panicked.
pub struct WriterPanicked {
    buf: alloc_crate::vec::Vec<u8>,
}

impl WriterPanicked {
    /// The bytes, of which some can have been written.
    #[must_use = "`self` will be dropped if the result is not used"]
    pub fn into_inner(self) -> alloc_crate::vec::Vec<u8> {
        self.buf
    }
}

impl crate::error::Error for WriterPanicked {}

impl fmt::Display for WriterPanicked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("BufWriter inner writer panicked, what data remains unwritten is not known")
    }
}

impl fmt::Debug for WriterPanicked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WriterPanicked")
            .field("buffer", &format_args!("{}/{}", self.buf.len(), self.buf.capacity()))
            .finish()
    }
}

pub struct BufWriter<W: ?Sized + Write> {
    buf: alloc_crate::vec::Vec<u8>,
    panicked: bool,
    inner: core::mem::ManuallyDrop<W>,
}

impl<W: Write> BufWriter<W> {
    #[inline]
    pub fn new(inner: W) -> BufWriter<W> {
        Self::with_capacity(DEFAULT_BUF_SIZE, inner)
    }

    pub fn with_capacity(capacity: usize, inner: W) -> BufWriter<W> {
        BufWriter {
            buf: alloc_crate::vec::Vec::with_capacity(capacity),
            inner: core::mem::ManuallyDrop::new(inner),
            panicked: false,
        }
    }

    pub fn into_inner(mut self) -> core::result::Result<W, IntoInnerError<BufWriter<W>>> {
        match self.flush_buf() {
            Err(e) => Err(IntoInnerError(self, e)),
            Ok(()) => unsafe {
                let inner = core::mem::ManuallyDrop::take(&mut self.inner);
                let _ = core::mem::take(&mut self.buf);
                core::mem::forget(self);
                Ok(inner)
            },
        }
    }

    /// The writer and the bytes that it has not got yet, without writing them.
    pub fn into_parts(mut self) -> (W, core::result::Result<alloc_crate::vec::Vec<u8>, WriterPanicked>) {
        let buf = core::mem::take(&mut self.buf);
        let buf = if self.panicked { Err(WriterPanicked { buf }) } else { Ok(buf) };
        let inner = unsafe { core::mem::ManuallyDrop::take(&mut self.inner) };
        core::mem::forget(self);
        (inner, buf)
    }
}

impl<W: ?Sized + Write> BufWriter<W> {
    #[inline]
    pub fn get_ref(&self) -> &W {
        &self.inner
    }

    #[inline]
    pub fn get_mut(&mut self) -> &mut W {
        &mut self.inner
    }

    #[inline]
    pub fn buffer(&self) -> &[u8] {
        &self.buf
    }

    #[inline]
    pub fn capacity(&self) -> usize {
        self.buf.capacity()
    }

    fn flush_buf(&mut self) -> Result<()> {
        let mut written = 0usize;
        let len = self.buf.len();
        let mut ret = Ok(());
        while written < len {
            self.panicked = true;
            let r = self.inner.write(&self.buf[written..]);
            self.panicked = false;
            match r {
                Ok(0) => {
                    ret = Err(Error::new_const(
                        ErrorKind::WriteZero,
                        "failed to write the buffered data",
                    ));
                    break;
                }
                Ok(n) => written += n,
                Err(ref e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => {
                    ret = Err(e);
                    break;
                }
            }
        }
        if written > 0 {
            let _: alloc_crate::vec::Drain<'_, u8> = self.buf.drain(..written);
        }
        ret
    }
}

impl<W: ?Sized + Write> Write for BufWriter<W> {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        if self.buf.len() + buf.len() > self.buf.capacity() {
            self.flush_buf()?;
        }
        if buf.len() >= self.buf.capacity() {
            self.panicked = true;
            let r = self.inner.write(buf);
            self.panicked = false;
            r
        } else {
            self.buf.extend_from_slice(buf);
            Ok(buf.len())
        }
    }

    fn __is_write_vectored(&self) -> bool {
        true
    }

    /// Copies buffers while they fit. What is too large for that goes straight to the writer.
    fn write_vectored(&mut self, bufs: &[IoSlice<'_>]) -> Result<usize> {
        if self.inner.__is_write_vectored() {
            let total = bufs.iter().fold(0usize, |n, b| n.saturating_add(b.len()));
            if total > self.buf.capacity() - self.buf.len() {
                self.flush_buf()?;
            }
            if total >= self.buf.capacity() {
                self.panicked = true;
                let r = self.inner.write_vectored(bufs);
                self.panicked = false;
                return r;
            }
            bufs.iter().for_each(|b| self.buf.extend_from_slice(b));
            return Ok(total);
        }
        let mut rest = bufs.iter().skip_while(|b| b.is_empty());
        let Some(first) = rest.next() else { return Ok(0) };
        let mut total = self.write(first)?;
        if first.len() >= self.buf.capacity() {
            return Ok(total);
        }
        for buf in rest {
            if buf.len() > self.buf.capacity() - self.buf.len() {
                break;
            }
            self.buf.extend_from_slice(buf);
            total += buf.len();
        }
        Ok(total)
    }

    fn flush(&mut self) -> Result<()> {
        self.flush_buf().and_then(|()| self.inner.flush())
    }
}

impl<W: ?Sized + Write + Seek> Seek for BufWriter<W> {
    fn seek(&mut self, pos: SeekFrom) -> Result<u64> {
        self.flush_buf()?;
        self.inner.seek(pos)
    }
}

impl<W: ?Sized + Write> Drop for BufWriter<W> {
    fn drop(&mut self) {
        if !self.panicked {
            let _ = self.flush_buf();
        }
        unsafe {
            core::mem::ManuallyDrop::drop(&mut self.inner);
        }
    }
}

impl<W: ?Sized + Write + fmt::Debug> fmt::Debug for BufWriter<W> {
    fn fmt(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt.debug_struct("BufWriter")
            .field("writer", &&*self.inner)
            .field(
                "buffer",
                &format_args!("{}/{}", self.buf.len(), self.buf.capacity()),
            )
            .finish()
    }
}

pub struct LineWriter<W: ?Sized + Write> {
    inner: BufWriter<W>,
}

impl<W: Write> LineWriter<W> {
    #[inline]
    pub fn new(inner: W) -> LineWriter<W> {
        Self::with_capacity(1024, inner)
    }

    #[inline]
    pub fn with_capacity(capacity: usize, inner: W) -> LineWriter<W> {
        LineWriter {
            inner: BufWriter::with_capacity(capacity, inner),
        }
    }

    #[inline]
    pub fn into_inner(self) -> core::result::Result<W, IntoInnerError<LineWriter<W>>> {
        self.inner
            .into_inner()
            .map_err(|IntoInnerError(w, e)| IntoInnerError(LineWriter { inner: w }, e))
    }
}

impl<W: ?Sized + Write> LineWriter<W> {
    #[inline]
    pub fn get_ref(&self) -> &W {
        self.inner.get_ref()
    }

    #[inline]
    pub fn get_mut(&mut self) -> &mut W {
        self.inner.get_mut()
    }
}

impl<W: ?Sized + Write> Write for LineWriter<W> {
    fn write(&mut self, buf: &[u8]) -> Result<usize> {
        let newline_idx = buf.iter().rposition(|&b| b == b'\n');
        match newline_idx {
            Some(i) => {
                let len = i + 1;
                if self.inner.buffer().len() + len > self.inner.capacity() {
                    self.inner.flush()?;
                }
                let n = self.inner.write(&buf[..len])?;
                self.inner.flush()?;
                Ok(n)
            }
            None => self.inner.write(buf),
        }
    }

    fn flush(&mut self) -> Result<()> {
        self.inner.flush()
    }
}

impl<W: ?Sized + Write + fmt::Debug> fmt::Debug for LineWriter<W> {
    fn fmt(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt.debug_struct("LineWriter")
            .field("writer", &self.inner.get_ref())
            .field(
                "buffer",
                &format_args!("{}/{}", self.inner.buffer().len(), self.inner.capacity()),
            )
            .finish_non_exhaustive()
    }
}
