//! Per-connection generation and sequence tracking that rejects duplicates and stale generations.

/// Decision made by the tracker for a given sequence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// The sequence is accepted.
    Accept,
    /// The sequence is a duplicate of one already seen in this generation's window.
    Duplicate,
    /// The sequence belongs to an older generation.
    Stale,
}

/// Tracks the highest accepted sequence and a sliding window of recently seen ones.
/// Generations start at 1; generation 0 means nothing has been accepted yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeqTracker {
    current_generation: u64,
    max_seq: u64,
    window: usize,
    seen: Vec<u64>,
}

impl SeqTracker {
    /// Creates a new tracker with the specified window size.
    pub fn new(window: usize) -> Self {
        Self {
            current_generation: 0,
            max_seq: 0,
            window,
            seen: Vec::new(),
        }
    }

    /// Processes a sequence and returns the decision based on generation and window rules.
    pub fn accept(&mut self, generation: u64, seq: u64) -> Decision {
        if generation < self.current_generation {
            return Decision::Stale;
        }

        if generation > self.current_generation {
            self.current_generation = generation;
            self.max_seq = seq;
            self.seen = vec![seq];
            return Decision::Accept;
        }

        let threshold = self.max_seq.saturating_sub(self.window as u64);

        if seq > self.max_seq {
            self.max_seq = seq;
            let new_threshold = self.max_seq.saturating_sub(self.window as u64);
            self.seen.retain(|&x| x > new_threshold);
            self.seen.push(seq);
            self.seen.sort();
            Decision::Accept
        } else if seq <= threshold {
            Decision::Duplicate
        } else {
            if self.seen.contains(&seq) {
                Decision::Duplicate
            } else {
                self.seen.push(seq);
                self.seen.sort();
                Decision::Accept
            }
        }
    }

    /// Returns the current generation of the tracker.
    pub fn generation(&self) -> u64 {
        self.current_generation
    }
}
