//! Fetches OAuth 2 tokens and stores credentials through the host secret provider.

use crate::SecretProvider;
use serde_json::Value;
use std::io::Read;

/// OAuth token metadata returned after secret values have been stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OAuthTokenInfo {
    /// Token lifetime in seconds when the provider supplied one.
    pub expires_in_sec: Option<u64>,
}

/// Builds form fields for the grant types supported by the Dawsha 1 HTTP client.
pub fn oauth_fields(auth: &Value, saved: &[Value]) -> Result<Vec<(String, String)>, String> {
    let token_name = auth
        .get("tokenVariable")
        .and_then(Value::as_str)
        .unwrap_or("");
    if token_name.is_empty() {
        return Err("The OAuth token variable is required.".into());
    }
    let saved_value = |key: &str| {
        saved
            .iter()
            .find(|item| item["key"] == key)
            .and_then(|item| item["currentValue"].as_str())
            .unwrap_or("")
            .to_owned()
    };
    let refresh = saved_value(&format!("{token_name}_refresh_token"));
    let grant = auth
        .get("grant")
        .and_then(Value::as_str)
        .unwrap_or("client_credentials");
    let mut fields = vec![
        (
            "grant_type".into(),
            if refresh.is_empty() {
                grant.to_owned()
            } else {
                "refresh_token".into()
            },
        ),
        ("client_id".into(), text(auth, "clientId")),
        ("client_secret".into(), text(auth, "clientSecret")),
    ];
    if !refresh.is_empty() {
        fields.push(("refresh_token".into(), refresh));
    } else {
        match grant {
            "client_credentials" => {}
            "password" => {
                fields.push(("username".into(), text(auth, "username")));
                fields.push(("password".into(), text(auth, "password")));
            }
            "authorization_code" => {
                let code = saved_value("oauth_code");
                let redirect = saved_value("oauth_redirect_uri");
                if code.is_empty() || redirect.is_empty() {
                    return Err("Set oauth_code and oauth_redirect_uri variables after authorizing at the provider auth URL".into());
                }
                fields.push(("code".into(), code));
                fields.push(("redirect_uri".into(), redirect));
            }
            "refresh_token" => {
                return Err(format!(
                    "Set the secret variable {token_name}_refresh_token first"
                ))
            }
            _ => return Err("The OAuth grant type is not supported.".into()),
        }
    }
    let scope = text(auth, "scope");
    if !scope.is_empty() {
        fields.push(("scope".into(), scope));
    }
    Ok(fields)
}

/// Fetches a token from the configured endpoint and stores token values without returning them.
pub fn fetch_oauth_token(
    url: &str,
    fields: &[(String, String)],
    scope: &str,
    token_variable: &str,
    secrets: &dyn SecretProvider,
) -> Result<OAuthTokenInfo, String> {
    let token = request_token(url, fields, true, 30_000)?;
    let access = token
        .get("access_token")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "OAuth provider returned invalid token fields".to_owned())?;
    secrets.set(scope, token_variable, access)?;
    if let Some(refresh) = token
        .get("refresh_token")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
    {
        secrets.set(scope, &format!("{token_variable}_refresh_token"), refresh)?;
    }
    let expires = token
        .get("expires_in")
        .and_then(Value::as_u64)
        .filter(|value| *value > 0);
    Ok(OAuthTokenInfo {
        expires_in_sec: expires,
    })
}

/// Posts the token request. Redirects are not followed, so the client secret stays with this host.
pub(crate) fn request_token(
    url: &str,
    fields: &[(String, String)],
    verify: bool,
    timeout_ms: u64,
) -> Result<Value, String> {
    let parsed = url::Url::parse(url).map_err(|_| "The OAuth token URL is invalid.".to_owned())?;
    if !["http", "https"].contains(&parsed.scheme()) {
        return Err("The OAuth token URL must use HTTP or HTTPS.".into());
    }
    let body = fields
        .iter()
        .map(|(key, value)| format!("{}={}", form(key), form(value)))
        .collect::<Vec<_>>()
        .join("&");
    let connector = native_tls::TlsConnector::builder()
        .danger_accept_invalid_certs(!verify)
        .build()
        .map_err(|_| "The TLS settings could not be applied.".to_owned())?;
    let agent = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout(std::time::Duration::from_millis(timeout_ms.max(1)))
        .tls_connector(std::sync::Arc::new(connector))
        .build();
    let response = match agent
        .post(parsed.as_str())
        .set("Content-Type", "application/x-www-form-urlencoded")
        .send_string(&body)
    {
        Ok(response) | Err(ureq::Error::Status(_, response)) => response,
        Err(ureq::Error::Transport(_)) => return Err("The OAuth token request failed.".into()),
    };
    if !(200..300).contains(&response.status()) {
        return Err("The OAuth provider returned an unsuccessful response.".into());
    }
    let mut text = String::new();
    response
        .into_reader()
        .take(1_048_577)
        .read_to_string(&mut text)
        .map_err(|_| "OAuth provider response could not be read.".to_owned())?;
    if text.len() > 1_048_576 {
        return Err("OAuth provider response exceeded the size limit.".into());
    }
    serde_json::from_str(&text).map_err(|_| "OAuth provider returned invalid JSON".to_owned())
}

fn text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned()
}
fn form(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'*' => {
                char::from(byte).to_string()
            }
            b' ' => "+".to_owned(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}
