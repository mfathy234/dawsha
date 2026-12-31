//! Account usage limits: parsing Claude's usage and token responses, and the HTTP boundary the window implements.

use serde_json::{Map, Value};

/// The usage endpoint Claude Code's own /usage reads.
pub const DEFAULT_API_BASE: &str = "https://api.anthropic.com";
/// The token endpoint used to renew a saved login.
pub const DEFAULT_TOKEN_BASE: &str = "https://platform.claude.com";
/// Beta header Claude's OAuth endpoints require.
pub const OAUTH_BETA: &str = "oauth-2025-04-20";
/// Claude Code's OAuth client identifier.
pub const OAUTH_CLIENT_ID: &str = "9d1c250a-e61b-44d9-88ed-5944d1962f5e";
/// An access token this close to its expiry counts as expired.
pub const EXPIRY_MARGIN_MS: i64 = 5 * 60_000;
/// Timeout for a usage request, in milliseconds.
pub const USAGE_TIMEOUT_MS: u64 = 10_000;
/// Timeout for a token refresh, in milliseconds.
pub const REFRESH_TIMEOUT_MS: u64 = 15_000;
const USER_AGENT: &str = "dawsha";

/// An account limit window parsed from a provider response.
#[derive(Clone, Debug, PartialEq)]
pub struct LimitWindow {
    /// Stable provider window key.
    pub key: String,
    /// Display label.
    pub label: String,
    /// Usage percentage, clamped to 0 through 100.
    pub percent: f64,
    /// Reset time in Unix milliseconds, when supplied.
    pub resets_at: Option<i64>,
}

/// A provider's latest account limits.
#[derive(Clone, Debug, PartialEq)]
pub struct LimitEntry {
    /// Time the response was read, in Unix milliseconds.
    pub at: i64,
    /// Reported limit windows.
    pub windows: Vec<LimitWindow>,
}

/// The API base override Dawsha 1 reads from `DAWSHA_CLAUDE_API_BASE`, without trailing slashes; empty means none.
pub fn api_base_from_env(value: Option<&str>) -> Option<String> {
    let trimmed = value?.trim().trim_end_matches('/');
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// The usage endpoint for an optional API base override.
pub fn usage_url(api_base: Option<&str>) -> String {
    format!("{}/api/oauth/usage", api_base.unwrap_or(DEFAULT_API_BASE))
}

/// The token endpoint for an optional API base override.
pub fn token_url(api_base: Option<&str>) -> String {
    format!("{}/v1/oauth/token", api_base.unwrap_or(DEFAULT_TOKEN_BASE))
}

/// HTTP verbs the account calls use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HttpMethod {
    /// A read.
    Get,
    /// A token exchange.
    Post,
}

/// One request the window sends on the account's behalf.
#[derive(Clone, PartialEq)]
pub struct HttpRequest {
    /// Verb.
    pub method: HttpMethod,
    /// Absolute URL.
    pub url: String,
    /// Request headers, in order.
    pub headers: Vec<(String, String)>,
    /// JSON body, when there is one.
    pub body: Option<String>,
    /// Give up after this many milliseconds.
    pub timeout_ms: u64,
}

/// Never shows what it holds: it has secrets.
impl std::fmt::Debug for HttpRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("HttpRequest(..)")
    }
}

/// A response: its status and the JSON body when it parsed.
#[derive(Clone, Debug, PartialEq)]
pub struct HttpReply {
    /// HTTP status code.
    pub status: u16,
    /// Parsed JSON body, or None when the body was not JSON.
    pub body: Option<Value>,
}

/// The only network boundary. The window implements it with its own HTTP client; `None` means the request never got a reply.
pub trait HttpSend {
    /// Sends one request and returns the reply, or None when no reply came back.
    fn send(&self, request: &HttpRequest) -> Option<HttpReply>;
}

/// Result of asking for usage with one access token.
#[derive(Clone, Debug, PartialEq)]
pub enum UsageOutcome {
    /// The limits that were reported.
    Ok(LimitEntry),
    /// The access token was refused (401).
    Unauthorized,
    /// Anything else: network, server, or an unreadable response.
    Failed,
}

/// Result of trading a saved login's refresh token for new tokens.
#[derive(Clone, PartialEq)]
pub enum RefreshOutcome {
    /// The whole credential JSON with the rotated tokens in place. The caller must store it at once.
    Ok(String),
    /// The refresh token is dead (invalid_grant or invalid_client), or missing: only signing in again helps.
    Dead,
    /// Anything else.
    Failed,
}

/// Never shows what it holds: it has secrets.
impl std::fmt::Debug for RefreshOutcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RefreshOutcome(..)")
    }
}

/// The usage request for one access token.
pub fn usage_request(api_base: Option<&str>, access_token: &str) -> HttpRequest {
    HttpRequest {
        method: HttpMethod::Get,
        url: usage_url(api_base),
        headers: vec![
            ("Authorization".into(), format!("Bearer {access_token}")),
            ("anthropic-beta".into(), OAUTH_BETA.into()),
            ("User-Agent".into(), USER_AGENT.into()),
            ("Accept".into(), "application/json".into()),
        ],
        body: None,
        timeout_ms: USAGE_TIMEOUT_MS,
    }
}

/// Reads a usage reply: 401 is unauthorized, 200 with a usable body is limits, anything else failed.
pub fn usage_outcome(reply: Option<&HttpReply>, now: i64) -> UsageOutcome {
    match reply {
        Some(reply) if reply.status == 401 => UsageOutcome::Unauthorized,
        Some(reply) if reply.status == 200 => reply
            .body
            .as_ref()
            .and_then(|body| parse_usage(body, now))
            .map_or(UsageOutcome::Failed, UsageOutcome::Ok),
        _ => UsageOutcome::Failed,
    }
}

/// Asks for one account's usage through the window's HTTP client.
pub fn fetch_usage(
    client: &impl HttpSend,
    api_base: Option<&str>,
    access_token: &str,
    now: i64,
) -> UsageOutcome {
    usage_outcome(
        client.send(&usage_request(api_base, access_token)).as_ref(),
        now,
    )
}

/// The token-exchange request for a saved credential, or the outcome that makes sending one pointless.
pub fn refresh_request(
    api_base: Option<&str>,
    credentials: &str,
) -> Result<HttpRequest, RefreshOutcome> {
    let (_, oauth) = claude_oauth(credentials).ok_or(RefreshOutcome::Failed)?;
    let refresh_token = oauth
        .get("refreshToken")
        .and_then(Value::as_str)
        .filter(|token| !token.is_empty())
        .ok_or(RefreshOutcome::Dead)?;
    let body = serde_json::json!({
        "grant_type": "refresh_token",
        "refresh_token": refresh_token,
        "client_id": OAUTH_CLIENT_ID,
    });
    Ok(HttpRequest {
        method: HttpMethod::Post,
        url: token_url(api_base),
        headers: vec![
            ("Content-Type".into(), "application/json".into()),
            ("User-Agent".into(), USER_AGENT.into()),
        ],
        body: Some(body.to_string()),
        timeout_ms: REFRESH_TIMEOUT_MS,
    })
}

/// Reads a token reply and builds the new credential JSON from the old one.
pub fn refresh_outcome(credentials: &str, reply: Option<&HttpReply>, now: i64) -> RefreshOutcome {
    let Some(reply) = reply else {
        return RefreshOutcome::Failed;
    };
    if reply.status != 200 {
        let error = reply
            .body
            .as_ref()
            .and_then(|body| body.get("error"))
            .and_then(Value::as_str)
            .unwrap_or("");
        return if error == "invalid_grant" || error == "invalid_client" {
            RefreshOutcome::Dead
        } else {
            RefreshOutcome::Failed
        };
    }
    let Some(body) = reply.body.as_ref() else {
        return RefreshOutcome::Failed;
    };
    let (mut data, mut oauth) = match claude_oauth(credentials) {
        Some(parts) => parts,
        None => return RefreshOutcome::Failed,
    };
    let (Some(access), Some(expires_in)) = (
        body.get("access_token").and_then(Value::as_str),
        body.get("expires_in").and_then(Value::as_f64),
    ) else {
        return RefreshOutcome::Failed;
    };
    if !expires_in.is_finite() {
        return RefreshOutcome::Failed;
    }
    oauth.insert("accessToken".into(), Value::String(access.into()));
    oauth.insert(
        "expiresAt".into(),
        Value::from(now + (expires_in * 1000.0) as i64),
    );
    if let Some(refresh) = body
        .get("refresh_token")
        .and_then(Value::as_str)
        .filter(|token| !token.is_empty())
    {
        oauth.insert("refreshToken".into(), Value::String(refresh.into()));
    }
    if let Some(scope) = body
        .get("scope")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
    {
        oauth.insert(
            "scopes".into(),
            Value::Array(
                scope
                    .split(' ')
                    .map(|item| Value::String(item.into()))
                    .collect(),
            ),
        );
    }
    data.insert("claudeAiOauth".into(), Value::Object(oauth));
    RefreshOutcome::Ok(Value::Object(data).to_string())
}

/// Trades a saved login's refresh token through the window's HTTP client.
pub fn refresh_credentials(
    client: &impl HttpSend,
    api_base: Option<&str>,
    credentials: &str,
    now: i64,
) -> RefreshOutcome {
    match refresh_request(api_base, credentials) {
        Ok(request) => refresh_outcome(credentials, client.send(&request).as_ref(), now),
        Err(outcome) => outcome,
    }
}

pub(crate) fn claude_oauth(credentials: &str) -> Option<(Map<String, Value>, Map<String, Value>)> {
    let Value::Object(data) = serde_json::from_str::<Value>(credentials).ok()? else {
        return None;
    };
    let oauth = data
        .get("claudeAiOauth")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    Some((data, oauth))
}

/// The token fields of Claude Code's credential JSON (`claudeAiOauth`).
#[derive(Clone, PartialEq, Eq)]
pub struct OauthFields {
    /// Usable access token, when present.
    pub access_token: Option<String>,
    /// Refresh token, when present.
    pub refresh_token: Option<String>,
    /// Expiry in Unix milliseconds, when present.
    pub expires_at: Option<i64>,
}

/// Never shows what it holds: it has secrets.
impl std::fmt::Debug for OauthFields {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("OauthFields(..)")
    }
}

/// Reads the token fields from a credential JSON; anything unreadable gives empty fields.
pub fn oauth_fields(credentials: Option<&str>) -> OauthFields {
    let oauth = credentials
        .and_then(claude_oauth)
        .map(|(_, oauth)| oauth)
        .unwrap_or_default();
    let text = |key: &str| {
        oauth
            .get(key)
            .and_then(Value::as_str)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    };
    OauthFields {
        access_token: text("accessToken"),
        refresh_token: text("refreshToken"),
        expires_at: oauth
            .get("expiresAt")
            .and_then(Value::as_f64)
            .filter(|value| value.is_finite())
            .map(|value| value as i64),
    }
}

/// True when the access token has expired or is about to. A token with no expiry is taken as usable.
pub fn access_expired(fields: &OauthFields, now: i64) -> bool {
    fields
        .expires_at
        .is_some_and(|expires| now + EXPIRY_MARGIN_MS >= expires)
}

const WINDOWS: [(&str, &str); 2] = [("five_hour", "5-hour"), ("seven_day", "Weekly")];

/// `{ five_hour: { utilization: 42, resets_at: ISO }, seven_day: {...} }` to Dawsha's limit windows (percent and ms).
pub fn parse_usage(value: &Value, now: i64) -> Option<LimitEntry> {
    let windows: Vec<LimitWindow> = WINDOWS
        .iter()
        .filter_map(|(key, label)| {
            let raw = value.get(key)?;
            let percent = raw.get("utilization").and_then(Value::as_f64)?;
            if !percent.is_finite() {
                return None;
            }
            Some(LimitWindow {
                key: (*key).to_string(),
                label: (*label).to_string(),
                percent: percent.clamp(0.0, 100.0),
                resets_at: raw
                    .get("resets_at")
                    .and_then(Value::as_str)
                    .and_then(parse_iso_millis),
            })
        })
        .collect();
    (!windows.is_empty()).then_some(LimitEntry { at: now, windows })
}

/// Parses an RFC 3339 timestamp (`YYYY-MM-DDTHH:MM[:SS[.fff]]` with `Z` or a `±HH:MM` offset) to Unix milliseconds.
pub fn parse_iso_millis(value: &str) -> Option<i64> {
    let (date, rest) = value.trim().split_once('T')?;
    let (time, offset_minutes) = split_offset(rest)?;
    let mut date_parts = date.split('-');
    let year = date_parts.next()?.parse::<i64>().ok()?;
    let month = date_parts.next()?.parse::<i64>().ok()?;
    let day = date_parts.next()?.parse::<i64>().ok()?;
    let (clock, fraction) = time.split_once('.').unwrap_or((time, ""));
    let mut time_parts = clock.split(':');
    let hour = time_parts.next()?.parse::<i64>().ok()?;
    let minute = time_parts.next()?.parse::<i64>().ok()?;
    let second = time_parts.next().unwrap_or("0").parse::<i64>().ok()?;
    if !(1..=9999).contains(&year)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=60).contains(&second)
        || !fraction.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let millis = fraction
        .chars()
        .take(3)
        .chain(std::iter::repeat('0'))
        .take(3)
        .collect::<String>()
        .parse::<i64>()
        .ok()?;
    let days = days_from_civil(year, month, day)?;
    let seconds = days * 86_400 + hour * 3_600 + minute * 60 + second;
    Some(seconds * 1000 + millis - offset_minutes * 60_000)
}

fn split_offset(rest: &str) -> Option<(&str, i64)> {
    if let Some(time) = rest.strip_suffix('Z').or_else(|| rest.strip_suffix('z')) {
        return Some((time, 0));
    }
    let position = rest.rfind(['+', '-'])?;
    let (time, offset) = rest.split_at(position);
    let sign = if offset.starts_with('-') { -1 } else { 1 };
    let (hours, minutes) = offset[1..].split_once(':')?;
    let hours = hours.parse::<i64>().ok()?;
    let minutes = minutes.parse::<i64>().ok()?;
    if !(0..=23).contains(&hours) || !(0..=59).contains(&minutes) {
        return None;
    }
    Some((time, sign * (hours * 60 + minutes)))
}

fn days_from_civil(year: i64, month: i64, day: i64) -> Option<i64> {
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let adjusted = year - i64::from(month <= 2);
    let era = adjusted.div_euclid(400);
    let yoe = adjusted - era * 400;
    let shifted = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * shifted + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}
