//! Terminal scrollback lines capped by total UTF-8 bytes.
use std::collections::VecDeque;

/// Lines kept oldest first; the oldest are dropped once the byte cap is passed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scrollback {
    lines: VecDeque<String>,
    cap: usize,
    current_bytes: usize,
    evicted_count: u64,
}

impl Scrollback {
    /// Create a new scrollback with a byte capacity.
    pub fn new(cap: usize) -> Self {
        Self {
            lines: VecDeque::new(),
            cap,
            current_bytes: 0,
            evicted_count: 0,
        }
    }

    /// Push a line and evict oldest lines if capacity is exceeded.
    pub fn push(&mut self, line: String) {
        let len = line.len();
        self.lines.push_back(line);
        self.current_bytes += len;

        while self.current_bytes > self.cap && self.lines.len() > 1 {
            if let Some(removed) = self.lines.pop_front() {
                self.current_bytes -= removed.len();
                self.evicted_count += 1;
            }
        }
    }

    /// Return an iterator over the lines in the scrollback.
    pub fn lines(&self) -> impl Iterator<Item = &str> {
        self.lines.iter().map(|s| s.as_str())
    }

    /// Get a line by its index.
    pub fn get(&self, index: usize) -> Option<&str> {
        self.lines.get(index).map(|s| s.as_str())
    }

    /// Return the number of lines in the scrollback.
    pub fn len(&self) -> usize {
        self.lines.len()
    }

    /// Check if the scrollback is empty.
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// Return the total number of bytes in the current lines.
    pub fn bytes(&self) -> usize {
        self.current_bytes
    }

    /// Return the byte capacity of the scrollback.
    pub fn cap(&self) -> usize {
        self.cap
    }

    /// Return the number of lines evicted so far.
    pub fn evicted(&self) -> u64 {
        self.evicted_count
    }

    /// Clear all lines and reset eviction count.
    pub fn clear(&mut self) {
        self.lines.clear();
        self.current_bytes = 0;
        self.evicted_count = 0;
    }
}
