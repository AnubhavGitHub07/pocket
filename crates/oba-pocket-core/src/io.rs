//! Platform byte input.

use crate::Error;

/// A source of bytes, such as a file, a ZIP entry, or an HTTP body.
///
/// Mirrors `std::io::Read` without depending on `std`. Returning `Ok(0)`
/// means end of input.
pub trait ByteSource {
    /// Reads up to `buf.len()` bytes into `buf` and returns how many were read.
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, Error>;
}

impl ByteSource for &[u8] {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        let n = buf.len().min(self.len());
        let (head, tail) = self.split_at(n);
        buf[..n].copy_from_slice(head);
        *self = tail;
        Ok(n)
    }
}

impl<S: ByteSource + ?Sized> ByteSource for &mut S {
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        (**self).read(buf)
    }
}
