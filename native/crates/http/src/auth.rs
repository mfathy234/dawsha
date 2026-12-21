//! Applies supported HTTP authentication modes to request URL and headers.

use serde_json::Value;
use std::collections::BTreeMap;

/// Applies bearer, basic, or API key authentication described by Electron JSON.
pub fn apply_auth(
    auth: &Value,
    url: &mut String,
    headers: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    let kind = auth.get("type").and_then(Value::as_str).unwrap_or("none");
    match kind {
        "none" | "inherit" => Ok(()),
        "bearer" => {
            let token = field(auth, "token");
            headers.insert("authorization".into(), format!("Bearer {token}"));
            Ok(())
        }
        "basic" => {
            let raw = format!("{}:{}", field(auth, "username"), field(auth, "password"));
            headers.insert(
                "authorization".into(),
                format!("Basic {}", base64(raw.as_bytes())),
            );
            Ok(())
        }
        "apikey" => {
            let key = field(auth, "key");
            let value = field(auth, "value");
            if auth.get("addTo").and_then(Value::as_str) == Some("query") {
                let separator = if url.contains('?') { "&" } else { "?" };
                url.push_str(&format!("{separator}{}={}", percent(key), percent(value)));
            } else {
                headers.insert(key.to_ascii_lowercase(), value.into());
            }
            Ok(())
        }
        "ntlm" => Err("NTLM authentication is not supported.".into()),
        "digest" => Err("Digest authentication requires a server challenge.".into()),
        "oauth2" => Err("Fetch the OAuth token before sending this request.".into()),
        "aws" => Err("AWS signature authentication is not supported by this transport yet.".into()),
        _ => Err("The authentication type is not supported.".into()),
    }
}

fn field<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}
fn percent(value: &str) -> String {
    value
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}
fn base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut result = String::new();
    for chunk in input.chunks(3) {
        let a = u32::from(chunk[0]);
        let b = chunk.get(1).copied().map(u32::from).unwrap_or(0);
        let c = chunk.get(2).copied().map(u32::from).unwrap_or(0);
        let n = (a << 16) | (b << 8) | c;
        for (index, pad) in [
            (18, false),
            (12, false),
            (6, chunk.len() < 2),
            (0, chunk.len() < 3),
        ] {
            result.push(if pad {
                '='
            } else {
                char::from(TABLE[((n >> index) & 63) as usize])
            });
        }
    }
    result
}
