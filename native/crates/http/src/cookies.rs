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

/// Removes one cookie by its exact name, domain, and path identity.
pub fn delete_cookie(jar: &mut Vec<Cookie>, name: &str, domain: &str, path: &str) -> bool {
    let before = jar.len();
    jar.retain(|cookie| cookie.name != name || cookie.domain != domain || cookie.path != path);
    jar.len() != before
}

/// Returns cookies grouped by normalized domain, with values redacted for display.
pub fn cookie_domains(jar: &[Cookie]) -> std::collections::BTreeMap<String, Vec<Cookie>> {
    let mut grouped = std::collections::BTreeMap::new();
    for cookie in jar {
        let domain = cookie.domain.trim_start_matches('.').to_ascii_lowercase();
        let mut display = cookie.clone();
        display.value = "••••".to_owned();
        grouped.entry(domain).or_insert_with(Vec::new).push(display);
    }
    grouped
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
                        || public_suffix(&domain)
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
    if let Ok(value) = value.parse::<i64>() {
        return Some(value);
    }
    let mut words = value.split_whitespace();
    let _weekday = words.next()?;
    let day = words.next()?.parse::<i64>().ok()?;
    let month = match words.next()?.trim_end_matches(',') {
        "Jan" => 1_i64,
        "Feb" => 2,
        "Mar" => 3,
        "Apr" => 4,
        "May" => 5,
        "Jun" => 6,
        "Jul" => 7,
        "Aug" => 8,
        "Sep" => 9,
        "Oct" => 10,
        "Nov" => 11,
        "Dec" => 12,
        _ => return None,
    };
    let year = words.next()?.parse::<i64>().ok()?;
    let time = words.next()?;
    let mut time = time.split(':');
    let hour = time.next()?.parse::<i64>().ok()?;
    let minute = time.next()?.parse::<i64>().ok()?;
    let second = time.next()?.parse::<i64>().ok()?;
    let adjusted_year = year - i64::from(month <= 2);
    let era = adjusted_year.div_euclid(400);
    let year_of_era = adjusted_year - era * 400;
    let month_prime = month + if month > 2 { -3 } else { 9 };
    let day_of_year = (153 * month_prime + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468;
    days.checked_mul(86_400_000)?
        .checked_add(hour.checked_mul(3_600_000)?)?
        .checked_add(minute.checked_mul(60_000)?)?
        .checked_add(second.checked_mul(1_000)?)
}

fn public_suffix(domain: &str) -> bool {
    [
        "com",
        "org",
        "net",
        "edu",
        "gov",
        "mil",
        "int",
        "io",
        "dev",
        "app",
        "co",
        "uk",
        "co.uk",
        "org.uk",
        "ac.uk",
        "gov.uk",
        "me.uk",
        "com.au",
        "net.au",
        "org.au",
        "co.nz",
        "co.jp",
        "co.in",
        "co.za",
        "com.br",
        "com.cn",
        "com.mx",
        "com.sa",
        "com.eg",
        "github.io",
        "gitlab.io",
        "herokuapp.com",
        "netlify.app",
        "vercel.app",
        "pages.dev",
        "workers.dev",
        "azurewebsites.net",
        "cloudfront.net",
        "appspot.com",
        "blogspot.com",
        "amazonaws.com",
    ]
    .contains(&domain)
}
