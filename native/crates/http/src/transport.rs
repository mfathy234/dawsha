//! Direct HTTP request execution with timeouts and bounded response reads.

use crate::{
    apply_auth_for_request, cookies_for, digest_header, merge_cookies, request_body::encode_body,
    validate_request, Cookie,
};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// Sends one HTTP request from the Electron request JSON model.
pub fn send_http(
    request: &Value,
    body_cap_bytes: usize,
    project_dir: Option<&str>,
) -> Result<Value, String> {
    send_http_cancellable(request, body_cap_bytes, project_dir, None)
}

/// Sends one HTTP request and observes cancellation before each redirect hop.
pub fn send_http_cancellable(
    request: &Value,
    body_cap_bytes: usize,
    project_dir: Option<&str>,
    cancelled: Option<&AtomicBool>,
) -> Result<Value, String> {
    let options = SendOptions {
        body_cap_bytes,
        project_dir,
        cancelled,
        user_files: false,
    };
    send_with(request, &options, &mut Vec::new())
}

/// What a send may use besides the request itself.
#[derive(Clone, Copy)]
pub struct SendOptions<'a> {
    /// Longest response body kept as text.
    pub body_cap_bytes: usize,
    /// Folder that relative body files start from.
    pub project_dir: Option<&'a str>,
    /// Set to stop before the next redirect hop.
    pub cancelled: Option<&'a AtomicBool>,
    /// A person's own send may read any file on this PC; other callers stay in the project.
    pub user_files: bool,
}

/// Sends one request with the cookie jar, which is updated from every response on the way.
pub fn send_with(
    request: &Value,
    options: &SendOptions<'_>,
    jar: &mut Vec<Cookie>,
) -> Result<Value, String> {
    let SendOptions {
        body_cap_bytes,
        project_dir,
        cancelled,
        user_files,
    } = *options;
    let method = request
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or("GET");
    let url = request.get("url").and_then(Value::as_str).unwrap_or("");
    validate_request(method, url)?;
    if request.get("kind").and_then(Value::as_str) == Some("websocket") {
        return Err("Use a WebSocket connection for WebSocket requests.".into());
    }
    let settings = request.get("settings").cloned().unwrap_or(Value::Null);
    if settings.get("useSystemProxy").and_then(Value::as_bool) == Some(true) {
        return Err("System proxy support is not available in the direct HTTP transport.".into());
    }
    let timeout = settings
        .get("timeoutMs")
        .and_then(Value::as_u64)
        .unwrap_or(30_000)
        .max(1);
    let follow = settings.get("followRedirects").and_then(Value::as_bool) != Some(false);
    let max_redirects = settings
        .get("maxRedirects")
        .and_then(Value::as_u64)
        .unwrap_or(10)
        .min(50);
    let mut destination =
        url::Url::parse(url).map_err(|_| "The request URL is invalid.".to_owned())?;
    let mut headers = BTreeMap::new();
    if let Some(rows) = request.get("headers").and_then(Value::as_array) {
        for row in rows
            .iter()
            .filter(|row| row.get("enabled").and_then(Value::as_bool) != Some(false))
        {
            if let (Some(key), Some(value)) = (
                row.get("key").and_then(Value::as_str),
                row.get("value").and_then(Value::as_str),
            ) {
                headers.insert(key.to_ascii_lowercase(), value.to_owned());
            }
        }
    }
    if let Some(params) = request.get("params").and_then(Value::as_array) {
        for param in params
            .iter()
            .filter(|row| row.get("enabled").and_then(Value::as_bool) != Some(false))
        {
            if let (Some(key), Some(value)) = (
                param.get("key").and_then(Value::as_str),
                param.get("value").and_then(Value::as_str),
            ) {
                destination.query_pairs_mut().append_pair(key, value);
            }
        }
    }
    let (body, content_type) = encode_body(
        request.get("body").unwrap_or(&Value::Null),
        project_dir,
        user_files,
    )?;
    if let Some(content_type) = content_type {
        headers.entry("content-type".into()).or_insert(content_type);
    }
    let actual_method = if request.get("kind").and_then(Value::as_str) == Some("graphql") {
        "POST"
    } else {
        method
    };
    let auth = request.get("auth").unwrap_or(&Value::Null);
    if auth.get("type").and_then(Value::as_str) != Some("digest") {
        let mut authenticated_url = destination.to_string();
        apply_auth_for_request(
            auth,
            &mut authenticated_url,
            &mut headers,
            actual_method,
            &body,
        )?;
        destination = url::Url::parse(&authenticated_url)
            .map_err(|_| "The authenticated request URL is invalid.".to_owned())?;
    }
    if !body.is_empty() {
        headers.insert("content-length".into(), body.len().to_string());
    }
    let sent_preview = String::from_utf8_lossy(&body[..body.len().min(20_000)]).into_owned();
    let start = Instant::now();
    let mut method = actual_method.to_owned();
    let mut bytes = body;
    let mut redirects = 0_u64;
    let mut auth_allowed = true;
    let use_jar = settings.get("useCookieJar").and_then(Value::as_bool) != Some(false);
    loop {
        if cancelled.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            return Err("Request cancelled.".into());
        }
        let mut outgoing = headers.clone();
        if use_jar && !outgoing.contains_key("cookie") {
            let cookies = cookies_for(destination.as_str(), jar, now_ms());
            if !cookies.is_empty() {
                outgoing.insert("cookie".into(), cookies);
            }
        }
        let verify_setting = settings
            .get("verifySsl")
            .and_then(Value::as_str)
            .unwrap_or("auto");
        let host = destination
            .host_str()
            .unwrap_or("")
            .trim_matches(['[', ']']);
        let verify = verify_setting == "on"
            || verify_setting != "off" && !["localhost", "127.0.0.1", "::1"].contains(&host);
        let connector = native_tls::TlsConnector::builder()
            .danger_accept_invalid_certs(!verify)
            .build()
            .map_err(|_| "The TLS settings could not be applied.".to_owned())?;
        let agent = ureq::AgentBuilder::new()
            .timeout(std::time::Duration::from_millis(timeout))
            .redirects(0)
            .tls_connector(std::sync::Arc::new(connector))
            .build();
        let sent_headers = outgoing
            .iter()
            .map(|(key, value)| json!({"key":key,"value":value,"enabled":true}))
            .collect::<Vec<_>>();
        let hop_start = Instant::now();
        let mut call = agent.request(&method, destination.as_str());
        for (key, value) in &outgoing {
            call = call.set(key, value);
        }
        let result = if bytes.is_empty() {
            call.call()
        } else {
            call.send_bytes(&bytes)
        };
        let mut sent_headers = sent_headers;
        let response = match result {
            Err(ureq::Error::Status(401, response))
                if auth_allowed && auth.get("type").and_then(Value::as_str) == Some("digest") =>
            {
                let challenge = response
                    .header("WWW-Authenticate")
                    .ok_or("The server did not provide a Digest challenge.")?;
                let authorization =
                    digest_header(auth, challenge, &method, destination.as_str(), &bytes)?;
                headers.insert("authorization".into(), authorization.clone());
                outgoing.insert("authorization".into(), authorization);
                sent_headers.push(json!({"key":"authorization","value":headers.get("authorization"),"enabled":true}));
                let mut retry = agent.request(&method, destination.as_str());
                for (key, value) in &outgoing {
                    retry = retry.set(key, value);
                }
                match if bytes.is_empty() {
                    retry.call()
                } else {
                    retry.send_bytes(&bytes)
                } {
                    Ok(response) | Err(ureq::Error::Status(_, response)) => response,
                    Err(ureq::Error::Transport(error)) => return Err(error.to_string()),
                }
            }
            Ok(response) | Err(ureq::Error::Status(_, response)) => response,
            Err(ureq::Error::Transport(error)) => return Err(error.to_string()),
        };
        let status = response.status();
        if use_jar {
            let set = response
                .all("set-cookie")
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>();
            *jar = merge_cookies(destination.as_str(), &set, jar, now_ms());
        }
        if follow
            && response.header("Location").is_some()
            && [301, 302, 303, 307, 308].contains(&status)
        {
            redirects += 1;
            if redirects > max_redirects {
                return Err("Maximum redirect count exceeded.".into());
            }
            let location = response.header("Location").unwrap_or("");
            let next = destination
                .join(location)
                .map_err(|_| "The redirect URL is invalid.".to_owned())?;
            if !["http", "https"].contains(&next.scheme()) {
                return Err("Redirect URL must use HTTP or HTTPS.".into());
            }
            let cross_host = next.scheme() != destination.scheme()
                || next.host_str() != destination.host_str()
                || next.port_or_known_default() != destination.port_or_known_default();
            let drop_body = status == 303 && method != "HEAD"
                || [301, 302].contains(&status) && method == "POST";
            if cross_host {
                auth_allowed = false;
                headers.retain(|key, _| !crate::resolve::secret_name(key));
                for key in [
                    "authorization",
                    "proxy-authorization",
                    "cookie",
                    "host",
                    "x-api-key",
                    "x-amz-security-token",
                ] {
                    headers.remove(key);
                }
                if request
                    .get("auth")
                    .and_then(|auth| auth.get("type"))
                    .and_then(Value::as_str)
                    == Some("apikey")
                {
                    if let Some(key) = request
                        .get("auth")
                        .and_then(|auth| auth.get("key"))
                        .and_then(Value::as_str)
                    {
                        headers.remove(&key.to_ascii_lowercase());
                    }
                }
            }
            if drop_body {
                method = "GET".into();
                bytes.clear();
                headers.remove("content-type");
                headers.remove("content-length");
            }
            destination = next;
            continue;
        }
        return return_response(
            response,
            body_cap_bytes,
            (start, hop_start.elapsed().as_secs_f64() * 1000.0),
            &method,
            destination.as_str(),
            sent_headers,
            &sent_preview,
        );
    }
}

fn return_response(
    response: ureq::Response,
    cap: usize,
    timing_start: (Instant, f64),
    method: &str,
    url: &str,
    sent_headers: Vec<Value>,
    sent_preview: &str,
) -> Result<Value, String> {
    let (start, ttfb_ms) = timing_start;
    let status = response.status();
    let status_text = response.status_text().to_owned();
    let content_type = response.header("Content-Type").unwrap_or("").to_owned();
    let headers = response
        .headers_names()
        .into_iter()
        .flat_map(|key| {
            response
                .all(&key)
                .into_iter()
                .map(move |value| json!({"key":key,"value":value,"enabled":true}))
        })
        .collect::<Vec<_>>();
    let is_deflate = response
        .header("Content-Encoding")
        .is_some_and(|encoding| encoding.eq_ignore_ascii_case("deflate"));
    let reader: Box<dyn Read> = if is_deflate {
        Box::new(flate2::read::ZlibDecoder::new(response.into_reader()))
    } else {
        Box::new(response.into_reader())
    };
    let is_text = content_type.is_empty()
        || ["text/", "json", "xml", "javascript", "graphql", "svg"]
            .iter()
            .any(|part| content_type.to_ascii_lowercase().contains(part));
    let mut bytes = Vec::new();
    let hard_limit = cap.saturating_mul(10).max(256 * 1024 * 1024);
    let download_start = Instant::now();
    reader
        .take((hard_limit.saturating_add(1)) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "The HTTP response body could not be read.".to_owned())?;
    if bytes.len() > hard_limit {
        return Err("The HTTP response body exceeded the size limit.".into());
    }
    let download_ms = download_start.elapsed().as_secs_f64() * 1000.0;
    let body_text = if is_text && bytes.len() <= cap {
        Some(String::from_utf8_lossy(&bytes).into_owned())
    } else {
        None
    };
    let body_file = if body_text.is_none() {
        let path = std::env::temp_dir().join(format!(
            "dawsha-http-{}-{}.body",
            std::process::id(),
            start.elapsed().as_nanos()
        ));
        std::fs::write(&path, &bytes)
            .map_err(|_| "The HTTP response body file could not be written.".to_owned())?;
        Some(path.to_string_lossy().into_owned())
    } else {
        None
    };
    Ok(
        json!({"status":status,"statusText":status_text,"httpVersion":"1.1","headers":headers,"bodyText":body_text,"bodyFile":body_file,"bodyBytes":bytes.len(),"contentType":content_type,"timing":{"socketMs":0,"dnsMs":0,"tcpMs":0,"tlsMs":0,"ttfbMs":ttfb_ms,"downloadMs":download_ms,"totalMs":start.elapsed().as_secs_f64()*1000.0},"cookies":[],"tests":[],"logs":[],"sent":{"method":method,"url":url,"headers":sent_headers,"bodyPreview":sent_preview}}),
    )
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| {
            i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
        })
}
