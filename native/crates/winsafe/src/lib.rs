//! Safe, narrow access to Windows DPAPI for application encryption keys.

/// Protects bytes with the current Windows user's DPAPI key.
#[cfg(windows)]
pub fn protect(input: &[u8]) -> Result<Vec<u8>, String> {
    dpapi(input, true)
}

/// Unprotects bytes with the current Windows user's DPAPI key.
#[cfg(windows)]
pub fn unprotect(input: &[u8]) -> Result<Vec<u8>, String> {
    dpapi(input, false)
}

/// Returns an unsupported-platform error outside Windows.
#[cfg(not(windows))]
pub fn protect(_input: &[u8]) -> Result<Vec<u8>, String> {
    Err("Saved account encryption is available only on Windows.".to_string())
}

/// Returns an unsupported-platform error outside Windows.
#[cfg(not(windows))]
pub fn unprotect(_input: &[u8]) -> Result<Vec<u8>, String> {
    Err("Saved account encryption is available only on Windows.".to_string())
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn dpapi(input: &[u8], protect: bool) -> Result<Vec<u8>, String> {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB,
    };
    let input_len =
        u32::try_from(input.len()).map_err(|_| "The encrypted key is too large.".to_string())?;
    let source = CRYPT_INTEGER_BLOB {
        cbData: input_len,
        pbData: input.as_ptr() as *mut u8,
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: `source` borrows the live `input` slice for the duration of the call, and DPAPI only reads it.
    // On success DPAPI initializes `output` with `cbData` bytes at `pbData`, which are copied out below and then
    // released exactly once with LocalFree, whose return value is checked (null means the buffer was freed).
    unsafe {
        let result = if protect {
            CryptProtectData(&source, None, None, None, None, 0, &mut output)
        } else {
            CryptUnprotectData(&source, None, None, None, None, 0, &mut output)
        };
        if result.is_err() {
            return Err(if protect {
                "Windows could not protect the account key.".to_string()
            } else {
                "Windows could not unlock the saved account key.".to_string()
            });
        }
        let bytes = if output.cbData == 0 || output.pbData.is_null() {
            Vec::new()
        } else {
            std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec()
        };
        let freed = LocalFree(Some(HLOCAL(output.pbData.cast())));
        if !freed.0.is_null() {
            return Err("Windows could not release a temporary key buffer.".to_string());
        }
        Ok(bytes)
    }
}
