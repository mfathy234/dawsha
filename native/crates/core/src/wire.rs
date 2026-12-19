//! A big-endian binary writer and reader for protocol messages.

use std::error::Error;
use std::fmt;

/// Errors encountered during wire serialization or deserialization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WireError {
    /// Not enough bytes available in the buffer.
    Truncated,
    /// The data is not valid UTF-8.
    BadUtf8,
    /// The value encountered was invalid (e.g., a boolean that isn't 0 or 1).
    BadValue,
    /// There are trailing bytes remaining in the buffer after reading all expected data.
    Trailing(usize),
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WireError::Truncated => write!(f, "Truncated"),
            WireError::BadUtf8 => write!(f, "BadUtf8"),
            WireError::BadValue => write!(f, "BadValue"),
            WireError::Trailing(n) => write!(f, "Trailing({})", n),
        }
    }
}

impl Error for WireError {}

/// A writer that serializes data into a big-endian binary format.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    /// Creates a new `Writer`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Writes a `u8` to the buffer.
    pub fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }

    /// Writes a `u16` in big-endian format to the buffer.
    pub fn u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    /// Writes a `u32` in big-endian format to the buffer.
    pub fn u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    /// Writes a `u64` in big-endian format to the buffer.
    pub fn u64(&mut self, v: u64) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }

    /// Writes a `bool` as 1 (true) or 0 (false).
    pub fn bool(&mut self, v: bool) {
        self.buf.push(if v { 1 } else { 0 });
    }

    /// Writes a byte slice prefixed by its length as a `u32`.
    pub fn bytes(&mut self, b: &[u8]) {
        let len = u32::try_from(b.len()).unwrap_or(u32::MAX);
        self.buf.extend_from_slice(&len.to_be_bytes());
        self.buf.extend_from_slice(b);
    }

    /// Writes a string as length-prefixed UTF-8 bytes, like `bytes`.
    pub fn str(&mut self, s: &str) {
        self.bytes(s.as_bytes());
    }

    /// Returns the internal buffer as a `Vec<u8>`.
    pub fn finish(self) -> Vec<u8> {
        self.buf
    }
}

/// A reader that deserializes data from a big-endian binary format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    /// Creates a new `Reader` from a byte slice.
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn peek(&self, offset: usize, n: usize) -> Result<&'a [u8], WireError> {
        let start = self.pos.checked_add(offset).ok_or(WireError::Truncated)?;
        let end = start.checked_add(n).ok_or(WireError::Truncated)?;
        self.data.get(start..end).ok_or(WireError::Truncated)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], WireError> {
        let mut out = [0u8; N];
        out.copy_from_slice(self.peek(0, N)?);
        self.pos += N;
        Ok(out)
    }

    /// Reads a `u8`.
    pub fn u8(&mut self) -> Result<u8, WireError> {
        Ok(self.array::<1>()?[0])
    }

    /// Reads a big-endian `u16`.
    pub fn u16(&mut self) -> Result<u16, WireError> {
        Ok(u16::from_be_bytes(self.array()?))
    }

    /// Reads a big-endian `u32`.
    pub fn u32(&mut self) -> Result<u32, WireError> {
        Ok(u32::from_be_bytes(self.array()?))
    }

    /// Reads a big-endian `u64`.
    pub fn u64(&mut self) -> Result<u64, WireError> {
        Ok(u64::from_be_bytes(self.array()?))
    }

    /// Reads a `bool` (0 for false, 1 for true, anything else is `BadValue`).
    pub fn bool(&mut self) -> Result<bool, WireError> {
        match self.peek(0, 1)?[0] {
            0 => self.u8().map(|_| false),
            1 => self.u8().map(|_| true),
            _ => Err(WireError::BadValue),
        }
    }

    /// Reads a byte slice prefixed by its `u32` length.
    pub fn bytes(&mut self) -> Result<&'a [u8], WireError> {
        let mut len = [0u8; 4];
        len.copy_from_slice(self.peek(0, 4)?);
        let len = usize::try_from(u32::from_be_bytes(len)).map_err(|_| WireError::Truncated)?;
        let body = self.peek(4, len)?;
        self.pos += 4 + len;
        Ok(body)
    }

    /// Reads a length-prefixed UTF-8 string.
    pub fn str(&mut self) -> Result<&'a str, WireError> {
        let saved = self.pos;
        let body = self.bytes()?;
        std::str::from_utf8(body).map_err(|_| {
            self.pos = saved;
            WireError::BadUtf8
        })
    }

    /// Returns true when every byte has been read.
    pub fn is_empty(&self) -> bool {
        self.pos == self.data.len()
    }

    /// Returns `Trailing(n)` if `n` bytes were left unread.
    pub fn finish(&self) -> Result<(), WireError> {
        match self.data.len() - self.pos {
            0 => Ok(()),
            n => Err(WireError::Trailing(n)),
        }
    }
}
