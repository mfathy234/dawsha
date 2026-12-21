//! Symmetric and RSA encryption operations used by the Tools workspace.

use aes_gcm::{aead::Aead, Aes128Gcm, Aes256Gcm, KeyInit, Nonce};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use chacha20poly1305::ChaCha20Poly1305;
use pbkdf2::pbkdf2_hmac;
use rand::RngCore;
use rsa::pkcs8::{DecodePrivateKey, DecodePublicKey};
use rsa::{Oaep, RsaPrivateKey, RsaPublicKey};
use sha2::Sha256;

/// Request values for the Encrypt & decrypt tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CryptoRequest {
    /// Electron algorithm identifier.
    pub algorithm: String,
    /// Whether the input is ciphertext.
    pub decrypt: bool,
    /// Plaintext or encoded ciphertext.
    pub input: String,
    /// Hex or Base64 output format.
    pub hex_output: bool,
    /// Hex or Base64 key format.
    pub hex_key: bool,
    /// Symmetric key value.
    pub key: String,
    /// Passphrase for PBKDF2.
    pub passphrase: String,
    /// Hex salt for PBKDF2.
    pub salt: String,
    /// PBKDF2 iteration count.
    pub iterations: u32,
    /// Optional AAD used by authenticated modes.
    pub aad: String,
    /// RSA public key in PEM format.
    pub public_key: String,
    /// RSA private key in PEM format.
    pub private_key: String,
}

impl CryptoRequest {
    /// Creates a request with the Electron PBKDF2 defaults and hex key format.
    pub fn new(algorithm: &str, input: &str) -> Self {
        Self {
            algorithm: algorithm.into(),
            decrypt: false,
            input: input.into(),
            hex_output: false,
            hex_key: true,
            key: String::new(),
            passphrase: String::new(),
            salt: "000102030405060708090a0b0c0d0e0f".into(),
            iterations: 100_000,
            aad: String::new(),
            public_key: String::new(),
            private_key: String::new(),
        }
    }

    /// Returns a copy configured to decrypt the previous result.
    pub fn as_decrypt_request(&self) -> Self {
        let mut request = self.clone();
        request.decrypt = true;
        request
    }
}

/// Successful local encryption output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CryptoResult {
    /// Encoded ciphertext or decrypted UTF-8 text.
    pub output: String,
    /// Hex IV when ciphertext does not include it.
    pub iv: Option<String>,
}

/// Secret storage supplied by the application caller.
pub trait SecretStore {
    /// Stores a named key in the caller's protected secret store.
    fn save(&mut self, name: &str, algorithm: &str, secret: &[u8]) -> Result<(), String>;
    /// Retrieves a key from the caller's protected secret store.
    fn load(&self, name: &str) -> Result<Option<Vec<u8>>, String>;
    /// Removes a key from the caller's protected secret store.
    fn delete(&mut self, name: &str) -> Result<(), String>;
}

/// Encrypts or decrypts with the supported Electron-compatible algorithms.
pub fn encrypt(request: &CryptoRequest) -> Result<CryptoResult, String> {
    if request.input.is_empty() {
        return Ok(CryptoResult {
            output: String::new(),
            iv: None,
        });
    }
    if request.input.len() > 5 * 1024 * 1024 {
        return Err("The input is larger than 5 MB.".into());
    }
    match request.algorithm.as_str() {
        "aes-256-gcm" | "aes-128-gcm" | "chacha20-poly1305" | "pbkdf2-gcm" => aead(request),
        "rsa-oaep" => rsa(request),
        other => Err(format!("{other} is not supported by this native build.")),
    }
}

fn aead(request: &CryptoRequest) -> Result<CryptoResult, String> {
    let mut key = if request.algorithm == "pbkdf2-gcm" {
        if request.passphrase.is_empty() {
            return Err("Enter a passphrase.".into());
        }
        if request.iterations == 0 || request.iterations > 2_000_000 {
            return Err("Iterations must be between 1 and 2,000,000.".into());
        }
        let salt = decode_hex(&request.salt)?;
        if salt.is_empty() {
            return Err("Enter a salt as hex, or choose New salt.".into());
        }
        let mut derived = vec![0; 32];
        pbkdf2_hmac::<Sha256>(
            request.passphrase.as_bytes(),
            &salt,
            request.iterations,
            &mut derived,
        );
        derived
    } else {
        decode_key(request)?
    };
    let mut nonce = [0u8; 12];
    let mut body;
    if request.decrypt {
        let bytes = decode_output(request)?;
        if bytes.len() < 12 + 16 {
            return Err("This data is too short to hold an IV and ciphertext. Check the format and the Combine option.".into());
        }
        nonce.copy_from_slice(&bytes[..12]);
        body = bytes[12..].to_vec();
    } else {
        rand::rngs::OsRng
            .try_fill_bytes(&mut nonce)
            .map_err(|_| "Secure random generation failed.")?;
        body = request.input.as_bytes().to_vec();
    }
    let aad = request.aad.as_bytes();
    let result = match request.algorithm.as_str() {
        "aes-128-gcm" => {
            let cipher =
                Aes128Gcm::new_from_slice(&key).map_err(|_| "AES-128 needs a 16-byte key.")?;
            if request.decrypt {
                cipher
                    .decrypt(Nonce::from_slice(&nonce), body.as_ref())
                    .map_err(|_| "Couldn't decrypt. Check the key or data.")?
            } else {
                cipher
                    .encrypt(
                        Nonce::from_slice(&nonce),
                        aes_gcm::aead::Payload { msg: &body, aad },
                    )
                    .map_err(|_| "Couldn't encrypt. Check the key and options.")?
            }
        }
        "chacha20-poly1305" => {
            let cipher = ChaCha20Poly1305::new_from_slice(&key)
                .map_err(|_| "ChaCha20-Poly1305 needs a 32-byte key.")?;
            if request.decrypt {
                cipher
                    .decrypt(
                        Nonce::from_slice(&nonce),
                        aes_gcm::aead::Payload { msg: &body, aad },
                    )
                    .map_err(|_| "Couldn't decrypt. Check the key or data.")?
            } else {
                cipher
                    .encrypt(
                        Nonce::from_slice(&nonce),
                        aes_gcm::aead::Payload { msg: &body, aad },
                    )
                    .map_err(|_| "Couldn't encrypt. Check the key and options.")?
            }
        }
        _ => {
            let cipher =
                Aes256Gcm::new_from_slice(&key).map_err(|_| "AES-256 needs a 32-byte key.")?;
            if request.decrypt {
                cipher
                    .decrypt(
                        Nonce::from_slice(&nonce),
                        aes_gcm::aead::Payload { msg: &body, aad },
                    )
                    .map_err(|_| "Couldn't decrypt. Check the key or data.")?
            } else {
                cipher
                    .encrypt(
                        Nonce::from_slice(&nonce),
                        aes_gcm::aead::Payload { msg: &body, aad },
                    )
                    .map_err(|_| "Couldn't encrypt. Check the key and options.")?
            }
        }
    };
    key.fill(0);
    if request.decrypt {
        return Ok(CryptoResult {
            output: String::from_utf8(result)
                .map_err(|_| "Decrypted bytes are not valid UTF-8 text.")?,
            iv: None,
        });
    }
    body.clear();
    let mut combined = nonce.to_vec();
    combined.extend(result);
    Ok(CryptoResult {
        output: encode_output(&combined, request.hex_output),
        iv: None,
    })
}

fn rsa(request: &CryptoRequest) -> Result<CryptoResult, String> {
    if request.decrypt {
        let key = RsaPrivateKey::from_pkcs8_pem(&request.private_key)
            .map_err(|_| "That isn't a valid RSA private key.")?;
        let output = key
            .decrypt(Oaep::new::<Sha256>(), &decode_output(request)?)
            .map_err(|_| "Couldn't decrypt. Check the private key.")?;
        Ok(CryptoResult {
            output: String::from_utf8(output)
                .map_err(|_| "Decrypted bytes are not valid UTF-8 text.")?,
            iv: None,
        })
    } else {
        let key = RsaPublicKey::from_public_key_pem(&request.public_key)
            .map_err(|_| "That isn't a valid RSA public key.")?;
        let output = key
            .encrypt(
                &mut rand::rngs::OsRng,
                Oaep::new::<Sha256>(),
                request.input.as_bytes(),
            )
            .map_err(|_| "This text is too long for RSA. Use AES for longer text.")?;
        Ok(CryptoResult {
            output: encode_output(&output, request.hex_output),
            iv: None,
        })
    }
}

fn decode_key(request: &CryptoRequest) -> Result<Vec<u8>, String> {
    if request.hex_key {
        decode_hex(&request.key)
    } else {
        STANDARD
            .decode(request.key.trim())
            .map_err(|_| "The key is not valid Base64.".into())
    }
}
fn decode_output(request: &CryptoRequest) -> Result<Vec<u8>, String> {
    if request.hex_output {
        decode_hex(&request.input)
    } else {
        STANDARD
            .decode(request.input.trim())
            .map_err(|_| "The input is not valid Base64.".into())
    }
}
fn encode_output(bytes: &[u8], hex: bool) -> String {
    if hex {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    } else {
        STANDARD.encode(bytes)
    }
}
fn decode_hex(text: &str) -> Result<Vec<u8>, String> {
    let clean: Vec<u8> = text
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();
    if !clean.len().is_multiple_of(2) {
        return Err("Hex input must have an even number of characters.".into());
    }
    clean
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let digits = std::str::from_utf8(pair)
                .map_err(|_| "Invalid hex characters. Use pairs of 0-9 and a-f.")?;
            u8::from_str_radix(digits, 16)
                .map_err(|_| "Invalid hex characters. Use pairs of 0-9 and a-f.".into())
        })
        .collect()
}
