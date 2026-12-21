//! A one-shot signal that opens when the adapter says it is initialized, or fails when the launch is refused.

use std::sync::{Condvar, Mutex};

enum GateState {
    Waiting,
    Open,
    Failed(String),
}

/// Waits until `open` or `fail` is called. Only the first call counts.
pub struct Gate {
    state: Mutex<GateState>,
    changed: Condvar,
}

impl Default for Gate {
    fn default() -> Self {
        Self::new()
    }
}

impl Gate {
    /// A gate that is still waiting.
    pub fn new() -> Self {
        Self {
            state: Mutex::new(GateState::Waiting),
            changed: Condvar::new(),
        }
    }

    fn settle(&self, next: GateState) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if matches!(*state, GateState::Waiting) {
            *state = next;
            self.changed.notify_all();
        }
    }

    /// Opens the gate.
    pub fn open(&self) {
        self.settle(GateState::Open);
    }

    /// Fails the gate with the message a waiter returns.
    pub fn fail(&self, message: String) {
        self.settle(GateState::Failed(message));
    }

    /// Blocks until the gate is opened or failed.
    pub fn wait(&self) -> Result<(), String> {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        loop {
            match &*state {
                GateState::Waiting => {
                    state = self
                        .changed
                        .wait(state)
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                }
                GateState::Open => return Ok(()),
                GateState::Failed(message) => return Err(message.clone()),
            }
        }
    }
}
