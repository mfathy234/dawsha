//! Supervisor client admission gate.

use std::error::Error;
use std::fmt;

/// Credential representing a shared secret.
#[derive(Clone, PartialEq, Eq)]
pub struct Credential(pub [u8; 32]);

impl fmt::Debug for Credential {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Credential(..)")
    }
}

impl Credential {
    /// Compares two credentials in constant time.
    pub fn matches(&self, other: &Credential) -> bool {
        let mut acc = 0u8;
        for i in 0..32 {
            acc |= self.0[i] ^ other.0[i];
        }
        acc == 0
    }
}

/// Errors that can occur during the handshake process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HandshakeError {
    BadCredential,
    Version { ours: u16, theirs: u16 },
}

impl fmt::Display for HandshakeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HandshakeError::BadCredential => write!(f, "Bad credential"),
            HandshakeError::Version { ours, theirs } => {
                write!(f, "Version mismatch: ours {}, theirs {}", ours, theirs)
            }
        }
    }
}

impl Error for HandshakeError {}

/// A gate that manages client admission and generation tracking.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gate {
    credential: Credential,
    version: u16,
    generation: u64,
}

impl Gate {
    /// Creates a new gate with the given credential and version.
    pub fn new(credential: Credential, version: u16) -> Self {
        Self {
            credential,
            version,
            generation: 0,
        }
    }

    /// Admits a client if the version and credential are valid.
    pub fn admit(&mut self, version: u16, credential: &Credential) -> Result<u64, HandshakeError> {
        if version != self.version {
            return Err(HandshakeError::Version {
                ours: self.version,
                theirs: version,
            });
        }
        if !self.credential.matches(credential) {
            return Err(HandshakeError::BadCredential);
        }
        self.generation += 1;
        Ok(self.generation)
    }

    /// Returns the current generation of the gate.
    pub fn current(&self) -> u64 {
        self.generation
    }

    /// Checks if a given generation is currently live and non-zero.
    pub fn is_live(&self, generation: u64) -> bool {
        self.generation > 0 && self.generation == generation
    }
}
