//! Redacts secrets from persisted response body files using byte-safe replacements.

use std::fs;
use std::path::Path;

/// Replaces literal secrets in a response body file and writes it back atomically.
pub fn redact_response_file(path: &Path, secrets: &[String]) -> Result<(), String> {
    let mut bytes =
        fs::read(path).map_err(|_| "The response body file could not be read.".to_owned())?;
    let mut variants: Vec<&str> = secrets
        .iter()
        .map(String::as_str)
        .filter(|secret| !secret.is_empty())
        .collect();
    variants.sort_by_key(|value| std::cmp::Reverse(value.len()));
    for secret in variants {
        let pattern = secret.as_bytes();
        let mut result = Vec::new();
        let mut cursor = 0;
        while cursor < bytes.len() {
            if bytes[cursor..].starts_with(pattern) {
                result.extend_from_slice("••••".as_bytes());
                cursor += pattern.len();
            } else {
                result.push(bytes[cursor]);
                cursor += 1;
            }
        }
        bytes = result;
    }
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::write(&temporary, bytes)
        .map_err(|_| "The redacted response body could not be written.".to_owned())?;
    fs::rename(&temporary, path).map_err(|_| {
        let _ = fs::remove_file(&temporary);
        "The redacted response body could not be saved.".to_owned()
    })
}
