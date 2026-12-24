//! Module for versioned, length-prefixed frames in the local supervisor protocol.

use std::error::Error;
use std::fmt;

/// Version byte at the start of every frame.
pub const PROTOCOL_VERSION: u8 = 2;
/// Version byte plus a big-endian u32 payload length.
pub const HEADER_LEN: usize = 5;

/// Errors that can occur during frame encoding or decoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrameError {
    /// The payload length exceeds the specified maximum limit.
    TooLarge { len: usize, max: usize },
    /// The protocol version in the header is incorrect.
    BadVersion(u8),
}

impl fmt::Display for FrameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FrameError::TooLarge { len, max } => write!(f, "Payload too large: {} > {}", len, max),
            FrameError::BadVersion(v) => write!(f, "Bad protocol version: {}", v),
        }
    }
}

impl Error for FrameError {}

/// Encodes a payload into a versioned, length-prefixed frame.
pub fn encode(payload: &[u8], max: usize) -> Result<Vec<u8>, FrameError> {
    let len = payload.len();
    if len > max {
        return Err(FrameError::TooLarge { len, max });
    }

    let mut buf = Vec::with_capacity(HEADER_LEN + len);
    buf.push(PROTOCOL_VERSION);
    buf.extend_from_slice(
        &u32::try_from(len)
            .map_err(|_| FrameError::TooLarge { len, max })?
            .to_be_bytes(),
    );
    buf.extend_from_slice(payload);
    Ok(buf)
}

/// Decodes a frame from a buffer, returning the payload and the number of bytes consumed.
pub fn decode(buf: &[u8], max: usize) -> Result<Option<(Vec<u8>, usize)>, FrameError> {
    if buf.len() < HEADER_LEN {
        return Ok(None);
    }

    if buf[0] != PROTOCOL_VERSION {
        return Err(FrameError::BadVersion(buf[0]));
    }

    let len = u32::from_be_bytes([buf[1], buf[2], buf[3], buf[4]]) as usize;
    if len > max {
        return Err(FrameError::TooLarge { len, max });
    }

    let total_len = HEADER_LEN + len;
    if buf.len() < total_len {
        Ok(None)
    } else {
        let payload = buf[HEADER_LEN..total_len].to_vec();
        Ok(Some((payload, total_len)))
    }
}
