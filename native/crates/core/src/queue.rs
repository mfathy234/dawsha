//! A FIFO queue of byte chunks bounded by a total size limit.

use std::collections::VecDeque;

/// Returned by `push` with the chunk that did not fit, so the caller can retry later.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Full(pub Vec<u8>);

/// A FIFO queue of byte chunks with a maximum total size for backpressure.
#[derive(Debug, Default)]
pub struct ByteQueue {
    chunks: VecDeque<Vec<u8>>,
    limit: usize,
    current_len: usize,
}

impl ByteQueue {
    /// Creates a new ByteQueue with the given limit.
    pub fn new(limit: usize) -> Self {
        Self {
            chunks: VecDeque::new(),
            limit,
            current_len: 0,
        }
    }

    /// Pushes a chunk into the queue, returning an error if it exceeds the limit.
    pub fn push(&mut self, chunk: Vec<u8>) -> Result<(), Full> {
        if chunk.is_empty() {
            return Ok(());
        }

        let can_push = self.chunks.is_empty() || (self.current_len + chunk.len() <= self.limit);

        if can_push {
            self.current_len += chunk.len();
            self.chunks.push_back(chunk);
            Ok(())
        } else {
            Err(Full(chunk))
        }
    }

    /// Pops the first chunk from the queue.
    pub fn pop(&mut self) -> Option<Vec<u8>> {
        let chunk = self.chunks.pop_front()?;
        self.current_len -= chunk.len();
        Some(chunk)
    }

    /// Returns the total number of bytes currently in the queue.
    pub fn len_bytes(&self) -> usize {
        self.current_len
    }

    /// Returns the remaining capacity in the queue.
    pub fn remaining(&self) -> usize {
        self.limit.saturating_sub(self.current_len)
    }

    /// Returns true if the queue is empty.
    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }

    /// Drains chunks from the queue until the limit is reached, without splitting chunks.
    pub fn drain_coalesced(&mut self, max: usize) -> Vec<u8> {
        let mut result = Vec::new();
        if let Some(first) = self.pop() {
            result.extend(first);
            while let Some(next_chunk) = self.chunks.front() {
                if result.len() + next_chunk.len() <= max {
                    if let Some(popped) = self.pop() {
                        result.extend(popped);
                    }
                } else {
                    break;
                }
            }
        }
        result
    }
}
