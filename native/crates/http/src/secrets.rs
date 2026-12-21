//! Caller-owned secret access interface; this crate never selects a credential store.

/// Supplies secret lookup and storage to HTTP features that require credentials.
pub trait SecretProvider {
    /// Reads a secret value by scope and key.
    fn get(&self, scope: &str, key: &str) -> Result<Option<String>, String>;
    /// Stores a secret value by scope and key.
    fn set(&self, scope: &str, key: &str, value: &str) -> Result<(), String>;
}
