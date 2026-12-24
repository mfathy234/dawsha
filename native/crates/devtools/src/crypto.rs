//! Text encodings, one-way digests, and random key material for the crypto tool.

use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use hmac::{Hmac, Mac};
use md5::Md5;
use rand::RngCore;
use rsa::pkcs8::{EncodePrivateKey, EncodePublicKey, LineEnding};
use rsa::{RsaPrivateKey, RsaPublicKey};
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha384, Sha512};

/// Supported text encodings in the converter and crypto tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    /// Standard Base64 with padding.
    Base64,
    /// URL safe Base64 without padding.
    Base64Url,
    /// Hexadecimal bytes.
    Hex,
    /// Percent encoded UTF-8 text.
    Url,
}

/// Digest choices exposed by the Dawsha 1 crypto page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HashKind {
    /// SHA-1 digest.
    Sha1,
    /// SHA-256 digest.
    Sha256,
    /// SHA-384 digest.
    Sha384,
    /// SHA-512 digest.
    Sha512,
    /// HMAC with SHA-256.
    HmacSha256,
    /// HMAC with SHA-512.
    HmacSha512,
    /// Legacy MD5 digest.
    Md5,
}

/// PEM encoded RSA keys generated with the Dawsha 1 tool's 2048-bit settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RsaKeyPair {
    /// SPKI public key in PEM format.
    pub public_key: String,
    /// PKCS#8 private key in PEM format.
    pub private_key: String,
}

/// Encodes UTF-8 text using one of the available converter formats.
pub fn encode_encoding(mode: Encoding, text: &str) -> Result<String, String> {
    Ok(match mode {
        Encoding::Base64 => STANDARD.encode(text.as_bytes()),
        Encoding::Base64Url => URL_SAFE_NO_PAD.encode(text.as_bytes()),
        Encoding::Hex => hex(text.as_bytes()),
        Encoding::Url => url_encode(text),
    })
}

/// Decodes an encoding and requires the result to be valid UTF-8 text.
pub fn decode_encoding(mode: Encoding, text: &str) -> Result<String, String> {
    let bytes = match mode {
        Encoding::Base64 => STANDARD
            .decode(text.split_whitespace().collect::<String>())
            .map_err(|_| "Invalid Base64 input.".to_string())?,
        Encoding::Base64Url => URL_SAFE_NO_PAD
            .decode(text.trim().trim_end_matches('='))
            .map_err(|_| "Invalid Base64URL input.".to_string())?,
        Encoding::Hex => decode_hex(text)?,
        Encoding::Url => return url_decode(text),
    };
    String::from_utf8(bytes).map_err(|_| "Decoded bytes are not valid UTF-8 text.".to_string())
}

/// Computes a lowercase hexadecimal digest; HMAC choices require a key.
pub fn digest(kind: HashKind, text: &str, key: Option<&str>) -> Result<String, String> {
    let bytes = text.as_bytes();
    Ok(match kind {
        HashKind::Sha1 => hex(&Sha1::digest(bytes)),
        HashKind::Sha256 => hex(&Sha256::digest(bytes)),
        HashKind::Sha384 => hex(&Sha384::digest(bytes)),
        HashKind::Sha512 => hex(&Sha512::digest(bytes)),
        HashKind::Md5 => hex(&Md5::digest(bytes)),
        HashKind::HmacSha256 => hmac256(key, bytes)?,
        HashKind::HmacSha512 => hmac512(key, bytes)?,
    })
}

/// Generates cryptographically random key material as lowercase hex.
pub fn generate_key(bits: usize) -> Result<String, String> {
    if bits == 0 || !bits.is_multiple_of(8) || bits > 4096 {
        return Err("Key size must be a whole number of bytes up to 4096 bits.".into());
    }
    let mut bytes = vec![0; bits / 8];
    rand::rngs::OsRng
        .try_fill_bytes(&mut bytes)
        .map_err(|_| "Secure random key generation failed.".to_string())?;
    Ok(hex(&bytes))
}

/// Generates a 2048-bit RSA pair using SPKI public and PKCS#8 private PEM.
pub fn generate_rsa_pair() -> Result<RsaKeyPair, String> {
    let private = RsaPrivateKey::new(&mut rand::rngs::OsRng, 2048)
        .map_err(|_| "RSA key generation failed.".to_string())?;
    let public = RsaPublicKey::from(&private);
    let public_key = public
        .to_public_key_pem(LineEnding::LF)
        .map_err(|_| "RSA public key formatting failed.".to_string())?;
    let private_key = private
        .to_pkcs8_pem(LineEnding::LF)
        .map_err(|_| "RSA private key formatting failed.".to_string())?
        .to_string();
    Ok(RsaKeyPair {
        public_key,
        private_key,
    })
}

fn hmac256(key: Option<&str>, data: &[u8]) -> Result<String, String> {
    let key = key.ok_or_else(|| "Enter a secret key for HMAC.".to_string())?;
    let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes())
        .map_err(|_| "The HMAC key could not be used.".to_string())?;
    mac.update(data);
    Ok(hex(&mac.finalize().into_bytes()))
}

fn hmac512(key: Option<&str>, data: &[u8]) -> Result<String, String> {
    let key = key.ok_or_else(|| "Enter a secret key for HMAC.".to_string())?;
    let mut mac = Hmac::<Sha512>::new_from_slice(key.as_bytes())
        .map_err(|_| "The HMAC key could not be used.".to_string())?;
    mac.update(data);
    Ok(hex(&mac.finalize().into_bytes()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn decode_hex(text: &str) -> Result<Vec<u8>, String> {
    let clean: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    if !clean.len().is_multiple_of(2) {
        return Err("Hex input must have an even number of characters.".into());
    }
    let mut out = Vec::with_capacity(clean.len() / 2);
    for pair in clean.as_bytes().as_chunks::<2>().0 {
        let hi = char::from(pair[0]).to_digit(16);
        let lo = char::from(pair[1]).to_digit(16);
        match (hi, lo) {
            (Some(a), Some(b)) => out.push(((a << 4) | b) as u8),
            _ => return Err("Invalid hex characters. Use pairs of 0-9 and a-f.".into()),
        }
    }
    Ok(out)
}

fn url_encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn url_decode(text: &str) -> Result<String, String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err("Invalid URL-encoded string (malformed % escape).".into());
            }
            let pair = [bytes[i + 1], bytes[i + 2]];
            let value =
                decode_hex(std::str::from_utf8(&pair).map_err(|_| {
                    "Invalid URL-encoded string (malformed % escape).".to_string()
                })?)?;
            out.push(value[0]);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|_| "Decoded bytes are not valid UTF-8 text.".into())
}
