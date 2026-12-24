//! Applies supported HTTP authentication modes to request URL and headers.

use hmac::{Hmac, Mac};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

/// Applies supported authentication described by Dawsha 1 JSON.
pub fn apply_auth(
    auth: &Value,
    url: &mut String,
    headers: &mut BTreeMap<String, String>,
) -> Result<(), String> {
    apply_auth_for_request(auth, url, headers, "GET", &[])
}

/// Applies authentication using the exact method and encoded body bytes to sign.
pub fn apply_auth_for_request(
    auth: &Value,
    url: &mut String,
    headers: &mut BTreeMap<String, String>,
    method: &str,
    body: &[u8],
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
                url.push_str(&format!(
                    "{separator}{}={}",
                    form_encode(key),
                    form_encode(value)
                ));
            } else {
                headers.insert(key.to_ascii_lowercase(), value.into());
            }
            Ok(())
        }
        "ntlm" => Err("NTLM authentication is not supported.".into()),
        "digest" => Err("Digest authentication requires a server challenge.".into()),
        "oauth2" => Err("Fetch the OAuth token before sending this request.".into()),
        "aws" => sign_aws(auth, url, headers, method, body),
        _ => Err("The authentication type is not supported.".into()),
    }
}

/// Creates an HTTP Digest authorization value from a server challenge.
pub fn digest_header(
    auth: &Value,
    challenge: &str,
    method: &str,
    url: &str,
    body: &[u8],
) -> Result<String, String> {
    let params = parse_challenge(challenge);
    let algorithm = params
        .get("algorithm")
        .map(String::as_str)
        .unwrap_or("MD5")
        .to_ascii_uppercase();
    let base_algorithm = algorithm.strip_suffix("-SESS").unwrap_or(&algorithm);
    if !["MD5", "SHA-256", "SHA-512-256"].contains(&base_algorithm) {
        return Err(format!("Unsupported digest algorithm: {algorithm}"));
    }
    let realm = params.get("realm").map(String::as_str).unwrap_or("");
    let nonce = params
        .get("nonce")
        .map(String::as_str)
        .ok_or("The Digest challenge has no nonce.")?;
    let username = field(auth, "username");
    let password = field(auth, "password");
    let uri = url::Url::parse(url).map_err(|_| "The Digest request URL is invalid.")?;
    let target = format!(
        "{}{}",
        uri.path(),
        uri.query().map(|q| format!("?{q}")).unwrap_or_default()
    );
    let cnonce = format!(
        "{:032x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    );
    let mut ha1 = digest(
        base_algorithm,
        format!("{username}:{realm}:{password}").as_bytes(),
    );
    if algorithm.ends_with("-SESS") {
        ha1 = digest(base_algorithm, format!("{ha1}:{nonce}:{cnonce}").as_bytes());
    }
    let qops = params.get("qop").map(String::as_str).unwrap_or("");
    let qop = if qops.split(',').any(|item| item.trim() == "auth") {
        "auth"
    } else if qops.split(',').any(|item| item.trim() == "auth-int") {
        "auth-int"
    } else {
        ""
    };
    if !qops.is_empty() && qop.is_empty() {
        return Err("Unsupported digest quality of protection.".into());
    }
    let entity = if qop == "auth-int" {
        format!(":{}", digest(base_algorithm, body))
    } else {
        String::new()
    };
    let ha2 = digest(
        base_algorithm,
        format!("{method}:{target}{entity}").as_bytes(),
    );
    let response = if qop.is_empty() {
        digest(base_algorithm, format!("{ha1}:{nonce}:{ha2}").as_bytes())
    } else {
        digest(
            base_algorithm,
            format!("{ha1}:{nonce}:00000001:{cnonce}:{qop}:{ha2}").as_bytes(),
        )
    };
    let quote = |value: &str| format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""));
    let mut fields = vec![
        format!("username={}", quote(username)),
        format!("realm={}", quote(realm)),
        format!("nonce={}", quote(nonce)),
        format!("uri={}", quote(&target)),
        format!("response={}", quote(&response)),
        format!("algorithm={algorithm}"),
    ];
    if let Some(opaque) = params.get("opaque") {
        fields.push(format!("opaque={}", quote(opaque)));
    }
    if !qop.is_empty() {
        fields.extend([
            format!("qop={qop}"),
            "nc=00000001".into(),
            format!("cnonce={}", quote(&cnonce)),
        ]);
    }
    Ok(format!("Digest {}", fields.join(", ")))
}

fn sign_aws(
    auth: &Value,
    url: &str,
    headers: &mut BTreeMap<String, String>,
    method: &str,
    body: &[u8],
) -> Result<(), String> {
    let parsed = url::Url::parse(url).map_err(|_| "The AWS request URL is invalid.")?;
    let date = headers
        .get("x-amz-date")
        .cloned()
        .unwrap_or_else(current_amz_date);
    if date.len() < 8 {
        return Err("The AWS signing date is invalid.".into());
    }
    let day = date.get(..8).ok_or("The AWS signing date is invalid.")?;
    let region = field(auth, "region");
    let service = field(auth, "service");
    let access = field(auth, "accessKey");
    let secret = field(auth, "secretKey");
    headers.insert(
        "host".into(),
        parsed.host_str().unwrap_or("").to_owned()
            + &parsed
                .port()
                .map(|port| format!(":{port}"))
                .unwrap_or_default(),
    );
    headers.insert("x-amz-date".into(), date.clone());
    headers.insert("x-amz-content-sha256".into(), hex(&Sha256::digest(body)));
    if let Some(token) = auth
        .get("sessionToken")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
    {
        headers.insert("x-amz-security-token".into(), token.into());
    }
    let names = headers
        .keys()
        .filter(|key| key.as_str() != "authorization")
        .cloned()
        .collect::<Vec<_>>();
    let canonical_headers = names
        .iter()
        .map(|key| {
            format!(
                "{}:{}\n",
                key,
                headers
                    .get(key)
                    .map(String::as_str)
                    .unwrap_or("")
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
            )
        })
        .collect::<String>();
    let mut query = parsed
        .query_pairs()
        .map(|(key, value)| (percent(&key), percent(&value)))
        .collect::<Vec<_>>();
    query.sort();
    let canonical_query = query
        .iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join("&");
    let path = parsed
        .path()
        .split('/')
        .map(percent)
        .collect::<Vec<_>>()
        .join("/");
    let canonical = format!(
        "{method}\n{path}\n{canonical_query}\n{canonical_headers}\n{}\n{}",
        names.join(";"),
        hex(&Sha256::digest(body))
    );
    let scope = format!("{day}/{region}/{service}/aws4_request");
    let to_sign = format!(
        "AWS4-HMAC-SHA256\n{date}\n{scope}\n{}",
        hex(&Sha256::digest(canonical.as_bytes()))
    );
    let k_date = hmac(format!("AWS4{secret}").as_bytes(), day.as_bytes())?;
    let k_region = hmac(&k_date, region.as_bytes())?;
    let k_service = hmac(&k_region, service.as_bytes())?;
    let k_signing = hmac(&k_service, b"aws4_request")?;
    let signature = hex(&hmac(&k_signing, to_sign.as_bytes())?);
    headers.insert(
        "authorization".into(),
        format!(
            "AWS4-HMAC-SHA256 Credential={access}/{scope}, SignedHeaders={}, Signature={signature}",
            names.join(";")
        ),
    );
    Ok(())
}

fn hmac(key: &[u8], data: &[u8]) -> Result<Vec<u8>, String> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key)
        .map_err(|_| "The signing key is invalid.".to_owned())?;
    mac.update(data);
    Ok(mac.finalize().into_bytes().to_vec())
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
fn digest(algorithm: &str, value: &[u8]) -> String {
    match algorithm {
        "MD5" => hex(&md5::Md5::digest(value)),
        "SHA-512-256" => hex(&sha2::Sha512_256::digest(value)),
        _ => hex(&Sha256::digest(value)),
    }
}
fn parse_challenge(input: &str) -> BTreeMap<String, String> {
    let mut result = BTreeMap::new();
    let value = input.strip_prefix("Digest ").unwrap_or(input);
    for part in value.split(',') {
        if let Some((key, value)) = part.trim().split_once('=') {
            result.insert(
                key.trim().to_ascii_lowercase(),
                value.trim().trim_matches('"').to_owned(),
            );
        }
    }
    result
}
fn current_amz_date() -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let days = seconds / 86_400;
    let day_seconds = seconds % 86_400;
    let z = i128::from(days) + 719_468;
    let era = z / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    let year = year + if month <= 2 { 1 } else { 0 };
    format!(
        "{year:04}{month:02}{day:02}T{:02}{:02}{:02}Z",
        day_seconds / 3600,
        day_seconds / 60 % 60,
        day_seconds % 60
    )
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
fn form_encode(value: &str) -> String {
    percent(value).replace("%20", "+")
}
pub(crate) fn base64(input: &[u8]) -> String {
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
