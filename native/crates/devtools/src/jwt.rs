//! Local JWT decoding. This module never checks or trusts the signature.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde_json::Value;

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
}

/// Decodes the header and payload of a compact token without signature verification.
pub fn decode_jwt(text: &str, _now_ms: i64) -> Result<DecodedJwt, String> {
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
    Ok(DecodedJwt {
        header,
        payload,
        signature: parts[2].to_string(),
        signing_input: format!("{}.{}", parts[0], parts[1]),
    })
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
