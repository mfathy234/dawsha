//! Local JWT decoding. This module never checks or trusts the signature.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::{DateTime, Utc};
use hmac::{Hmac, Mac};
use p256::elliptic_curve::sec1::ToSec1Point;
use p256::pkcs8::DecodePublicKey as DecodeCurvePublicKey;
use rsa::pkcs8::DecodePublicKey as DecodeRsaPublicKey;
use rsa::{BigUint, Pkcs1v15Sign, Pss, RsaPublicKey};
use serde_json::Value;
use sha2::{Digest, Sha256, Sha384, Sha512};

/// A readable JWT time claim.
#[derive(Debug, Clone, PartialEq)]
pub struct JwtClaimTime {
    /// The claim name.
    pub claim: String,
    /// The Unix timestamp in seconds.
    pub seconds: i64,
    /// The timestamp formatted as UTC ISO 8601.
    pub iso: String,
    /// The timestamp relative to the decode time.
    pub relative: String,
}

/// The time-based state of a decoded JWT payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JwtState {
    /// The expiration time has passed.
    Expired,
    /// The token is not expired and has an expiration time.
    Valid,
    /// The not-before time is still in the future.
    NotYetValid,
    /// The token has no numeric expiration time.
    NoExpiry,
}

/// Verifies a supported compact JWT signature locally.
pub fn verify_jwt(decoded: &DecodedJwt, key: &str) -> Result<bool, String> {
    let algorithm = decoded
        .header
        .get("alg")
        .and_then(Value::as_str)
        .filter(|algorithm| !algorithm.is_empty())
        .ok_or_else(|| "The token has no signing algorithm.".to_string())?;
    if algorithm == "none" {
        return Err(
            "This token is unsigned (alg none), so there is no signature to verify.".into(),
        );
    }
    if key.trim().is_empty() {
        return Err("Enter a secret or public key to verify the signature.".into());
    }
    let signature = URL_SAFE_NO_PAD
        .decode(&decoded.signature)
        .map_err(|_| "The signature is not valid base64url.".to_string())?;
    let message = decoded.signing_input.as_bytes();
    match algorithm {
        "HS256" => verify_hmac256(key, message, &signature),
        "HS384" => verify_hmac384(key, message, &signature),
        "HS512" => verify_hmac512(key, message, &signature),
        "RS256" => verify_rsa256(key, message, &signature, false),
        "RS384" => verify_rsa384(key, message, &signature, false),
        "RS512" => verify_rsa512(key, message, &signature, false),
        "PS256" => verify_rsa256(key, message, &signature, true),
        "PS384" => verify_rsa384(key, message, &signature, true),
        "PS512" => verify_rsa512(key, message, &signature, true),
        "ES256" => verify_es256(key, message, &signature),
        "ES384" => verify_es384(key, message, &signature),
        "ES512" => verify_es512(key, message, &signature),
        _ => Err(format!(
            "The algorithm {algorithm} is not supported for verification."
        )),
    }
}

macro_rules! hmac_verifier {
    ($name:ident, $digest:ty) => {
        fn $name(key: &str, message: &[u8], signature: &[u8]) -> Result<bool, String> {
            let mut mac = Hmac::<$digest>::new_from_slice(key.as_bytes())
                .map_err(|_| "The secret could not be used for verification.".to_string())?;
            mac.update(message);
            Ok(mac.verify_slice(signature).is_ok())
        }
    };
}

hmac_verifier!(verify_hmac256, Sha256);
hmac_verifier!(verify_hmac384, Sha384);
hmac_verifier!(verify_hmac512, Sha512);

macro_rules! rsa_verifier {
    ($name:ident, $digest:ty) => {
        fn $name(key: &str, message: &[u8], signature: &[u8], pss: bool) -> Result<bool, String> {
            let trimmed = key.trim();
            if trimmed.contains("BEGIN PRIVATE KEY") || trimmed.contains("BEGIN RSA PRIVATE KEY") {
                return Err("Paste the public key, not the private key.".into());
            }
            let public = if trimmed.starts_with('{') {
                rsa_jwk(trimmed)?
            } else if trimmed.contains("BEGIN RSA PUBLIC KEY") {
                return Err("This is a PKCS#1 key. Convert it to a PEM that starts with BEGIN PUBLIC KEY, or paste it as a JWK.".into());
            } else {
                RsaPublicKey::from_public_key_pem(trimmed)
                    .map_err(|_| "Paste a public key in PEM form (BEGIN PUBLIC KEY) or as a JWK.".to_string())?
            };
            let digest = <$digest>::digest(message);
            let result = if pss {
                public.verify(Pss::new::<$digest>(), &digest, signature)
            } else {
                public.verify(Pkcs1v15Sign::new::<$digest>(), &digest, signature)
            };
            Ok(result.is_ok())
        }
    };
}

rsa_verifier!(verify_rsa256, Sha256);
rsa_verifier!(verify_rsa384, Sha384);
rsa_verifier!(verify_rsa512, Sha512);

fn ecdsa_key_point(key: &str, curve: &str) -> Result<Vec<u8>, String> {
    let trimmed = key.trim();
    if trimmed.contains("BEGIN PRIVATE KEY") || trimmed.contains("BEGIN EC PRIVATE KEY") {
        return Err("Paste the public key, not the private key.".into());
    }
    if !trimmed.starts_with('{') {
        return Ok(Vec::new());
    }
    let jwk: Value = serde_json::from_str(trimmed)
        .map_err(|_| "The key looks like a JWK but is not valid JSON.".to_string())?;
    if jwk.get("kty").and_then(Value::as_str) != Some("EC")
        || jwk.get("crv").and_then(Value::as_str) != Some(curve)
    {
        return Err(format!("Paste an EC public key for {curve}."));
    }
    let component = |name: &str| -> Result<Vec<u8>, String> {
        let value = jwk
            .get(name)
            .and_then(Value::as_str)
            .ok_or_else(|| "The EC JWK is missing its public key values.".to_string())?;
        URL_SAFE_NO_PAD
            .decode(value)
            .map_err(|_| "The EC JWK contains an invalid public key value.".to_string())
    };
    let mut point = vec![4];
    point.extend(component("x")?);
    point.extend(component("y")?);
    Ok(point)
}

fn verify_es256(key: &str, message: &[u8], signature: &[u8]) -> Result<bool, String> {
    let encoded = ecdsa_key_point(key, "P-256")?;
    let point = if encoded.is_empty() {
        let public = p256::PublicKey::from_public_key_pem(key.trim()).map_err(|_| {
            "Paste a public key in PEM form (BEGIN PUBLIC KEY) or as a JWK.".to_string()
        })?;
        public.to_sec1_point(false).as_bytes().to_vec()
    } else {
        encoded
    };
    let public = p256::ecdsa::VerifyingKey::from_sec1_bytes(&point)
        .map_err(|_| "The public key is not a valid P-256 key.".to_string())?;
    let signature = p256::ecdsa::Signature::from_slice(signature)
        .map_err(|_| "The signature is not valid for ES256.".to_string())?;
    use p256::ecdsa::signature::Verifier;
    Ok(public.verify(message, &signature).is_ok())
}

fn verify_es384(key: &str, message: &[u8], signature: &[u8]) -> Result<bool, String> {
    let encoded = ecdsa_key_point(key, "P-384")?;
    let point = if encoded.is_empty() {
        let public = p384::PublicKey::from_public_key_pem(key.trim()).map_err(|_| {
            "Paste a public key in PEM form (BEGIN PUBLIC KEY) or as a JWK.".to_string()
        })?;
        public.to_sec1_point(false).as_bytes().to_vec()
    } else {
        encoded
    };
    let public = p384::ecdsa::VerifyingKey::from_sec1_bytes(&point)
        .map_err(|_| "The public key is not a valid P-384 key.".to_string())?;
    let signature = p384::ecdsa::Signature::from_slice(signature)
        .map_err(|_| "The signature is not valid for ES384.".to_string())?;
    use p384::ecdsa::signature::Verifier;
    Ok(public.verify(message, &signature).is_ok())
}

fn verify_es512(key: &str, message: &[u8], signature: &[u8]) -> Result<bool, String> {
    let encoded = ecdsa_key_point(key, "P-521")?;
    let point = if encoded.is_empty() {
        let public = p521::PublicKey::from_public_key_pem(key.trim()).map_err(|_| {
            "Paste a public key in PEM form (BEGIN PUBLIC KEY) or as a JWK.".to_string()
        })?;
        public.to_sec1_point(false).as_bytes().to_vec()
    } else {
        encoded
    };
    let public = p521::ecdsa::VerifyingKey::from_sec1_bytes(&point)
        .map_err(|_| "The public key is not a valid P-521 key.".to_string())?;
    let signature = p521::ecdsa::Signature::from_slice(signature)
        .map_err(|_| "The signature is not valid for ES512.".to_string())?;
    use p521::ecdsa::signature::Verifier;
    Ok(public.verify(message, &signature).is_ok())
}

fn rsa_jwk(text: &str) -> Result<RsaPublicKey, String> {
    let jwk: Value = serde_json::from_str(text)
        .map_err(|_| "The key looks like a JWK but is not valid JSON.".to_string())?;
    if jwk.get("kty").and_then(Value::as_str) != Some("RSA") {
        return Err("Paste an RSA public key in PEM form or as a JWK.".into());
    }
    let decode_component = |name: &str| -> Result<Vec<u8>, String> {
        let value = jwk
            .get(name)
            .and_then(Value::as_str)
            .ok_or_else(|| "The RSA JWK is missing its public key values.".to_string())?;
        URL_SAFE_NO_PAD
            .decode(value)
            .map_err(|_| "The RSA JWK contains an invalid public key value.".to_string())
    };
    let modulus = BigUint::from_bytes_be(&decode_component("n")?);
    let exponent = BigUint::from_bytes_be(&decode_component("e")?);
    RsaPublicKey::new(modulus, exponent)
        .map_err(|_| "The RSA JWK does not contain a usable public key.".to_string())
}

/// Decoded JWT JSON sections and the untouched signature text.
#[derive(Debug, Clone, PartialEq)]
pub struct DecodedJwt {
    /// Decoded JSON header object.
    pub header: Value,
    /// Decoded JSON payload object.
    pub payload: Value,
    /// Signature segment exactly as supplied.
    pub signature: String,
    /// Header and payload segments joined by a dot.
    pub signing_input: String,
    /// Numeric `exp`, `iat` and `nbf` claims in Electron display order.
    pub times: Vec<JwtClaimTime>,
    /// Current validity derived from `exp` and `nbf`.
    pub state: JwtState,
}

/// Decodes the header and payload of a compact token without signature verification.
pub fn decode_jwt(text: &str, now_ms: i64) -> Result<DecodedJwt, String> {
    let mut token = text.trim().trim_matches(['"', '\'']).trim().to_string();
    if token
        .get(..7)
        .is_some_and(|head| head.eq_ignore_ascii_case("bearer "))
    {
        token = token.chars().skip(7).collect::<String>().trim().to_string();
    }
    token.retain(|ch| !ch.is_whitespace());
    if token.is_empty() {
        return Err("Paste a token to decode it.".into());
    }
    let parts: Vec<&str> = token.split('.').collect();
    if parts.len() != 3 {
        return Err("This is not a JWT. A token has three parts separated by dots.".into());
    }
    let header = json_object(parts[0], "header")?;
    let payload = json_object(parts[1], "payload")?;
    let times = claim_times(&payload, now_ms);
    let state = jwt_state(&payload, now_ms);
    Ok(DecodedJwt {
        header,
        payload,
        signature: parts[2].to_string(),
        signing_input: format!("{}.{}", parts[0], parts[1]),
        times,
        state,
    })
}

/// Finds the first compact JWT in a header, body, or other text.
pub fn find_jwt_in_text(text: &str) -> Option<String> {
    text.split(|character: char| {
        !(character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.'))
    })
    .find(|candidate| {
        let mut parts = candidate.split('.');
        candidate.starts_with("eyJ")
            && parts.next().is_some_and(|header| header.len() > 3)
            && parts.next().is_some_and(|payload| !payload.is_empty())
            && parts.next().is_some()
            && parts.next().is_none()
    })
    .map(str::to_owned)
}

fn claim_times(payload: &Value, now_ms: i64) -> Vec<JwtClaimTime> {
    ["exp", "iat", "nbf"]
        .into_iter()
        .filter_map(|claim| {
            let seconds = payload.get(claim)?.as_i64()?;
            let date = DateTime::<Utc>::from_timestamp(seconds, 0)?;
            let delta = seconds.saturating_sub(now_ms.div_euclid(1000));
            let span = delta.unsigned_abs();
            let (unit, name) = [
                (86_400_u64, "day"),
                (3_600, "hour"),
                (60, "minute"),
                (1, "second"),
            ]
            .into_iter()
            .find(|(unit, _)| span >= *unit)
            .unwrap_or((1, "second"));
            let count = span / unit;
            let text = format!("{} {}{}", count, name, if count == 1 { "" } else { "s" });
            let relative = if span == 0 {
                "now".into()
            } else if delta > 0 {
                format!("in {text}")
            } else {
                format!("{text} ago")
            };
            Some(JwtClaimTime {
                claim: claim.into(),
                seconds,
                iso: date.to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
                relative,
            })
        })
        .collect()
}

fn jwt_state(payload: &Value, now_ms: i64) -> JwtState {
    let now_seconds = now_ms.div_euclid(1000);
    if payload
        .get("exp")
        .and_then(Value::as_i64)
        .is_some_and(|exp| exp <= now_seconds)
    {
        return JwtState::Expired;
    }
    if payload
        .get("nbf")
        .and_then(Value::as_i64)
        .is_some_and(|nbf| nbf > now_seconds)
    {
        return JwtState::NotYetValid;
    }
    if payload.get("exp").and_then(Value::as_i64).is_some() {
        JwtState::Valid
    } else {
        JwtState::NoExpiry
    }
}

fn json_object(part: &str, label: &str) -> Result<Value, String> {
    let bytes = URL_SAFE_NO_PAD
        .decode(part)
        .map_err(|_| format!("The {label} is not valid base64url JSON."))?;
    let value: Value = serde_json::from_slice(&bytes)
        .map_err(|_| format!("The {label} is not valid base64url JSON."))?;
    if !value.is_object() {
        return Err(format!("The {label} is not a JSON object."));
    }
    Ok(value)
}
