//! Renders a resolved request as code in the languages the released app offers.

use crate::resolve::{basic_value, encode_component};
use serde_json::Value;

/// Generates cURL, fetch, Python, C# or raw HTTP text for an already resolved request.
pub fn generate_snippet(request: &Value, language: &str) -> Result<String, String> {
    match language {
        "curl" => curl(request),
        "fetch" => fetch(request),
        "python" => python(request),
        "csharp" => csharp(request),
        "http" => http(request),
        _ => Err("The code snippet language is not supported.".into()),
    }
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or("")
}

fn quoted(value: &str) -> String {
    Value::String(value.to_owned()).to_string()
}

fn shell(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn enabled(value: &Value) -> impl Iterator<Item = &Value> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter(|row| row["enabled"].as_bool() != Some(false))
}

fn method(request: &Value) -> &str {
    if request["kind"] == "graphql" || request["body"]["type"] == "graphql" {
        "POST"
    } else {
        request["method"].as_str().unwrap_or("GET")
    }
}

fn snippet_url(request: &Value) -> String {
    let url = text(request, "url");
    let mut params: Vec<String> = enabled(&request["params"])
        .map(|row| {
            format!(
                "{}={}",
                encode_component(text(row, "key")),
                encode_component(text(row, "value"))
            )
        })
        .collect();
    let auth = &request["auth"];
    if auth["type"] == "apikey" && auth["addTo"] == "query" {
        params.push(format!(
            "{}={}",
            encode_component(text(auth, "key")),
            encode_component(text(auth, "value"))
        ));
    }
    if params.is_empty() {
        return url.to_owned();
    }
    let separator = if url.contains('?') { "&" } else { "?" };
    format!("{url}{separator}{}", params.join("&"))
}

fn headers(request: &Value) -> Vec<(String, String)> {
    let mut headers: Vec<(String, String)> = enabled(&request["headers"])
        .map(|row| (text(row, "key").to_owned(), text(row, "value").to_owned()))
        .collect();
    let auth = &request["auth"];
    match text(auth, "type") {
        "bearer" => headers.push((
            "Authorization".into(),
            format!("Bearer {}", text(auth, "token")),
        )),
        "basic" => headers.push((
            "Authorization".into(),
            format!(
                "Basic {}",
                basic_value(text(auth, "username"), text(auth, "password"))
            ),
        )),
        "apikey" if auth["addTo"] != "query" => {
            headers.push((text(auth, "key").to_owned(), text(auth, "value").to_owned()));
        }
        _ => {}
    }
    let body = &request["body"];
    let content_type = match text(body, "type") {
        "graphql" => "application/json",
        "urlencoded" => "application/x-www-form-urlencoded",
        "raw" if body["language"] == "json" => "application/json",
        _ => "",
    };
    if !content_type.is_empty()
        && !headers
            .iter()
            .any(|(key, _)| key.eq_ignore_ascii_case("content-type"))
    {
        headers.push(("Content-Type".into(), content_type.into()));
    }
    headers
}

/// `JSON.stringify` of the headers as an object: a repeated name keeps its place and last value.
fn header_object(headers: &[(String, String)], pretty: bool) -> String {
    let mut merged: Vec<(&str, &str)> = Vec::new();
    for (key, value) in headers {
        match merged.iter_mut().find(|(name, _)| name == key) {
            Some(row) => row.1 = value,
            None => merged.push((key, value)),
        }
    }
    let space = if pretty { " " } else { "" };
    let fields: Vec<String> = merged
        .iter()
        .map(|(key, value)| format!("{}:{space}{}", quoted(key), quoted(value)))
        .collect();
    if pretty && !fields.is_empty() {
        format!("{{\n  {}\n}}", fields.join(",\n  "))
    } else {
        format!("{{{}}}", fields.join(","))
    }
}

fn text_body(request: &Value) -> Result<Option<String>, String> {
    let body = &request["body"];
    Ok(match text(body, "type") {
        "raw" => Some(text(body, "text").to_owned()),
        "graphql" => {
            let source = match text(body, "variables") {
                "" => "{}",
                other => other,
            };
            let variables: Value = serde_json::from_str(source)
                .map_err(|_| "GraphQL variables must be valid JSON".to_owned())?;
            Some(format!(
                "{{\"query\":{},\"variables\":{variables}}}",
                quoted(text(body, "query"))
            ))
        }
        "urlencoded" => Some(
            enabled(&body["fields"])
                .map(|row| {
                    format!(
                        "{}={}",
                        encode_component(text(row, "key")),
                        encode_component(text(row, "value"))
                    )
                })
                .collect::<Vec<_>>()
                .join("&"),
        ),
        _ => None,
    })
}

fn file_name(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

fn curl(request: &Value) -> Result<String, String> {
    let mut parts = vec![
        "curl".to_owned(),
        "-X".into(),
        method(request).into(),
        shell(&snippet_url(request)),
    ];
    for (key, value) in headers(request) {
        parts.push("-H".into());
        parts.push(shell(&format!("{key}: {value}")));
    }
    let auth = &request["auth"];
    if auth["type"] == "basic" || auth["type"] == "digest" {
        if auth["type"] == "digest" {
            parts.push("--digest".into());
        }
        parts.push("-u".into());
        parts.push(shell(&format!(
            "{}:{}",
            text(auth, "username"),
            text(auth, "password")
        )));
    }
    if let Some(body) = text_body(request)? {
        parts.push("--data-raw".into());
        parts.push(shell(&body));
    }
    let body = &request["body"];
    if body["type"] == "binary" {
        parts.push("--data-binary".into());
        parts.push(shell(&format!("@{}", text(body, "file"))));
    }
    if body["type"] == "form" {
        for field in enabled(&body["fields"]) {
            let file = field["type"] == "file";
            parts.push(if file { "-F" } else { "--form-string" }.into());
            parts.push(shell(&format!(
                "{}={}{}",
                text(field, "key"),
                if file { "@" } else { "" },
                text(field, "value")
            )));
        }
    }
    let settings = &request["settings"];
    if settings["verifySsl"] == "off" {
        parts.push("--insecure".into());
    }
    if settings["followRedirects"].as_bool() != Some(false) {
        parts.push("--location".into());
    }
    let timeout = settings["timeoutMs"].as_u64().unwrap_or(30_000);
    if timeout > 0 {
        parts.push("--max-time".into());
        parts.push((timeout as f64 / 1000.0).to_string());
    }
    Ok(parts.join(" "))
}

fn fetch(request: &Value) -> Result<String, String> {
    let mut setup = Vec::new();
    let mut expression = text_body(request)?.map(|body| quoted(&body));
    let body = &request["body"];
    if body["type"] == "form" {
        setup.push("const form = new FormData();".to_owned());
        for field in enabled(&body["fields"]) {
            let value = text(field, "value");
            let part = if field["type"] == "file" {
                format!(
                    "new Blob([await (await import('node:fs/promises')).readFile({})]), {}",
                    quoted(value),
                    quoted(file_name(value))
                )
            } else {
                quoted(value)
            };
            setup.push(format!(
                "form.append({}, {part});",
                quoted(text(field, "key"))
            ));
        }
        expression = Some("form".into());
    }
    if body["type"] == "binary" {
        expression = Some(format!(
            "await (await import('node:fs/promises')).readFile({})",
            quoted(text(body, "file"))
        ));
    }
    let mut options = vec![
        format!("method: {}", quoted(method(request))),
        format!("headers: {}", header_object(&headers(request), true)),
    ];
    if let Some(expression) = expression.filter(|expression| !expression.is_empty()) {
        options.push(format!("body: {expression}"));
    }
    setup.push(format!(
        "const response = await fetch({}, {{\n  {}\n}});",
        quoted(&snippet_url(request)),
        options.join(",\n  ")
    ));
    setup.push("console.log(response.status, await response.text());".into());
    Ok(setup.join("\n"))
}

fn python(request: &Value) -> Result<String, String> {
    let mut args = vec![
        format!(
            "{}, {}",
            quoted(method(request)),
            quoted(&snippet_url(request))
        ),
        format!("headers={}", header_object(&headers(request), false)),
    ];
    if let Some(body) = text_body(request)? {
        args.push(format!("data={}", quoted(&body)));
    }
    let body = &request["body"];
    if body["type"] == "binary" {
        args.push(format!("data=open({}, \"rb\")", quoted(text(body, "file"))));
    }
    if body["type"] == "form" {
        let fields: Vec<String> = enabled(&body["fields"])
            .map(|row| {
                let value = quoted(text(row, "value"));
                let part = if row["type"] == "file" {
                    format!("open({value}, \"rb\")")
                } else {
                    format!("(None, {value})")
                };
                format!("({}, {part})", quoted(text(row, "key")))
            })
            .collect();
        args.push(format!("files=[{}]", fields.join(", ")));
    }
    let auth = &request["auth"];
    if auth["type"] == "basic" {
        args.push(format!(
            "auth=({}, {})",
            quoted(text(auth, "username")),
            quoted(text(auth, "password"))
        ));
    }
    Ok(format!(
        "import requests\n\nresponse = requests.request({})\nprint(response.status_code, response.text)",
        args.join(",\n    ")
    ))
}

fn csharp(request: &Value) -> Result<String, String> {
    let mut lines = vec![
        "using System.Net.Http;".to_owned(),
        "using System.Text;".into(),
        String::new(),
        "using var client = new HttpClient();".into(),
        format!(
            "using var request = new HttpRequestMessage(new HttpMethod({}), {});",
            quoted(method(request)),
            quoted(&snippet_url(request))
        ),
    ];
    if let Some(body) = text_body(request)? {
        lines.push(format!(
            "request.Content = new StringContent({}, Encoding.UTF8);",
            quoted(&body)
        ));
    }
    let body = &request["body"];
    if body["type"] == "binary" {
        lines.push(format!(
            "request.Content = new StreamContent(System.IO.File.OpenRead({}));",
            quoted(text(body, "file"))
        ));
    }
    if body["type"] == "form" {
        lines.push("var form = new MultipartFormDataContent();".into());
        for row in enabled(&body["fields"]) {
            let value = text(row, "value");
            let (content, name) = if row["type"] == "file" {
                (
                    format!(
                        "new StreamContent(System.IO.File.OpenRead({}))",
                        quoted(value)
                    ),
                    format!(", {}", quoted(file_name(value))),
                )
            } else {
                (
                    format!("new StringContent({})", quoted(value)),
                    String::new(),
                )
            };
            lines.push(format!(
                "form.Add({content}, {}{name});",
                quoted(text(row, "key"))
            ));
        }
        lines.push("request.Content = form;".into());
    }
    for (key, value) in headers(request) {
        let target = if key.eq_ignore_ascii_case("content-type") {
            "request.Content?.Headers"
        } else {
            "request.Headers"
        };
        lines.push(format!(
            "{target}.TryAddWithoutValidation({}, {});",
            quoted(&key),
            quoted(&value)
        ));
    }
    let auth = &request["auth"];
    if auth["type"] == "basic" {
        lines.push(format!(
            "request.Headers.Authorization = new System.Net.Http.Headers.AuthenticationHeaderValue(\"Basic\", Convert.ToBase64String(Encoding.UTF8.GetBytes({})));",
            quoted(&format!("{}:{}", text(auth, "username"), text(auth, "password")))
        ));
    }
    lines.push("using var response = await client.SendAsync(request);".into());
    lines.push("Console.WriteLine(await response.Content.ReadAsStringAsync());".into());
    Ok(lines.join("\n"))
}

fn http(request: &Value) -> Result<String, String> {
    let url = snippet_url(request);
    let (host, path) = match url::Url::parse(&url) {
        Ok(parsed) => {
            let host = parsed.host_str().map(|host| {
                parsed
                    .port()
                    .map_or_else(|| host.to_owned(), |port| format!("{host}:{port}"))
            });
            let query = parsed
                .query()
                .map(|query| format!("?{query}"))
                .unwrap_or_default();
            (host, format!("{}{query}", parsed.path()))
        }
        Err(_) => (None, url.clone()),
    };
    let mut lines = vec![format!("{} {path} HTTP/1.1", method(request))];
    if let Some(host) = host {
        lines.push(format!("Host: {host}"));
    }
    lines.extend(
        headers(request)
            .iter()
            .map(|(key, value)| format!("{key}: {value}")),
    );
    lines.push(String::new());
    lines.push(text_body(request)?.unwrap_or_default());
    Ok(lines.join("\n"))
}
