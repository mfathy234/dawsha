//! The algorithms of the Encrypt & decrypt tool, as the released app lists and describes them.

use base64::engine::general_purpose::STANDARD;
use base64::Engine;

/// How an algorithm works, which decides the fields it needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CipherKind {
    /// AES-GCM.
    Gcm,
    /// AES-CBC.
    Cbc,
    /// AES-CTR.
    Ctr,
    /// ChaCha20-Poly1305.
    ChaCha,
    /// Triple DES, decrypt only.
    TripleDes,
    /// AES-GCM with a PBKDF2 key.
    Pbkdf2,
    /// AES-GCM with a scrypt key.
    Scrypt,
    /// RSA-OAEP.
    Rsa,
    /// Fernet token.
    Fernet,
    /// SHA-2 digest.
    Hash,
    /// Keyed SHA-2 digest.
    Hmac,
    /// MD5 digest.
    Md5,
    /// Base64.
    Base64,
    /// Base64url.
    Base64Url,
    /// Hexadecimal.
    Hex,
    /// Percent encoding.
    Url,
}

impl CipherKind {
    /// Needs a key typed or generated.
    pub fn keyed(self) -> bool {
        matches!(
            self,
            Self::Gcm
                | Self::Cbc
                | Self::Ctr
                | Self::ChaCha
                | Self::TripleDes
                | Self::Hmac
                | Self::Fernet
        )
    }
    /// Derives its key from a passphrase.
    pub fn passphrase(self) -> bool {
        matches!(self, Self::Pbkdf2 | Self::Scrypt)
    }
    /// Takes an IV.
    pub fn uses_iv(self) -> bool {
        matches!(
            self,
            Self::Gcm | Self::Cbc | Self::Ctr | Self::ChaCha | Self::Pbkdf2 | Self::Scrypt
        )
    }
    /// Takes additional authenticated data.
    pub fn uses_aad(self) -> bool {
        matches!(self, Self::Gcm | Self::ChaCha | Self::Pbkdf2 | Self::Scrypt)
    }
    /// Has no Base64 / Hex choice.
    pub fn no_format(self) -> bool {
        matches!(
            self,
            Self::Fernet | Self::Base64 | Self::Base64Url | Self::Hex | Self::Url
        )
    }
    /// Cannot be reversed.
    pub fn one_way(self) -> bool {
        matches!(self, Self::Hash | Self::Hmac | Self::Md5)
    }
}

/// One entry of the algorithm picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Algorithm {
    /// The released app's identifier, also stored with a saved key.
    pub id: &'static str,
    /// Name in the picker.
    pub name: &'static str,
    /// How it works.
    pub kind: CipherKind,
    /// Key or digest size in bits.
    pub bits: usize,
    /// Picker group.
    pub group: &'static str,
    /// The sentence under the picker.
    pub help: &'static str,
    /// A warning word beside the name.
    pub tag: Option<&'static str>,
}

impl Algorithm {
    /// The picker button's text.
    pub fn label(&self) -> String {
        match self.tag {
            Some(tag) => format!("{} · {}", self.name, tag.split(',').next().unwrap_or(tag)),
            None => self.name.into(),
        }
    }

    /// Bytes a key must have; zero when any length works.
    pub fn key_bytes_needed(&self) -> usize {
        match self.kind {
            CipherKind::Fernet => 32,
            CipherKind::TripleDes => 24,
            CipherKind::Hmac => 0,
            _ => self.bits / 8,
        }
    }
}

const fn row(
    group: &'static str,
    id: &'static str,
    name: &'static str,
    kind: CipherKind,
    bits: usize,
    help: &'static str,
) -> Algorithm {
    Algorithm {
        id,
        name,
        kind,
        bits,
        group,
        help,
        tag: None,
    }
}

const fn tagged(mut algorithm: Algorithm, tag: &'static str) -> Algorithm {
    algorithm.tag = Some(tag);
    algorithm
}

const SYM: &str = "Symmetric";
const PASS: &str = "From a passphrase";
const ONE: &str = "One-way";
const ENC: &str = "Encodings";

static ALGORITHMS: [Algorithm; 21] = [
    row(
        SYM,
        "aes-256-gcm",
        "AES-256-GCM",
        CipherKind::Gcm,
        256,
        "Authenticated encryption for most data. It also detects any change to the message.",
    ),
    row(
        SYM,
        "aes-192-gcm",
        "AES-192-GCM",
        CipherKind::Gcm,
        192,
        "Same as AES-256-GCM with a shorter key. Pick it when a system asks for 192 bits.",
    ),
    row(
        SYM,
        "aes-128-gcm",
        "AES-128-GCM",
        CipherKind::Gcm,
        128,
        "Fast and still strong. Fine when 128-bit keys are enough.",
    ),
    row(
        SYM,
        "aes-256-cbc",
        "AES-256-CBC",
        CipherKind::Cbc,
        256,
        "Older mode with no authentication tag. Use it to read existing data.",
    ),
    row(
        SYM,
        "aes-256-ctr",
        "AES-256-CTR",
        CipherKind::Ctr,
        256,
        "Stream-style mode with no tag. Never reuse an IV with the same key.",
    ),
    row(
        SYM,
        "chacha20-poly1305",
        "ChaCha20-Poly1305",
        CipherKind::ChaCha,
        256,
        "Fast authenticated encryption, good where AES hardware is missing.",
    ),
    tagged(
        row(
            SYM,
            "3des",
            "3DES",
            CipherKind::TripleDes,
            192,
            "Legacy cipher. Decrypt only, to read old data.",
        ),
        "legacy, decrypt only",
    ),
    row(
        PASS,
        "pbkdf2-gcm",
        "AES-GCM + PBKDF2",
        CipherKind::Pbkdf2,
        256,
        "Turns a passphrase into a key, then encrypts with AES-256-GCM.",
    ),
    row(
        PASS,
        "scrypt-gcm",
        "AES-GCM + scrypt",
        CipherKind::Scrypt,
        256,
        "Like PBKDF2, but it costs memory, so it is harder to brute force.",
    ),
    row(
        "Public key",
        "rsa-oaep",
        "RSA-OAEP (SHA-256)",
        CipherKind::Rsa,
        2048,
        "Encrypt with a public key, decrypt with the private key. Best for short secrets.",
    ),
    row(
        "Tokens",
        "fernet",
        "Fernet",
        CipherKind::Fernet,
        256,
        "A signed, timestamped token. Common in Python services.",
    ),
    row(
        ONE,
        "sha-256",
        "SHA-256",
        CipherKind::Hash,
        256,
        "A one-way fingerprint of the text. Use it to compare data.",
    ),
    row(
        ONE,
        "sha-384",
        "SHA-384",
        CipherKind::Hash,
        384,
        "A longer one-way fingerprint of the text.",
    ),
    row(
        ONE,
        "sha-512",
        "SHA-512",
        CipherKind::Hash,
        512,
        "The longest SHA-2 fingerprint. Fast on 64-bit machines.",
    ),
    row(
        ONE,
        "hmac-sha256",
        "HMAC-SHA256",
        CipherKind::Hmac,
        256,
        "A hash that needs a secret key. Use it to sign webhooks.",
    ),
    row(
        ONE,
        "hmac-sha512",
        "HMAC-SHA512",
        CipherKind::Hmac,
        512,
        "HMAC with a longer hash. Same use as HMAC-SHA256.",
    ),
    tagged(
        row(
            ONE,
            "md5",
            "MD5",
            CipherKind::Md5,
            128,
            "Legacy fingerprint. Use it for checksums only, never for security.",
        ),
        "legacy",
    ),
    row(
        ENC,
        "base64",
        "Base64",
        CipherKind::Base64,
        0,
        "Turns bytes into text. It is not encryption.",
    ),
    row(
        ENC,
        "base64url",
        "Base64url",
        CipherKind::Base64Url,
        0,
        "Base64 that is safe in URLs and tokens. It is not encryption.",
    ),
    row(
        ENC,
        "hex",
        "Hex",
        CipherKind::Hex,
        0,
        "Shows bytes as 0-9 and a-f. It is not encryption.",
    ),
    row(
        ENC,
        "url",
        "URL encode",
        CipherKind::Url,
        0,
        "Escapes text for use in a URL. It is not encryption.",
    ),
];

/// Every algorithm, in picker order.
pub fn algorithms() -> &'static [Algorithm] {
    &ALGORITHMS
}

/// The algorithm named `id`, or the first one.
pub fn algorithm(id: &str) -> &'static Algorithm {
    ALGORITHMS
        .iter()
        .find(|entry| entry.id == id)
        .unwrap_or(&ALGORITHMS[0])
}

/// IV length in bytes.
pub fn iv_length(kind: CipherKind) -> usize {
    match kind {
        CipherKind::Cbc | CipherKind::Ctr => 16,
        CipherKind::TripleDes => 8,
        _ => 12,
    }
}

/// Reads hex, ignoring white space.
pub(crate) fn from_hex(text: &str) -> Result<Vec<u8>, String> {
    let digits: Option<Vec<u32>> = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| c.to_digit(16))
        .collect();
    let bad = || "That isn't valid hex. Use pairs of 0-9 and a-f.".to_string();
    let digits = digits
        .filter(|d| d.len().is_multiple_of(2))
        .ok_or_else(bad)?;
    digits
        .chunks(2)
        .map(|pair| match pair {
            [high, low] => u8::try_from(high * 16 + low).map_err(|_| bad()),
            _ => Err(bad()),
        })
        .collect()
}

/// Reads Base64 or Base64url, with or without padding.
pub(crate) fn from_base64(text: &str) -> Result<Vec<u8>, String> {
    let mut clean: String = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            '-' => '+',
            '_' => '/',
            other => other,
        })
        .collect();
    clean.truncate(clean.trim_end_matches('=').len());
    while !clean.len().is_multiple_of(4) {
        clean.push('=');
    }
    STANDARD
        .decode(clean)
        .map_err(|_| "That isn't valid Base64.".into())
}

/// The bytes of a typed key, or `None` when it cannot be read.
pub fn decode_key(text: &str, base64: bool) -> Option<Vec<u8>> {
    let bytes = if base64 {
        from_base64(text.trim())
    } else {
        from_hex(text)
    };
    bytes.ok().filter(|bytes| !bytes.is_empty())
}

/// Writes key bytes as Base64 or hex.
pub fn encode_key(bytes: &[u8], base64: bool) -> String {
    if base64 {
        STANDARD.encode(bytes)
    } else {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }
}

/// The bytes of a typed key, checked against what `algorithm` needs.
pub(crate) fn key_bytes(algorithm: &Algorithm, raw: &str, base64: bool) -> Result<Vec<u8>, String> {
    let raw = raw.trim();
    let base64 = base64 || algorithm.kind == CipherKind::Fernet;
    let need = algorithm.key_bytes_needed();
    if raw.is_empty() {
        return Err("Enter a key, or choose Generate key.".into());
    }
    if !base64 {
        let hex: String = raw.chars().filter(|c| !c.is_whitespace()).collect();
        if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err("The key has characters that are not hex. Use 0-9 and a-f.".into());
        }
        let length = hex.len();
        if need != 0 && length != need * 2 {
            return Err(format!(
                "{} needs {} hex characters ({need} bytes). This key has {length}.",
                algorithm.name,
                need * 2
            ));
        }
        if !length.is_multiple_of(2) {
            return Err(format!(
                "A hex key needs an even number of characters. This one has {length}."
            ));
        }
        return from_hex(&hex);
    }
    let bytes = from_base64(raw)?;
    if need != 0 && bytes.len() != need {
        return Err(format!(
            "{} needs {need} bytes ({} Base64 characters). This key decodes to {} bytes.",
            algorithm.name,
            need.div_ceil(3) * 4,
            bytes.len()
        ));
    }
    Ok(bytes)
}

fn pem_problem(text: &str, private: bool) -> Option<String> {
    let (label, head) = if private {
        ("private", "PRIVATE")
    } else {
        ("public", "PUBLIC")
    };
    if text.trim().is_empty() {
        return Some(format!("Paste or generate a {label} key."));
    }
    (!text.contains(&format!("-----BEGIN {head} KEY-----")))
        .then(|| format!("The {label} key must start with -----BEGIN {head} KEY-----."))
}

pub(crate) fn pem_check(text: &str, private: bool) -> Result<(), String> {
    pem_problem(text, private).map_or(Ok(()), Err)
}

/// What the line under the key says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KeyInfo {
    /// What this key is, always shown.
    pub hint: String,
    /// What is wrong with the typed key.
    pub error: Option<String>,
    /// Said when the typed key fits.
    pub ok: bool,
}

/// The hint, and the verdict on what is typed so far. `pem` is the key this direction uses.
pub fn key_info(
    algorithm: &Algorithm,
    decrypt: bool,
    key: &str,
    base64: bool,
    pem: &str,
) -> KeyInfo {
    let mut info = KeyInfo::default();
    let kind = algorithm.kind;
    if kind.passphrase() {
        info.hint = "Any passphrase works. A longer one is stronger.".into();
    } else if kind == CipherKind::Rsa {
        info.hint = "Encrypt with the public key. Decrypt with the private key.".into();
        if !pem.trim().is_empty() {
            info.error = pem_problem(pem, decrypt);
        }
    } else if kind.keyed() {
        let need = algorithm.key_bytes_needed();
        let base64_shown = base64 || kind == CipherKind::Fernet;
        info.hint = if kind == CipherKind::Hmac {
            "Any length works. 32 bytes or more is a good choice.".into()
        } else {
            let shape = if base64_shown {
                format!("{} Base64 characters", need.div_ceil(3) * 4)
            } else {
                format!("{} hex characters", need * 2)
            };
            let safe = if kind == CipherKind::Fernet {
                " · URL-safe Base64"
            } else {
                ""
            };
            format!("{need} bytes · {shape}{safe}")
        };
        if !key.trim().is_empty() {
            match key_bytes(algorithm, key, base64) {
                Ok(_) => info.ok = true,
                Err(error) => info.error = Some(error),
            }
        }
    }
    info
}
