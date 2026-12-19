//! Module for connection handling over byte streams using length-prefixed frames.

use std::error::Error;
use std::fmt;
use std::io::{ErrorKind, Read, Write};

use crate::frame;
use crate::message;

#[derive(Debug)]
pub enum ConnError {
    Io(std::io::Error),
    Frame(crate::frame::FrameError),
    Message(crate::message::MessageError),
    UnexpectedEof,
}

impl fmt::Display for ConnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConnError::Io(e) => write!(f, "IO error: {}", e),
            ConnError::Frame(e) => write!(f, "Frame error: {}", e),
            ConnError::Message(e) => write!(f, "Message error: {}", e),
            ConnError::UnexpectedEof => write!(f, "Unexpected EOF"),
        }
    }
}

impl Error for ConnError {}

impl From<std::io::Error> for ConnError {
    fn from(e: std::io::Error) -> Self {
        ConnError::Io(e)
    }
}

impl From<crate::frame::FrameError> for ConnError {
    fn from(e: crate::frame::FrameError) -> Self {
        ConnError::Frame(e)
    }
}

impl From<crate::message::MessageError> for ConnError {
    fn from(e: crate::message::MessageError) -> Self {
        ConnError::Message(e)
    }
}

pub struct Conn<R, W> {
    reader: R,
    writer: W,
    max: usize,
    buf: Vec<u8>,
}

impl<R, W> Conn<R, W>
where
    R: Read,
    W: Write,
{
    /// Creates a new connection handler.
    pub fn new(reader: R, writer: W, max: usize) -> Self {
        Self {
            reader,
            writer,
            max,
            buf: Vec::new(),
        }
    }

    /// Sends a message over the stream.
    pub fn send(&mut self, message: &message::Message) -> Result<(), ConnError> {
        let encoded = message::encode(message);
        let framed = frame::encode(&encoded, self.max)?;
        std::io::Write::write_all(&mut self.writer, &framed)?;
        std::io::Write::flush(&mut self.writer)?;
        Ok(())
    }

    /// Receives a message from the stream.
    pub fn recv(&mut self) -> Result<Option<message::Message>, ConnError> {
        loop {
            match frame::decode(&self.buf, self.max)? {
                Some((payload, used)) => {
                    self.buf.drain(..used);
                    return Ok(Some(message::decode(&payload)?));
                }
                None => {
                    let mut temp_buf = [0u8; 8192];
                    match self.reader.read(&mut temp_buf) {
                        Ok(n) if n > 0 => {
                            self.buf.extend_from_slice(&temp_buf[..n]);
                        }
                        Ok(_) => {
                            if self.buf.is_empty() {
                                return Ok(None);
                            } else {
                                return Err(ConnError::UnexpectedEof);
                            }
                        }
                        Err(ref e) if e.kind() == ErrorKind::Interrupted => continue,
                        Err(e) => return Err(ConnError::Io(e)),
                    }
                }
            }
        }
    }
}
