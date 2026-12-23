//! OpenAPI 3 and Swagger 2 documents, in JSON. Only references inside the document are followed.

use crate::import::{fresh_import_id, list, text};
use crate::import_formats::{
    add_request, method, new_collection, new_request, pair, push, scalar, Budget,
};
use serde_json::{json, Map, Value};

/// The part a local `$ref` points to; any other reference is left as written.
fn deref<'a>(value: &'a Value, document: &'a Value) -> &'a Value {
    let Some(pointer) = value["$ref"].as_str().and_then(|r| r.strip_prefix('#')) else {
        return value;
    };
    if !pointer.starts_with('/') {
        return value;
    }
    document.pointer(pointer).unwrap_or(value)
}

/// JavaScript's `a ?? b`.
fn first<'a>(one: &'a Value, other: &'a Value) -> &'a Value {
    if one.is_null() {
        other
    } else {
        one
    }
}

/// A value made up from an inline schema. References are not followed, so it cannot go round.
fn sample(schema: &Value, depth: usize) -> Value {
    if depth > 6 {
        return Value::Null;
    }
    for key in ["example", "default"] {
        if let Some(value) = schema.get(key) {
            return value.clone();
        }
    }
    if let Some(value) = schema["enum"].get(0) {
        return value.clone();
    }
    let kind = text(schema, "type");
    if kind == "object" || schema["properties"].is_object() {
        return Value::Object(
            schema["properties"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(key, value)| (key.clone(), sample(value, depth + 1)))
                .collect::<Map<_, _>>(),
        );
    }
    match kind {
        "array" => json!([sample(&schema["items"], depth + 1)]),
        "integer" | "number" => json!(0),
        "boolean" => json!(false),
        _ => json!(""),
    }
}

fn content_example(content: &Value) -> Value {
    if let Some(example) = content.get("example") {
        return example.clone();
    }
    let named = content["examples"]
        .as_object()
        .and_then(|items| items.values().next());
    match named.map(|item| &item["value"]) {
        Some(value) if !value.is_null() => value.clone(),
        _ => sample(&content["schema"], 0),
    }
}

fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default()
}

fn security_auth(operation: &Value, document: &Value) -> Value {
    let security = first(&operation["security"], &document["security"]);
    let Some(name) = security[0].as_object().and_then(|item| item.keys().next()) else {
        return json!({"type":"inherit"});
    };
    let scheme = first(
        &document["components"]["securitySchemes"][name.as_str()],
        &document["securityDefinitions"][name.as_str()],
    );
    if scheme.is_null() {
        return json!({"type":"inherit"});
    }
    let (kind, http) = (text(scheme, "type"), text(scheme, "scheme"));
    if kind == "apiKey" {
        json!({"type":"apikey","key":scalar(&scheme["name"]),"value":format!("{{{{{name}}}}}"),
            "addTo": if scheme["in"] == "query" { "query" } else { "header" }})
    } else if kind == "basic" || http == "basic" {
        json!({"type":"basic","username":"{{username}}","password":"{{password}}"})
    } else if http == "bearer" || kind == "oauth2" || kind == "openIdConnect" {
        json!({"type":"bearer","token":"{{token}}"})
    } else {
        json!({"type":"none"})
    }
}

fn fill_parameters(
    request: &mut Value,
    parameters: &[&Value],
    document: &Value,
    budget: &mut Budget,
) -> Result<(), String> {
    for original in parameters {
        let parameter = deref(original, document);
        let given = first(&parameter["example"], &parameter["default"]);
        let value = if given.is_null() {
            let schema = first(&parameter["schema"], parameter);
            sample(deref(schema, document), 0)
        } else {
            given.clone()
        };
        let shown = if value.is_null() {
            json!("null")
        } else {
            value.clone()
        };
        let mut row = pair(scalar(&parameter["name"]), &shown, true);
        budget.spend(&row)?;
        match text(parameter, "in") {
            "path" => push(&mut request["pathVariables"], row),
            "query" => push(&mut request["params"], row),
            "header" => push(&mut request["headers"], row),
            "body" => {
                request["body"] = json!({"type":"raw","language":"json","text":pretty(&value)});
            }
            "formData" => {
                if request["body"]["type"] != "form" {
                    request["body"] = json!({"type":"form","fields":[]});
                }
                row["type"] = json!(if parameter["type"] == "file" {
                    "file"
                } else {
                    "text"
                });
                push(&mut request["body"]["fields"], row);
            }
            _ => {}
        }
    }
    Ok(())
}

fn request_body(request: &mut Value, mime: &str, content: &Value, document: &Value) {
    if mime != "multipart/form-data" {
        push(
            &mut request["headers"],
            pair("Content-Type", &json!(mime), true),
        );
    }
    if mime == "multipart/form-data" {
        let fields: Vec<Value> = deref(&content["schema"], document)["properties"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(key, value)| {
                let schema = deref(value, document);
                let file = matches!(text(schema, "format"), "binary" | "base64");
                let mut row = pair(key.as_str(), &sample(schema, 0), true);
                row["type"] = json!(if file { "file" } else { "text" });
                row
            })
            .collect();
        request["body"] = json!({"type":"form","fields":fields});
    } else if mime == "application/x-www-form-urlencoded" {
        let fields: Vec<Value> = content_example(content)
            .as_object()
            .into_iter()
            .flatten()
            .map(|(key, value)| pair(key.as_str(), value, true))
            .collect();
        request["body"] = json!({"type":"urlencoded","fields":fields});
    } else {
        let language = if mime.contains("json") {
            "json"
        } else if mime.contains("xml") {
            "xml"
        } else {
            "text"
        };
        let example = content_example(content);
        let body = if language == "json" {
            pretty(&example)
        } else {
            scalar(&example)
        };
        request["body"] = json!({"type":"raw","language":language,"text":body});
    }
}

fn fill_content(
    request: &mut Value,
    operation: &Value,
    document: &Value,
    budget: &mut Budget,
) -> Result<(), String> {
    let content = deref(&operation["requestBody"], document)["content"].as_object();
    let chosen = content.and_then(|content| {
        content
            .iter()
            .find(|(mime, _)| mime.contains("json"))
            .or_else(|| content.iter().next())
    });
    if let Some((mime, content)) = chosen {
        request_body(request, mime, content, document);
        budget.spend(&request["body"])?;
    }
    for (code, original) in operation["responses"].as_object().into_iter().flatten() {
        if code.len() != 3 || !code.bytes().all(|byte| byte.is_ascii_digit()) {
            continue;
        }
        let response = deref(original, document);
        let entry = response["content"]
            .as_object()
            .and_then(|items| items.iter().next());
        let value = match entry {
            Some((_, content)) => content_example(content),
            None => response["examples"]
                .as_object()
                .and_then(|items| items.values().next())
                .cloned()
                .unwrap_or_else(|| json!("")),
        };
        let headers: Vec<Value> = entry
            .map(|(mime, _)| pair("Content-Type", &json!(mime), true))
            .into_iter()
            .collect();
        let body = value.as_str().map_or_else(|| pretty(&value), str::to_owned);
        let example = json!({"id":fresh_import_id(),
            "name":response["description"].as_str().unwrap_or(code),
            "status":code.parse::<u64>().unwrap_or(200),"headers":headers,"body":body});
        budget.spend(&example)?;
        push(&mut request["examples"], example);
    }
    Ok(())
}

fn server_url(document: &Value) -> String {
    let server = &document["servers"][0];
    if server.is_object() {
        let mut out = String::new();
        let mut rest = text(server, "url");
        while let Some(at) = rest.find('{') {
            let inner = &rest[at + 1..];
            match inner.find(['{', '}']) {
                Some(end) if end > 0 && inner.as_bytes()[end] == b'}' => {
                    out.push_str(&rest[..at]);
                    out.push_str(&format!("{{{{{}}}}}", &inner[..end]));
                    rest = &inner[end + 1..];
                }
                _ => {
                    out.push_str(&rest[..at + 1]);
                    rest = inner;
                }
            }
        }
        out.push_str(rest);
        return out;
    }
    let or = |value: &Value, other: &str| value.as_str().unwrap_or(other).to_owned();
    format!(
        "{}://{}{}",
        or(&document["schemes"][0], "https"),
        or(&document["host"], "localhost"),
        or(&document["basePath"], "")
    )
}

/// `{id}` in a path becomes the `:id` path variable.
fn path_variables(path: &str) -> String {
    let mut out = String::new();
    let mut rest = path;
    while let Some(at) = rest.find('{') {
        let inner = &rest[at + 1..];
        match inner.find(['{', '}']) {
            Some(end) if end > 0 && inner.as_bytes()[end] == b'}' => {
                out.push_str(&rest[..at]);
                out.push(':');
                out.push_str(&inner[..end]);
                rest = &inner[end + 1..];
            }
            _ => {
                out.push_str(&rest[..at + 1]);
                rest = inner;
            }
        }
    }
    out.push_str(rest);
    out
}

/// One collection with a request for each operation.
pub(crate) fn openapi(document: &Value) -> Result<Value, String> {
    let present =
        |key: &str| !matches!(document[key].as_str(), Some("")) && !document[key].is_null();
    if !present("openapi") && !present("swagger") {
        return Err("Expected an OpenAPI 3 or Swagger 2 document".into());
    }
    let mut collection = new_collection(document["info"]["title"].as_str().unwrap_or("OpenAPI"));
    if let Some(docs) = document["info"]["description"].as_str() {
        collection["docs"] = json!(docs);
    }
    let base = server_url(document);
    let base = base.strip_suffix('/').unwrap_or(&base);
    for (key, value) in document["servers"][0]["variables"]
        .as_object()
        .into_iter()
        .flatten()
    {
        push(
            &mut collection["variables"],
            pair(key.as_str(), &value["default"], true),
        );
    }
    let mut budget = Budget::default();
    for (path, original) in document["paths"].as_object().into_iter().flatten() {
        let item = deref(original, document);
        for (verb, operation) in item.as_object().into_iter().flatten() {
            if !["get", "post", "put", "patch", "delete", "head", "options"]
                .contains(&verb.as_str())
            {
                continue;
            }
            let name = operation["summary"]
                .as_str()
                .or_else(|| operation["operationId"].as_str())
                .map_or_else(|| format!("{} {path}", verb.to_uppercase()), str::to_owned);
            let mut request = new_request(name, format!("{base}{}", path_variables(path)));
            request["method"] = json!(method(verb)?);
            if let Some(docs) = operation["description"].as_str() {
                request["docs"] = json!(docs);
            }
            request["auth"] = security_auth(operation, document);
            budget.spend(&request)?;
            let parameters: Vec<&Value> = list(&item["parameters"])
                .chain(list(&operation["parameters"]))
                .collect();
            fill_parameters(&mut request, &parameters, document, &mut budget)?;
            fill_content(&mut request, operation, document, &mut budget)?;
            add_request(&mut collection, request, None);
        }
    }
    Ok(collection)
}
