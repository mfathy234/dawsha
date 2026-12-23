//! One request of the Encrypt & decrypt tool, answered as the released app answers it. Nothing
//! here logs or keeps keys, plaintext or ciphertext.

use crate::catalog::{self, Algorithm, CipherKind};
use crate::encrypt::{encrypt, CryptoRequest};
use base64::engine::general_purpose::{STANDARD, URL_SAFE};
use base64::Engine;
use hmac::{Hmac, Mac};
use md5::Md5;
use sha2::{Digest, Sha256, Sha384, Sha512};

const MAX_INPUT_BYTES: usize = 5 * 1024 * 1024;
const MAX_ITERATIONS: u32 = 2_000_000;
const MAX_COST: u32 = 131_072;

/// Everything the page knows when it asks for an answer. It has no `Debug` on purpose.
#[derive(Clone, Default)]
pub struct CipherRequest {
    /// Algorithm identifier.
    pub algorithm: String,
    /// Whether the input is to be decrypted or decoded.
    pub decrypt: bool,
    /// Plaintext or encoded data.
    pub input: String,
    /// Encrypted bytes are read and written as hex instead of Base64.
    pub hex_output: bool,
    /// The typed key is Base64 instead of hex.
    pub base64_key: bool,
    /// Symmetric key.
    pub key: String,
    /// Passphrase.
    pub passphrase: String,
    /// Hex salt.
    pub salt: String,
    /// PBKDF2 iterations or scrypt cost, as typed.
    pub iterations: String,
    /// The IV is typed instead of random.
    pub custom_iv: bool,
    /// Hex IV.
    pub iv: String,
    /// Additional authenticated data.
    pub aad: String,
    /// The IV travels in front of the data.
    pub combine: bool,
    /// RSA public key, PEM.
    pub public_key: String,
    /// RSA private key, PEM.
    pub private_key: String,
}

/// A successful answer.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct CipherOutput {
    /// The result text.
    pub output: String,
    /// Hex IV, when it is not part of the output.
    pub iv: Option<String>,
}

/// Why there is no answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CipherError {
    /// A sentence for the person.
    pub message: String,
    /// A limit of the algorithm (amber) rather than a fault (red).
    pub soft: bool,
}

impl From<String> for CipherError {
    fn from(message: String) -> Self {
        Self {
            message,
            soft: false,
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn readable(bytes: Vec<u8>) -> Result<String, String> {
    String::from_utf8(bytes).map_err(|_| {
        "The result isn't readable text. If this was encrypted, the key is probably wrong.".into()
    })
}

fn encoding(kind: CipherKind, decrypt: bool, text: &str) -> Result<String, String> {
    use crate::{decode_encoding, encode_encoding, Encoding};
    match (kind, decrypt) {
        (CipherKind::Base64 | CipherKind::Base64Url, true) => readable(catalog::from_base64(text)?),
        (CipherKind::Hex, true) => readable(catalog::from_hex(text)?),
        (CipherKind::Base64, false) => encode_encoding(Encoding::Base64, text),
        (CipherKind::Base64Url, false) => encode_encoding(Encoding::Base64Url, text),
        (CipherKind::Hex, false) => encode_encoding(Encoding::Hex, text),
        (_, decrypt) => if decrypt {
            decode_encoding(Encoding::Url, text)
        } else {
            encode_encoding(Encoding::Url, text)
        }
        .map_err(|_| "That isn't a valid URL-encoded string.".into()),
    }
}

fn formatted(bytes: &[u8], as_hex: bool) -> String {
    if as_hex {
        hex(bytes)
    } else {
        STANDARD.encode(bytes)
    }
}

fn one_way(request: &CipherRequest, algorithm: &Algorithm) -> Result<String, CipherError> {
    if request.decrypt {
        return Err(CipherError {
            message: format!(
                "{} is one-way, so there is nothing to decrypt. Switch to Encrypt to compute it.",
                algorithm.name
            ),
            soft: true,
        });
    }
    let text = request.input.as_bytes();
    let digest = match (algorithm.kind, algorithm.bits) {
        (CipherKind::Md5, _) => Md5::digest(text).to_vec(),
        (CipherKind::Hmac, bits) => {
            let key = catalog::key_bytes(algorithm, &request.key, request.base64_key)?;
            let unusable = |_| "The HMAC key could not be used.".to_string();
            if bits == 256 {
                let mut mac = Hmac::<Sha256>::new_from_slice(&key).map_err(unusable)?;
                mac.update(text);
                mac.finalize().into_bytes().to_vec()
            } else {
                let mut mac = Hmac::<Sha512>::new_from_slice(&key).map_err(unusable)?;
                mac.update(text);
                mac.finalize().into_bytes().to_vec()
            }
        }
        (_, 256) => Sha256::digest(text).to_vec(),
        (_, 384) => Sha384::digest(text).to_vec(),
        _ => Sha512::digest(text).to_vec(),
    };
    Ok(formatted(&digest, request.hex_output))
}

fn number(request: &CipherRequest, scrypt: bool) -> Result<u32, String> {
    let noun = if scrypt { "Cost" } else { "Iterations" };
    let typed = request.iterations.trim().parse::<f64>().ok();
    let whole = typed.filter(|n| *n >= 1.0).map(f64::floor);
    let Some(whole) = whole else {
        return Err(format!("{noun} must be a whole number above 0."));
    };
    let value = format!("{whole}").parse::<u32>().unwrap_or(u32::MAX);
    if !scrypt && value > MAX_ITERATIONS {
        return Err("This tool allows up to 2,000,000 iterations.".into());
    }
    if scrypt && value > MAX_COST {
        return Err("This tool allows up to 131,072 for cost.".into());
    }
    if scrypt && (value < 2 || !value.is_power_of_two()) {
        return Err("Cost must be a power of 2, such as 16384.".into());
    }
    Ok(value)
}

/// What a failure inside the cipher means, in the released app's words.
fn failure(algorithm: &Algorithm, decrypt: bool) -> String {
    if algorithm.kind == CipherKind::Rsa {
        return if decrypt {
            "Couldn't decrypt. This private key doesn't match the key used to encrypt.".into()
        } else {
            "This text is too long for RSA. A 2048-bit key takes up to 190 bytes. Use AES for longer text.".into()
        };
    }
    if !decrypt {
        return "Couldn't encrypt. Check the key and the options.".into();
    }
    let what = if algorithm.kind.passphrase() {
        "passphrase"
    } else {
        "key"
    };
    if algorithm.kind.uses_aad() {
        format!("Couldn't decrypt. The {what} is wrong, or the data or AAD was changed. The authentication tag didn't match.")
    } else {
        format!("Couldn't decrypt. The {what} is wrong, or the data is damaged.")
    }
}

/// Checks the typed fields first, so their messages name the field, then runs the cipher.
fn cipher(request: &CipherRequest, algorithm: &Algorithm) -> Result<CipherOutput, CipherError> {
    let kind = algorithm.kind;
    let mut inner = CryptoRequest::new(algorithm.id, &request.input);
    inner.decrypt = request.decrypt;
    inner.hex_output = request.hex_output;
    inner.hex_key = !request.base64_key;
    inner.combine = request.combine;
    inner.aad = if kind.uses_aad() {
        request.aad.clone()
    } else {
        String::new()
    };
    inner.iv_mode = request.custom_iv;
    inner.iv = request.iv.clone();
    inner.public_key = request.public_key.clone();
    inner.private_key = request.private_key.clone();
    if kind == CipherKind::TripleDes && !request.decrypt {
        return Err(CipherError {
            message:
                "3DES is legacy and works for decrypt only. Switch to Decrypt to read old data."
                    .into(),
            soft: true,
        });
    }
    if kind.passphrase() {
        if request.passphrase.is_empty() {
            return Err("Enter a passphrase.".to_string().into());
        }
        if catalog::from_hex(&request.salt)?.is_empty() {
            return Err("Enter a salt as hex, or choose New salt."
                .to_string()
                .into());
        }
        let scrypt = kind == CipherKind::Scrypt;
        let count = number(request, scrypt)?;
        inner.passphrase = request.passphrase.clone();
        inner.salt = request.salt.clone();
        if scrypt {
            inner.cost = count;
        } else {
            inner.iterations = count;
        }
    } else if kind.keyed() {
        let key = catalog::key_bytes(algorithm, &request.key, request.base64_key)?;
        inner.key = match kind {
            CipherKind::Fernet => URL_SAFE.encode(&key),
            _ if request.base64_key => STANDARD.encode(&key),
            _ => hex(&key),
        };
    } else if kind == CipherKind::Rsa {
        let pem = if request.decrypt {
            &request.private_key
        } else {
            &request.public_key
        };
        catalog::pem_check(pem, request.decrypt)?;
    }
    if kind.uses_iv() {
        let size = catalog::iv_length(kind);
        if request.decrypt && !request.combine && !request.custom_iv {
            return Err("This data has no IV attached. Choose Custom and enter the IV, or tick Combine IV + ciphertext + tag.".to_string().into());
        }
        if request.custom_iv && (!request.decrypt || !request.combine) {
            let bytes = catalog::from_hex(&request.iv)?;
            if bytes.len() != size {
                return Err(format!(
                    "The IV must be {size} bytes ({} hex characters). This one is {} bytes.",
                    size * 2,
                    bytes.len()
                )
                .into());
            }
        }
    }
    if request.decrypt && kind != CipherKind::Fernet {
        let data = if request.hex_output {
            catalog::from_hex(&request.input)
        } else {
            catalog::from_base64(&request.input)
        }
        .map_err(|_| {
            format!(
                "The input is not valid {}. Check the format above the input.",
                if request.hex_output { "hex" } else { "Base64" }
            )
        })?;
        if kind == CipherKind::TripleDes && (data.len() < 16 || !data.len().is_multiple_of(8)) {
            return Err(format!(
                "3DES data comes in 8-byte blocks. This data is {} bytes.",
                data.len()
            )
            .into());
        }
        let tag = match kind {
            CipherKind::Ctr => 0,
            _ => 16,
        };
        let front = if request.combine && kind.uses_iv() {
            catalog::iv_length(kind)
        } else {
            0
        };
        if kind.uses_iv() && data.len() < front + tag {
            return Err("This data is too short to hold an IV and ciphertext. Check the format and the Combine option.".to_string().into());
        }
        inner.input = formatted(&data, request.hex_output);
    }
    let result = encrypt(&inner).map_err(|error| {
        let said = error.starts_with("The token's signature") || error.starts_with("That isn't");
        CipherError::from(if said {
            error
        } else {
            failure(algorithm, request.decrypt)
        })
    })?;
    Ok(CipherOutput {
        output: result.output,
        iv: result.iv,
    })
}

/// Answers one request. An empty input answers with an empty output.
pub fn run_cipher(request: &CipherRequest) -> Result<CipherOutput, CipherError> {
    let algorithm = catalog::algorithm(&request.algorithm);
    if request.input.is_empty() {
        return Ok(CipherOutput::default());
    }
    if request.input.len() > MAX_INPUT_BYTES {
        return Err("The input is larger than 5 MB.".to_string().into());
    }
    let plain = |output| CipherOutput { output, iv: None };
    match algorithm.kind {
        CipherKind::Base64 | CipherKind::Base64Url | CipherKind::Hex | CipherKind::Url => Ok(
            plain(encoding(algorithm.kind, request.decrypt, &request.input)?),
        ),
        kind if kind.one_way() => one_way(request, algorithm).map(plain),
        _ => cipher(request, algorithm),
    }
}
