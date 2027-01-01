//! Encryption of saved logins: the cipher trait and safeStorage's Windows format.

#[cfg(windows)]
use serde_json::Value;
#[cfg(windows)]
use std::fs;
use std::path::{Path, PathBuf};

/// Encrypts and decrypts vault records using the operating-system keystore.
pub trait Cipher {
    /// Reports whether secure storage is available.
    fn available(&self) -> bool;
    /// Encrypts serialized login data.
    fn encrypt(&self, plaintext: &[u8]) -> Result<Vec<u8>, String>;
    /// Decrypts a vault record.
    fn decrypt(&self, ciphertext: &[u8]) -> Result<Vec<u8>, String>;
}

/// The `Local State` file Dawsha 1 keeps in its user-data folder.
pub fn local_state_path(user_data: &Path) -> PathBuf {
    user_data.join("Local State")
}

/// safeStorage-compatible Windows cipher backed by the app's Local State key.
#[cfg(windows)]
pub struct LocalStateCipher {
    key: [u8; 32],
}

#[cfg(windows)]
impl LocalStateCipher {
    /// Opens the Local State file inside a Dawsha 1 user-data folder supplied by the caller.
    pub fn from_user_data(user_data: &Path) -> Result<Self, String> {
        Self::from_local_state(&local_state_path(user_data))
    }

    /// Opens a Dawsha 1 Local State file without consulting any home-folder defaults.
    pub fn from_local_state(path: &Path) -> Result<Self, String> {
        let text = fs::read_to_string(path)
            .map_err(|_| "Dawsha 1's Local State file could not be read.".to_string())?;
        let value: Value = serde_json::from_str(&text)
            .map_err(|_| "Dawsha 1's Local State file is not valid JSON.".to_string())?;
        let encoded = value
            .pointer("/os_crypt/encrypted_key")
            .and_then(Value::as_str)
            .ok_or_else(|| "Dawsha 1's saved account key is missing.".to_string())?;
        let wrapped = decode_base64(encoded)?;
        if !wrapped.starts_with(b"DPAPI") {
            return Err("Dawsha 1's saved account key has an unsupported format.".to_string());
        }
        let clear = dawsha_winsafe::unprotect(&wrapped[5..])?;
        let key: [u8; 32] = clear
            .try_into()
            .map_err(|_| "Dawsha 1's saved account key has an unsupported length.".to_string())?;
        Ok(Self { key })
    }
}

#[cfg(windows)]
impl Cipher for LocalStateCipher {
    fn available(&self) -> bool {
        true
    }
    fn encrypt(&self, plaintext: &[u8]) -> Result<Vec<u8>, String> {
        use aes_gcm::{
            aead::{Aead, KeyInit},
            Aes256Gcm, Nonce,
        };
        let cipher = Aes256Gcm::new_from_slice(&self.key)
            .map_err(|_| "The account key is invalid.".to_string())?;
        let nonce = fresh_nonce()?;
        let encrypted = cipher
            .encrypt(Nonce::from_slice(&nonce), plaintext)
            .map_err(|_| "The login could not be encrypted.".to_string())?;
        let mut result = b"v10".to_vec();
        result.extend_from_slice(&nonce);
        result.extend_from_slice(&encrypted);
        Ok(result)
    }
    fn decrypt(&self, ciphertext: &[u8]) -> Result<Vec<u8>, String> {
        use aes_gcm::{
            aead::{Aead, KeyInit},
            Aes256Gcm, Nonce,
        };
        if ciphertext.len() < 31 || !ciphertext.starts_with(b"v10") {
            return Err("The saved login has an unsupported format.".to_string());
        }
        let cipher = Aes256Gcm::new_from_slice(&self.key)
            .map_err(|_| "The account key is invalid.".to_string())?;
        cipher
            .decrypt(Nonce::from_slice(&ciphertext[3..15]), &ciphertext[15..])
            .map_err(|_| "The saved login could not be unlocked.".to_string())
    }
}

#[cfg(windows)]
fn fresh_nonce() -> Result<[u8; 12], String> {
    let mut nonce = [0; 12];
    getrandom::getrandom(&mut nonce)
        .map_err(|_| "A secure encryption nonce could not be created.".to_string())?;
    Ok(nonce)
}

/// Standard base64 with optional padding, as Dawsha 1 writes `encrypted_key`.
pub fn decode_base64(input: &str) -> Result<Vec<u8>, String> {
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut output = Vec::new();
    let mut buffer = 0u32;
    let mut bits = 0u32;
    for byte in input.bytes().take_while(|byte| *byte != b'=') {
        let value = alphabet
            .iter()
            .position(|candidate| *candidate == byte)
            .ok_or_else(|| "Dawsha 1's saved account key is malformed.".to_string())?;
        buffer = (buffer << 6)
            | u32::try_from(value)
                .map_err(|_| "Dawsha 1's saved account key is malformed.".to_string())?;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            output.push(((buffer >> bits) & 255) as u8);
        }
    }
    Ok(output)
}

/// Standard base64 with `=` padding.
pub fn encode_base64(input: &[u8]) -> String {
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut output = String::new();
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(chunk.get(1).copied().unwrap_or(0));
        let b2 = u32::from(chunk.get(2).copied().unwrap_or(0));
        let triple = (b0 << 16) | (b1 << 8) | b2;
        for index in 0..4 {
            if index <= chunk.len() {
                let shift = 18 - 6 * index;
                output.push(char::from(alphabet[((triple >> shift) & 63) as usize]));
            } else {
                output.push('=');
            }
        }
    }
    output
}
