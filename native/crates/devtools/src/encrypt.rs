//! Symmetric and RSA encryption operations used by the Tools workspace.

use aes::{Aes192, Aes256};
use aes_gcm::aead::consts::U12;
use aes_gcm::{aead::Aead, Aes128Gcm, Aes256Gcm, AesGcm, KeyInit, Nonce};
use base64::engine::general_purpose::{STANDARD, URL_SAFE, URL_SAFE_NO_PAD};
use base64::Engine;
use cbc::cipher::{
    block_padding::Pkcs7, BlockDecryptMut, BlockEncryptMut, KeyIvInit, StreamCipher,
};
use chacha20poly1305::ChaCha20Poly1305;
use des::TdesEde3;
use hmac::{Hmac, Mac};
use pbkdf2::pbkdf2_hmac;
use rand::RngCore;
use rsa::pkcs8::{DecodePrivateKey, DecodePublicKey};
use rsa::{Oaep, RsaPrivateKey, RsaPublicKey};
use scrypt::Params as ScryptParams;

type Aes192Gcm = AesGcm<Aes192, U12>;
use sha2::Sha256;

/// Request values for the Encrypt & decrypt tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CryptoRequest {
    /// Dawsha 1 algorithm identifier.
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
    /// Scrypt cost exponent base N; Dawsha 1 uses 16,384 by default.
    pub cost: u32,
    /// Whether the IV is supplied explicitly rather than generated.
    pub iv_mode: bool,
    /// Hexadecimal custom IV.
    pub iv: String,
    /// Whether the IV is prefixed to ciphertext.
    pub combine: bool,
    /// Optional AAD used by authenticated modes.
    pub aad: String,
    /// RSA public key in PEM format.
    pub public_key: String,
    /// RSA private key in PEM format.
    pub private_key: String,
}

impl CryptoRequest {
    /// Creates a request with the Dawsha 1 PBKDF2 defaults and hex key format.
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
            cost: 16_384,
            iv_mode: false,
            iv: String::new(),
            combine: true,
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

/// Encrypts or decrypts with the supported Dawsha 1 compatible algorithms.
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
        "aes-256-gcm" | "aes-192-gcm" | "aes-128-gcm" | "chacha20-poly1305" | "pbkdf2-gcm"
        | "scrypt-gcm" => aead(request),
        "aes-256-cbc" => {
            block_cipher::<cbc::Encryptor<Aes256>, cbc::Decryptor<Aes256>>(request, 16, true)
        }
        "aes-256-ctr" => ctr_cipher(request),
        "3des" => triple_des(request),
        "fernet" => fernet(request),
        "rsa-oaep" => rsa(request),
        other => Err(format!("{other} is not supported by this native build.")),
    }
}

fn triple_des(request: &CryptoRequest) -> Result<CryptoResult, String> {
    if !request.decrypt {
        return Err(
            "3DES is legacy and works for decrypt only. Switch to Decrypt to read old data.".into(),
        );
    }
    let key = decode_key(request)?;
    if key.len() != 24 {
        return Err("A 3DES key must be 24 bytes.".into());
    }
    let data = decode_output(request)?;
    if data.len() < 16 || !data.len().is_multiple_of(8) {
        return Err(format!(
            "3DES data comes in 8-byte blocks. This data is {} bytes.",
            data.len()
        ));
    }
    let iv = data
        .get(..8)
        .ok_or_else(|| "The 3DES IV is missing.".to_string())?;
    let ciphertext = data
        .get(8..)
        .ok_or_else(|| "The 3DES ciphertext is missing.".to_string())?;
    let mut clear = ciphertext.to_vec();
    let plain = cbc::Decryptor::<TdesEde3>::new_from_slices(&key, iv)
        .map_err(|_| "The 3DES key or IV has the wrong size.".to_string())?
        .decrypt_padded_mut::<Pkcs7>(&mut clear)
        .map_err(|_| "The 3DES data could not be decrypted with this key.".to_string())?;
    let output = String::from_utf8(plain.to_vec())
        .map_err(|_| "The decrypted text is not valid UTF-8.".to_string())?;
    Ok(CryptoResult { output, iv: None })
}

fn aead(request: &CryptoRequest) -> Result<CryptoResult, String> {
    let mut key = if request.algorithm == "pbkdf2-gcm" || request.algorithm == "scrypt-gcm" {
        if request.passphrase.is_empty() {
            return Err("Enter a passphrase.".into());
        }
        let salt = decode_hex(&request.salt)?;
        if salt.is_empty() {
            return Err("Enter a salt as hex, or choose New salt.".into());
        }
        let mut derived = vec![0; 32];
        if request.algorithm == "scrypt-gcm" {
            let cost = request.cost;
            if cost < 2 || !cost.is_power_of_two() || cost > 131_072 {
                return Err("Cost must be a power of 2 from 2 through 131,072.".into());
            }
            let log_n =
                u8::try_from(cost.trailing_zeros()).map_err(|_| "The scrypt cost is invalid.")?;
            let params =
                ScryptParams::new(log_n, 8, 1, 32).map_err(|_| "The scrypt cost is invalid.")?;
            scrypt::scrypt(request.passphrase.as_bytes(), &salt, &params, &mut derived)
                .map_err(|_| "The passphrase key could not be derived.")?;
        } else {
            if request.iterations == 0 || request.iterations > 2_000_000 {
                return Err("Iterations must be between 1 and 2,000,000.".into());
            }
            pbkdf2_hmac::<Sha256>(
                request.passphrase.as_bytes(),
                &salt,
                request.iterations,
                &mut derived,
            );
        }
        derived
    } else {
        decode_key(request)?
    };
    let (nonce, body) = iv_and_body(request, 12, 16)?;
    let aad = request.aad.as_bytes();
    let result = match request.algorithm.as_str() {
        "aes-128-gcm" => {
            let cipher =
                Aes128Gcm::new_from_slice(&key).map_err(|_| "AES-128 needs a 16-byte key.")?;
            if request.decrypt {
                cipher
                    .decrypt(
                        Nonce::from_slice(&nonce),
                        aes_gcm::aead::Payload { msg: &body, aad },
                    )
                    .map_err(|_| "Couldn't decrypt. Check the key, data or AAD.")?
            } else {
                cipher
                    .encrypt(
                        Nonce::from_slice(&nonce),
                        aes_gcm::aead::Payload { msg: &body, aad },
                    )
                    .map_err(|_| "Couldn't encrypt. Check the key and options.")?
            }
        }
        "aes-192-gcm" => {
            let cipher =
                Aes192Gcm::new_from_slice(&key).map_err(|_| "AES-192 needs a 24-byte key.")?;
            if request.decrypt {
                cipher
                    .decrypt(
                        Nonce::from_slice(&nonce),
                        aes_gcm::aead::Payload { msg: &body, aad },
                    )
                    .map_err(|_| "Couldn't decrypt. Check the key, data or AAD.")?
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
    let mut combined = if request.combine {
        nonce.clone()
    } else {
        Vec::new()
    };
    combined.extend(result);
    Ok(CryptoResult {
        output: encode_output(&combined, request.hex_output),
        iv: (!request.combine).then(|| encode_output(&nonce, true)),
    })
}

fn iv_and_body(
    request: &CryptoRequest,
    size: usize,
    min_body: usize,
) -> Result<(Vec<u8>, Vec<u8>), String> {
    if request.decrypt {
        let data = decode_output(request)?;
        let iv_size = if request.combine { size } else { 0 };
        if !request.combine && !request.iv_mode {
            return Err("This data has no IV attached. Choose Custom and enter the IV, or tick Combine IV + ciphertext + tag.".into());
        }
        if data.len() < iv_size + min_body {
            return Err("This data is too short to hold an IV and ciphertext. Check the format and Combine option.".into());
        }
        let iv = if request.combine {
            data[..size].to_vec()
        } else {
            decode_iv(request, size)?
        };
        Ok((iv, data[iv_size..].to_vec()))
    } else {
        let iv = if request.iv_mode {
            decode_iv(request, size)?
        } else {
            let mut iv = vec![0; size];
            rand::rngs::OsRng
                .try_fill_bytes(&mut iv)
                .map_err(|_| "Secure random generation failed.")?;
            iv
        };
        Ok((iv, request.input.as_bytes().to_vec()))
    }
}

fn decode_iv(request: &CryptoRequest, size: usize) -> Result<Vec<u8>, String> {
    let iv = decode_hex(&request.iv)?;
    if iv.len() != size {
        return Err(format!(
            "The IV must be {} bytes ({} hex characters).",
            size,
            size * 2
        ));
    }
    Ok(iv)
}

fn block_cipher<E, D>(
    request: &CryptoRequest,
    iv_size: usize,
    padded: bool,
) -> Result<CryptoResult, String>
where
    E: BlockEncryptMut + KeyIvInit,
    D: BlockDecryptMut + KeyIvInit,
{
    let key = decode_key(request)?;
    if key.len() != 32 {
        return Err("AES-256 needs a 32-byte key.".into());
    }
    let (iv, body) = iv_and_body(request, iv_size, if request.decrypt { 16 } else { 0 })?;
    let output = if request.decrypt {
        let mut bytes = body;
        D::new_from_slices(&key, &iv)
            .map_err(|_| "AES-256-CBC needs a 32-byte key and 16-byte IV.")?
            .decrypt_padded_mut::<Pkcs7>(&mut bytes)
            .map_err(|_| "Couldn't decrypt. Check the key, IV or data.")?
            .to_vec()
    } else {
        let mut bytes = body;
        let length = bytes.len();
        bytes.resize(length.saturating_add(16), 0);
        let encrypted = E::new_from_slices(&key, &iv)
            .map_err(|_| "AES-256-CBC needs a 32-byte key and 16-byte IV.")?
            .encrypt_padded_mut::<Pkcs7>(&mut bytes, length)
            .map_err(|_| "Couldn't encrypt. Check the key and options.")?;
        encrypted.to_vec()
    };
    finish_non_aead(request, iv, output, padded)
}

fn ctr_cipher(request: &CryptoRequest) -> Result<CryptoResult, String> {
    let mut key = decode_key(request)?;
    if key.len() != 32 {
        return Err("AES-256 needs a 32-byte key.".into());
    }
    let (iv, mut body) = iv_and_body(request, 16, 0)?;
    let mut counter = ctr::Ctr128BE::<Aes256>::new_from_slices(&key, &iv)
        .map_err(|_| "AES-256-CTR needs a 32-byte key and 16-byte IV.")?;
    counter.apply_keystream(&mut body);
    key.fill(0);
    if request.decrypt {
        Ok(CryptoResult {
            output: String::from_utf8(body)
                .map_err(|_| "Decrypted bytes are not valid UTF-8 text.")?,
            iv: None,
        })
    } else {
        finish_non_aead(request, iv, body, false)
    }
}

fn finish_non_aead(
    request: &CryptoRequest,
    iv: Vec<u8>,
    body: Vec<u8>,
    _padded: bool,
) -> Result<CryptoResult, String> {
    if request.decrypt {
        return Ok(CryptoResult {
            output: String::from_utf8(body)
                .map_err(|_| "Decrypted bytes are not valid UTF-8 text.")?,
            iv: None,
        });
    }
    let mut output = if request.combine {
        iv.clone()
    } else {
        Vec::new()
    };
    output.extend(body);
    Ok(CryptoResult {
        output: encode_output(&output, request.hex_output),
        iv: (!request.combine).then(|| encode_output(&iv, true)),
    })
}

fn fernet(request: &CryptoRequest) -> Result<CryptoResult, String> {
    type HmacSha256 = Hmac<Sha256>;
    let key = STANDARD
        .decode(request.key.trim())
        .or_else(|_| URL_SAFE.decode(request.key.trim()))
        .or_else(|_| URL_SAFE_NO_PAD.decode(request.key.trim()))
        .map_err(|_| "That isn't a valid Fernet key.".to_owned())?;
    if key.len() != 32 {
        return Err("Fernet needs a 32-byte URL-safe Base64 key.".into());
    }
    if request.decrypt {
        let token = URL_SAFE
            .decode(request.input.trim())
            .or_else(|_| URL_SAFE_NO_PAD.decode(request.input.trim()))
            .map_err(|_| "That isn't a Fernet token.".to_owned())?;
        if token.len() < 73 || token[0] != 0x80 {
            return Err("That isn't a Fernet token.".into());
        }
        let (signed, mac) = token.split_at(token.len() - 32);
        let mut verifier = <HmacSha256 as Mac>::new_from_slice(&key[..16])
            .map_err(|_| "That isn't a Fernet key.")?;
        verifier.update(signed);
        verifier.verify_slice(mac).map_err(|_| {
            "The token's signature doesn't match. The key is wrong, or the token was changed."
        })?;
        let iv = &token[9..25];
        let mut encrypted = token[25..token.len() - 32].to_vec();
        let clear = cbc::Decryptor::<aes::Aes128>::new_from_slices(&key[16..], iv)
            .map_err(|_| "That isn't a Fernet token.")?
            .decrypt_padded_mut::<Pkcs7>(&mut encrypted)
            .map_err(|_| "That isn't a Fernet token.")?
            .to_vec();
        Ok(CryptoResult {
            output: String::from_utf8(clear)
                .map_err(|_| "The result isn't readable text.".to_owned())?,
            iv: None,
        })
    } else {
        let mut iv = [0u8; 16];
        rand::rngs::OsRng
            .try_fill_bytes(&mut iv)
            .map_err(|_| "Secure random generation failed.")?;
        let mut encrypted = request.input.as_bytes().to_vec();
        let length = encrypted.len();
        encrypted.resize(length.saturating_add(16), 0);
        let encrypted = cbc::Encryptor::<aes::Aes128>::new_from_slices(&key[16..], &iv)
            .map_err(|_| "That isn't a Fernet key.")?
            .encrypt_padded_mut::<Pkcs7>(&mut encrypted, length)
            .map_err(|_| "Couldn't encrypt the Fernet token.")?;
        let seconds = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|_| "The system clock is unavailable.")?
            .as_secs();
        let mut body = vec![0x80];
        body.extend(seconds.to_be_bytes());
        body.extend(iv);
        body.extend(encrypted);
        let mut signer = <HmacSha256 as Mac>::new_from_slice(&key[..16])
            .map_err(|_| "That isn't a Fernet key.")?;
        signer.update(&body);
        body.extend(signer.finalize().into_bytes());
        Ok(CryptoResult {
            output: URL_SAFE.encode(body),
            iv: None,
        })
    }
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
