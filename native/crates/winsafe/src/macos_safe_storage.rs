//! Reads what Dawsha 1 saved on macOS through Electron's safeStorage: AES-128-CBC with a key made from a keychain password.

use std::ffi::c_void;
use std::process::Command;
use std::sync::OnceLock;

const PREFIX: &[u8] = b"v10";
const SERVICE: &str = "Dawsha Safe Storage";
const SALT: &[u8] = b"saltysalt";
const ROUNDS: u32 = 1003;
const BLOCK: usize = 16;
const PBKDF2: u32 = 2;
const HMAC_SHA1: u32 = 1;
const DECRYPT: u32 = 1;
const AES: u32 = 0;
const PKCS7_PADDING: u32 = 1;

/// Kept with its failure, so macOS asks the person at most once each time the app runs.
static KEY: OnceLock<Result<[u8; 16], String>> = OnceLock::new();

#[link(name = "System")]
extern "C" {
    fn CCKeyDerivationPBKDF(
        algorithm: u32,
        password: *const c_void,
        password_len: usize,
        salt: *const u8,
        salt_len: usize,
        prf: u32,
        rounds: u32,
        derived: *mut u8,
        derived_len: usize,
    ) -> i32;
    fn CCCrypt(
        operation: u32,
        algorithm: u32,
        options: u32,
        key: *const c_void,
        key_len: usize,
        iv: *const c_void,
        data: *const c_void,
        data_len: usize,
        out: *mut c_void,
        out_len: usize,
        moved: *mut usize,
    ) -> i32;
}

fn password() -> Result<Vec<u8>, String> {
    let output = Command::new("/usr/bin/security")
        .args(["find-generic-password", "-s", SERVICE, "-w"])
        .output()
        .map_err(|_| "The login keychain could not be accessed.".to_string())?;
    if !output.status.success() {
        return Err("Dawsha 1's key could not be read from the login keychain.".into());
    }
    let password = output.stdout.strip_suffix(b"\n").unwrap_or(&output.stdout);
    Ok(password.to_vec())
}

#[allow(unsafe_code)]
fn derive(password: &[u8]) -> Result<[u8; 16], String> {
    let mut key = [0u8; 16];
    // SAFETY: every pointer comes from a live slice and is passed with that slice's length.
    let status = unsafe {
        CCKeyDerivationPBKDF(
            PBKDF2,
            password.as_ptr().cast(),
            password.len(),
            SALT.as_ptr(),
            SALT.len(),
            HMAC_SHA1,
            ROUNDS,
            key.as_mut_ptr(),
            key.len(),
        )
    };
    if status == 0 {
        Ok(key)
    } else {
        Err("Dawsha 1's key could not be prepared.".into())
    }
}

#[allow(unsafe_code)]
fn crypt(operation: u32, key: &[u8; 16], data: &[u8]) -> Result<Vec<u8>, String> {
    let iv = [b' '; BLOCK];
    let mut out = vec![0u8; data.len() + BLOCK];
    let mut moved = 0usize;
    // SAFETY: every pointer comes from a live slice and is passed with that slice's length; the IV is one block.
    let status = unsafe {
        CCCrypt(
            operation,
            AES,
            PKCS7_PADDING,
            key.as_ptr().cast(),
            key.len(),
            iv.as_ptr().cast(),
            data.as_ptr().cast(),
            data.len(),
            out.as_mut_ptr().cast(),
            out.len(),
            &mut moved,
        )
    };
    if status != 0 {
        return Err("The saved login could not be unlocked.".into());
    }
    out.truncate(moved);
    Ok(out)
}

fn decrypt(key: &[u8; 16], record: &[u8]) -> Result<Vec<u8>, String> {
    let body = record
        .strip_prefix(PREFIX)
        .ok_or_else(|| "The saved login has an unsupported format.".to_string())?;
    if body.is_empty() || body.len() % BLOCK != 0 {
        return Err("The saved login is incomplete.".into());
    }
    crypt(DECRYPT, key, body)
}

pub(super) fn unprotect(record: &[u8]) -> Result<Vec<u8>, String> {
    let key = KEY
        .get_or_init(|| password().and_then(|password| derive(&password)))
        .as_ref()
        .map_err(Clone::clone)?;
    decrypt(key, record)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made apart from this code: `openssl enc -aes-128-cbc` with the key PBKDF2 gives for "peanuts".
    const RECORD: &str = "763130239fec0f63063d25930c53195828b2164fc7205f8a40b3ac0491979d81effa4f";

    fn bytes(hex: &str) -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn reads_a_dawsha_1_record() {
        let key = derive(b"peanuts").unwrap();
        assert_eq!(decrypt(&key, &bytes(RECORD)).unwrap(), b"made-up-old-login");
    }

    #[test]
    fn refuses_other_and_cut_records() {
        let key = derive(b"peanuts").unwrap();
        let record = bytes(RECORD);
        assert!(decrypt(&key, &record[..record.len() - 1]).is_err());
        assert!(decrypt(&key, b"v10").is_err());
        assert!(decrypt(&key, b"v11 something else").is_err());
    }
}
