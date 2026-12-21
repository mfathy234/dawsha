//! Parses cURL requests and renders HTTP code snippets.

use serde_json::{json, Value};

/// Result of importing a cURL command, including credentials moved to secret storage.
#[derive(Clone, Debug, PartialEq)]
pub struct CurlImport {
    /// Electron-compatible HTTP request data.
    pub request: Value,
    /// Whether a literal bearer token was moved out of the request.
    pub moved_token: bool,
    /// Secret variable names and their values.
    pub secrets: std::collections::BTreeMap<String, String>,
}

/// Parses a supported cURL command without executing shell expressions.
pub fn parse_curl(input: &str, allow_files: bool) -> Result<CurlImport, String> {
    let words = shell_words(input.trim())?;
    let mut words = words.into_iter();
    let command = words.next().unwrap_or_default();
    if !command.eq_ignore_ascii_case("curl") && !command.eq_ignore_ascii_case("curl.exe") {
        return Err("Expected a curl command".into());
    }
    let mut method = String::new();
    let mut url = None;
    let mut headers = Vec::new();
    let mut data = Vec::new();
    let mut body = json!({"type":"none"});
    let mut explicit_method = false;
    let mut query_data = false;
    let mut digest = false;
    let mut auth = json!({"type":"none"});
    let mut verify_ssl = "auto";
    let mut redirects = true;
    let mut timeout = Value::Null;
    let mut max_redirects = Value::Null;
    while let Some(word) = words.next() {
        let (option, inline) = if word.starts_with("--") {
            word.split_once('=')
                .map(|(left, right)| (left.to_owned(), Some(right.to_owned())))
                .unwrap_or((word.clone(), None))
        } else {
            (word.clone(), None)
        };
        let mut value = || -> Result<String, String> {
            inline
                .clone()
                .or_else(|| words.next())
                .ok_or_else(|| format!("Missing value for {option}"))
        };
        match option.as_str() {
            "-X" | "--request" => {
                method = value()?.to_ascii_uppercase();
                explicit_method = true;
            }
            "-H" | "--header" => {
                let text = value()?;
                let (key, val) = text
                    .split_once(':')
                    .filter(|(key, _)| !key.trim().is_empty())
                    .ok_or_else(|| format!("Invalid curl header: {text}"))?;
                headers.push(json!({"key":key.trim(),"value":val.trim(),"enabled":true}));
            }
            "-d" | "--data" | "--data-raw" | "--data-binary" | "--data-urlencode" => {
                let content = value()?;
                if content.starts_with('@')
                    && option != "--data-raw"
                    && option != "--data-urlencode"
                {
                    if !allow_files {
                        return Err(
                            "Curl commands from agents cannot read local files (@file)".into()
                        );
                    }
                    body =
                        json!({"type":"binary","file":content.chars().skip(1).collect::<String>()});
                } else if option == "--data-urlencode" {
                    let (key, val) = content.split_once('=').unwrap_or(("", content.as_str()));
                    data.push(format!("{}={}", key, encode_component(val)));
                } else {
                    data.push(content);
                }
            }
            "-F" | "--form" | "--form-string" => {
                let content = value()?;
                let (key, val) = content
                    .split_once('=')
                    .filter(|(key, _)| !key.is_empty())
                    .ok_or_else(|| "Curl form fields must use name=value".to_owned())?;
                let file = option != "--form-string" && val.starts_with('@');
                if file && !allow_files {
                    return Err("Curl commands from agents cannot read local files (@file)".into());
                }
                if body.get("type").and_then(Value::as_str) != Some("form") {
                    body = json!({"type":"form","fields":[]});
                }
                if let Some(fields) = body.get_mut("fields").and_then(Value::as_array_mut) {
                    fields.push(json!({"key":key,"value":if file { val.chars().skip(1).take_while(|ch| *ch != ';').collect::<String>() } else { val.to_owned() },"type":if file {"file"} else {"text"},"enabled":true}));
                }
            }
            "-u" | "--user" => {
                let text = value()?;
                let (user, pass) = text.split_once(':').unwrap_or((text.as_str(), ""));
                auth = json!({"type":"basic","username":user,"password":pass});
            }
            "--url" => url = Some(value()?),
            "--digest" => digest = true,
            "-I" | "--head" => {
                method = "HEAD".into();
                explicit_method = true;
            }
            "-G" | "--get" => query_data = true,
            "-k" | "--insecure" => verify_ssl = "off",
            "-L" | "--location" => redirects = true,
            "--max-time" | "-m" => {
                timeout = value()?
                    .parse::<f64>()
                    .ok()
                    .filter(|n| n.is_finite() && *n >= 0.0)
                    .and_then(|n| format!("{:.0}", (n * 1000.0).ceil()).parse::<u64>().ok())
                    .map_or(Value::Null, |value| json!(value))
            }
            "--max-redirs" => {
                max_redirects = value()?
                    .parse::<u64>()
                    .ok()
                    .map(|n| json!(n))
                    .unwrap_or(Value::Null)
            }
            "-A" | "--user-agent" => {
                headers.push(json!({"key":"User-Agent","value":value()? ,"enabled":true}))
            }
            "-b" | "--cookie" => {
                headers.push(json!({"key":"Cookie","value":value()? ,"enabled":true}))
            }
            "-e" | "--referer" => {
                headers.push(json!({"key":"Referer","value":value()? ,"enabled":true}))
            }
            "--compressed" | "-s" | "--silent" | "-S" | "--show-error" | "--http1.1"
            | "--http2" | "--globoff" | "-g" => {}
            value if value.starts_with('-') => {
                return Err(format!("Unsupported curl option: {value}"))
            }
            value if url.is_none() => url = Some(value.to_owned()),
            _ => return Err("Only one curl URL can be imported at a time".into()),
        }
    }
    let mut url = url.ok_or_else(|| "Curl command is missing a URL".to_owned())?;
    if query_data && !data.is_empty() {
        url.push(if url.contains('?') { '&' } else { '?' });
        url.push_str(&data.join("&"));
        method = "GET".into();
    } else if !data.is_empty() {
        let content_type = headers
            .iter()
            .find(|row| {
                row["key"]
                    .as_str()
                    .is_some_and(|key| key.eq_ignore_ascii_case("content-type"))
            })
            .and_then(|row| row["value"].as_str())
            .unwrap_or("");
        if content_type
            .to_ascii_lowercase()
            .contains("x-www-form-urlencoded")
        {
            let fields = data
                .join("&")
                .split('&')
                .map(|item| {
                    let (key, value) = item.split_once('=').unwrap_or((item, ""));
                    json!({"key":key,"value":value,"enabled":true})
                })
                .collect::<Vec<_>>();
            body = json!({"type":"urlencoded","fields":fields});
        } else {
            body = json!({"type":"raw","text":data.join("&"),"language":if content_type.to_ascii_lowercase().contains("json") {"json"} else {"text"}});
        }
    }
    if digest && auth["type"] == "basic" {
        auth["type"] = json!("digest");
    }
    if !explicit_method && !query_data && body["type"] != "none" {
        method = "POST".into();
    }
    if method.is_empty() {
        method = "GET".into();
    }
    let mut secrets = std::collections::BTreeMap::new();
    let authorization = headers.iter().position(|row| {
        row["key"]
            .as_str()
            .is_some_and(|key| key.eq_ignore_ascii_case("authorization"))
            && row["value"]
                .as_str()
                .is_some_and(|v| v.to_ascii_lowercase().starts_with("bearer "))
    });
    let moved_token = if let Some(index) = authorization {
        let value = headers[index]["value"].as_str().unwrap_or("");
        let token = value.get(7..).unwrap_or("").trim();
        if !token.starts_with("{{") {
            secrets.insert("token".into(), token.into());
            auth = json!({"type":"bearer","token":"{{token}}"});
        }
        headers.remove(index);
        true
    } else {
        false
    };
    let mut settings = json!({"verifySsl":verify_ssl,"followRedirects":redirects});
    if !timeout.is_null() {
        settings["timeoutMs"] = timeout;
    }
    if !max_redirects.is_null() {
        settings["maxRedirects"] = max_redirects;
    }
    Ok(CurlImport {
        request: json!({"id":"curl-import","name":"Imported curl","kind":"http","method":method,"url":url,"params":[],"pathVariables":[],"headers":headers,"body":body,"auth":auth,"scripts":{"preRequest":"","postResponse":""},"settings":settings}),
        moved_token,
        secrets,
    })
}

fn shell_words(input: &str) -> Result<Vec<String>, String> {
    let mut output = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    let mut started = false;
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' && quote != Some('\'') {
            let next = chars
                .next()
                .ok_or_else(|| "Incomplete curl escape".to_owned())?;
            if next == '\n' {
                continue;
            }
            if next == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
                continue;
            }
            if quote == Some('"') && !['$', '`', '"', '\\'].contains(&next) {
                word.push('\\');
            }
            word.push(next);
            started = true;
        } else if let Some(active) = quote {
            if ch == active {
                quote = None;
            } else {
                word.push(ch);
            }
        } else if ch == '\'' || ch == '"' {
            quote = Some(ch);
            started = true;
        } else if ch.is_whitespace() {
            if started {
                output.push(std::mem::take(&mut word));
                started = false;
            }
        } else {
            word.push(ch);
            started = true;
        }
    }
    if quote.is_some() {
        return Err("Unterminated quote in curl command".into());
    }
    if started {
        output.push(word);
    }
    Ok(output)
}

fn encode_component(input: &str) -> String {
    input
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

/// Generates the Electron-compatible cURL, fetch, Python, C#, or HTTP snippet.
pub fn generate_snippet(request: &Value, language: &str) -> Result<String, String> {
    let method = if request["kind"] == "graphql" || request["body"]["type"] == "graphql" {
        "POST"
    } else {
        request["method"].as_str().unwrap_or("GET")
    };
    let url = request["url"].as_str().unwrap_or("");
    let mut headers = request["headers"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|row| row["enabled"] != false)
        .map(|row| {
            (
                row["key"].as_str().unwrap_or("").to_owned(),
                row["value"].as_str().unwrap_or("").to_owned(),
            )
        })
        .collect::<Vec<_>>();
    let auth = &request["auth"];
    if auth["type"] == "bearer" {
        headers.push((
            "Authorization".into(),
            format!("Bearer {}", auth["token"].as_str().unwrap_or("")),
        ));
    }
    let body = if request["body"]["type"] == "raw" {
        Some(request["body"]["text"].as_str().unwrap_or("").to_owned())
    } else {
        None
    };
    if request["body"]["type"] == "raw"
        && request["body"]["language"] == "json"
        && !headers
            .iter()
            .any(|(key, _)| key.eq_ignore_ascii_case("content-type"))
    {
        headers.push(("Content-Type".into(), "application/json".into()));
    }
    match language {
        "http" => {
            let parsed = url::Url::parse(url).ok();
            let path = parsed
                .as_ref()
                .map(|u| {
                    format!(
                        "{}{}",
                        u.path(),
                        u.query().map(|q| format!("?{q}")).unwrap_or_default()
                    )
                })
                .unwrap_or_else(|| url.into());
            let host = parsed.and_then(|u| u.host_str().map(str::to_owned));
            let mut lines = vec![format!("{method} {path} HTTP/1.1")];
            if let Some(host) = host {
                lines.push(format!("Host: {host}"));
            }
            lines.extend(headers.iter().map(|(k, v)| format!("{k}: {v}")));
            lines.push(String::new());
            if let Some(body) = body {
                lines.push(body);
            }
            Ok(lines.join("\n"))
        }
        "fetch" => {
            let mut options = vec![
                format!("method: {method:?}"),
                format!(
                    "headers: {:?}",
                    headers
                        .iter()
                        .cloned()
                        .collect::<std::collections::BTreeMap<_, _>>()
                ),
            ];
            if let Some(body) = body {
                options.push(format!("body: {body:?}"));
            }
            Ok(format!("const response = await fetch({url:?}, {{\n  {}\n}});\nconsole.log(response.status, await response.text());", options.join(",\n  ")))
        }
        "curl" => {
            let mut parts = vec![
                "curl".to_owned(),
                "-X".into(),
                method.into(),
                shell_quote(url),
            ];
            for (key, value) in headers {
                parts.push("-H".into());
                parts.push(shell_quote(&format!("{key}: {value}")));
            }
            if let Some(body) = body {
                parts.push("--data-raw".into());
                parts.push(shell_quote(&body));
            }
            Ok(parts.join(" "))
        }
        "python" => {
            let h = headers
                .iter()
                .map(|(k, v)| format!("{k:?}: {v:?}"))
                .collect::<Vec<_>>()
                .join(", ");
            let data = body
                .map(|v| format!(",\n    data={v:?}"))
                .unwrap_or_default();
            Ok(format!("import requests\n\nresponse = requests.request({method:?}, {url:?},\n    headers={{{h}}}{data})\nprint(response.status_code, response.text)"))
        }
        "csharp" => {
            let content = body
                .map(|v| format!("\nrequest.Content = new StringContent({v:?}, Encoding.UTF8);"))
                .unwrap_or_default();
            Ok(format!("using System.Net.Http;\nusing System.Text;\n\nusing var client = new HttpClient();\nusing var request = new HttpRequestMessage(new HttpMethod({method:?}), {url:?});{content}\nusing var response = await client.SendAsync(request);\nConsole.WriteLine(await response.Content.ReadAsStringAsync());"))
        }
        _ => Err("The code snippet language is not supported.".into()),
    }
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}
