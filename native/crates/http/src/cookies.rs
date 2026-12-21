//! Cookie jar matching and Set-Cookie merging.

/// Cookie fields shared with the HTTP workspace JSON model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cookie {
    /// Cookie name.
    pub name: String,
    /// Cookie value.
    pub value: String,
    /// Host or dotted domain.
    pub domain: String,
    /// URL path prefix.
    pub path: String,
    /// RFC date string or no expiry.
    pub expires: Option<String>,
    /// Whether the cookie is HTTP only.
    pub http_only: bool,
    /// Whether HTTPS is required.
    pub secure: bool,
}

/// Selects cookies matching host, path, secure scheme, and expiry timestamp in milliseconds.
pub fn cookies_for(url: &str, jar: &[Cookie], now_ms: i64) -> String {
    let Ok(parsed) = url::Url::parse(url) else {
        return String::new();
    };
    let host = parsed
        .host_str()
        .unwrap_or("")
        .trim_matches(['[', ']'])
        .to_ascii_lowercase();
    jar.iter()
        .filter(|cookie| {
            let domain = cookie.domain.trim_start_matches('.').to_ascii_lowercase();
            let domain_match = host == domain
                || (cookie.domain.starts_with('.') && host.ends_with(&format!(".{domain}")));
            let path_prefix = if cookie.path.ends_with('/') {
                cookie.path.clone()
            } else {
                format!("{}/", cookie.path)
            };
            let path_match =
                parsed.path() == cookie.path || parsed.path().starts_with(&path_prefix);
            let secure_match = !cookie.secure || parsed.scheme() == "https";
            let expiry_match = cookie
                .expires
                .as_ref()
                .is_none_or(|date| expiry_ms(date).is_none_or(|expires| expires > now_ms));
            domain_match && path_match && secure_match && expiry_match
        })
        .map(|cookie| format!("{}={}", cookie.name, cookie.value))
        .collect::<Vec<_>>()
        .join("; ")
}

/// Merges response cookie headers into a bounded jar.
pub fn merge_cookies(url: &str, headers: &[String], jar: &[Cookie], now_ms: i64) -> Vec<Cookie> {
    let Ok(parsed) = url::Url::parse(url) else {
        return jar.to_vec();
    };
    let host = parsed.host_str().unwrap_or("").trim_matches(['[', ']']);
    let mut result = jar.to_vec();
    for header in headers {
        let mut parts = header.split(';');
        let Some(pair) = parts.next() else {
            continue;
        };
        let Some((name, value)) = pair.split_once('=') else {
            continue;
        };
        if name.trim().is_empty() {
            continue;
        }
        let default_path = parsed
            .path()
            .rsplit_once('/')
            .map(|(prefix, _)| if prefix.is_empty() { "/" } else { prefix })
            .unwrap_or("/");
        let mut cookie = Cookie {
            name: name.trim().into(),
            value: value.trim().into(),
            domain: host.into(),
            path: default_path.to_owned(),
            expires: None,
            secure: false,
            http_only: false,
        };
        let mut bad_domain = false;
        for attribute in parts {
            let (key, val) = attribute
                .trim()
                .split_once('=')
                .unwrap_or((attribute.trim(), ""));
            match key.to_ascii_lowercase().as_str() {
                "domain" => {
                    let domain = val.trim_start_matches('.').to_ascii_lowercase();
                    if !domain.contains('.')
                        || !(host == domain || host.ends_with(&format!(".{domain}")))
                    {
                        bad_domain = true;
                    } else {
                        cookie.domain = format!(".{domain}");
                    }
                }
                "path" if val.starts_with('/') => cookie.path = val.into(),
                "secure" => cookie.secure = true,
                "httponly" => cookie.http_only = true,
                "expires" => cookie.expires = Some(val.into()),
                "max-age" => {
                    if let Ok(seconds) = val.parse::<i64>() {
                        cookie.expires =
                            Some((now_ms.saturating_add(seconds.saturating_mul(1000))).to_string());
                    }
                }
                _ => {}
            }
        }
        if bad_domain {
            continue;
        }
        result.retain(|item| {
            !(item.name == cookie.name && item.domain == cookie.domain && item.path == cookie.path)
        });
        if cookie
            .expires
            .as_ref()
            .is_none_or(|date| expiry_ms(date).is_none_or(|time| time > now_ms))
        {
            result.push(cookie);
        }
    }
    if result.len() > 500 {
        result.drain(..result.len() - 500);
    }
    result
}

fn expiry_ms(value: &str) -> Option<i64> {
    value.parse::<i64>().ok()
}
