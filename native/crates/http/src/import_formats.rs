//! `.http`, Insomnia, Bruno and HAR files, mapped as the released importer maps them.

use crate::import::{fresh_import_id, list, text};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};

/// What a document may grow to once references and repeats are written out.
const OUTPUT_MAX: usize = 64 * 1024 * 1024;

/// Refuses a document whose requests add up to far more than the file itself.
#[derive(Default)]
pub(crate) struct Budget(usize);

impl Budget {
    pub(crate) fn spend(&mut self, value: &Value) -> Result<(), String> {
        self.0 = self.0.saturating_add(weight(value));
        if self.0 > OUTPUT_MAX {
            return Err("The document is too large to import.".into());
        }
        Ok(())
    }
}

fn weight(value: &Value) -> usize {
    match value {
        Value::String(text) => text.len() + 8,
        Value::Array(items) => 8 + items.iter().map(weight).sum::<usize>(),
        Value::Object(items) => {
            8 + items
                .iter()
                .map(|(key, item)| key.len() + weight(item))
                .sum::<usize>()
        }
        _ => 8,
    }
}

/// A value as the released `String(value ?? '')` writes it.
pub(crate) fn scalar(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

pub(crate) fn pair(key: impl Into<String>, value: &Value, enabled: bool) -> Value {
    json!({"key":key.into(),"value":scalar(value),"enabled":enabled})
}

pub(crate) fn method(value: &str) -> Result<String, String> {
    let upper = if value.is_empty() {
        "GET".to_owned()
    } else {
        value.to_uppercase()
    };
    if ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"].contains(&upper.as_str()) {
        Ok(upper)
    } else {
        Err("Unsupported HTTP method.".into())
    }
}

pub(crate) fn new_request(name: impl Into<String>, url: impl Into<String>) -> Value {
    json!({"id":fresh_import_id(),"name":name.into(),"kind":"http","method":"GET",
        "url":url.into(),"params":[],"pathVariables":[],"headers":[],"body":{"type":"none"},
        "auth":{"type":"inherit"},"scripts":{"preRequest":"","postResponse":""},
        "settings":{},"examples":[]})
}

pub(crate) fn new_collection(name: impl Into<String>) -> Value {
    json!({"id":fresh_import_id(),"name":name.into(),"auth":{"type":"none"},
        "scripts":{"preRequest":"","postResponse":""},"variables":[],"order":[],
        "folders":{},"requests":{}})
}

pub(crate) fn push(rows: &mut Value, row: Value) {
    if let Some(rows) = rows.as_array_mut() {
        rows.push(row);
    }
}

pub(crate) fn add_request(collection: &mut Value, request: Value, parent: Option<&str>) {
    let id = text(&request, "id").to_owned();
    match parent {
        Some(folder) => push(&mut collection["folders"][folder]["order"], json!(id)),
        None => push(&mut collection["order"], json!(id)),
    }
    collection["requests"][id] = request;
}

fn language(mime: &str) -> &'static str {
    if mime.to_ascii_lowercase().contains("json") {
        "json"
    } else {
        "text"
    }
}

fn header_line(line: &str) -> Option<(&str, &str)> {
    let colon = line.find(':').filter(|at| *at > 0)?;
    Some((line[..colon].trim(), line[colon + 1..].trim()))
}

fn variable_line(line: &str) -> Option<(&str, &str)> {
    let rest = line.trim_start().strip_prefix('@')?;
    let end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || "_.-".contains(c)))
        .unwrap_or(rest.len());
    let value = rest[end..].trim_start().strip_prefix('=')?;
    (end > 0).then(|| (&rest[..end], value.trim()))
}

fn request_line(line: &str) -> Option<(&str, &str)> {
    let (verb, rest) = line.trim().split_once(char::is_whitespace)?;
    method(verb).ok().filter(|_| !verb.is_empty())?;
    let mut address = rest.trim();
    if let Some((before, version)) = address.rsplit_once(char::is_whitespace) {
        let number = version.strip_prefix("HTTP/").unwrap_or("");
        if !number.is_empty() && number.chars().all(|c| c.is_ascii_digit() || c == '.') {
            address = before.trim_end();
        }
    }
    (!address.is_empty()).then_some((verb, address))
}

/// A VS Code REST Client file.
pub(crate) fn dot_http(source: &str) -> Result<Value, String> {
    let mut collection = new_collection("HTTP requests");
    let mut sections: Vec<Vec<&str>> = vec![Vec::new()];
    for line in source.trim_start_matches('\u{feff}').lines() {
        if let Some((key, value)) = variable_line(line) {
            push(&mut collection["variables"], pair(key, &json!(value), true));
            continue;
        }
        let line = match line.strip_prefix("###") {
            Some(rest) => {
                sections.push(Vec::new());
                rest
            }
            None => line,
        };
        if let Some(section) = sections.last_mut() {
            section.push(line);
        }
    }
    let mut budget = Budget::default();
    for lines in sections {
        let Some((start, (verb, address))) = lines
            .iter()
            .enumerate()
            .find_map(|(at, line)| request_line(line).map(|found| (at, found)))
        else {
            continue;
        };
        let name = lines[..start]
            .iter()
            .map(|line| line.trim())
            .find(|line| !line.is_empty() && !line.starts_with('#') && !line.starts_with("//"))
            .map_or_else(|| format!("{verb} {address}"), str::to_owned);
        let mut request = new_request(name, address);
        request["method"] = json!(method(verb)?);
        let mut index = start + 1;
        let mut content = "";
        while index < lines.len() && !lines[index].trim().is_empty() {
            if let Some((key, value)) = header_line(lines[index]) {
                if key.eq_ignore_ascii_case("content-type") && content.is_empty() {
                    content = value;
                }
                push(&mut request["headers"], pair(key, &json!(value), true));
            }
            index += 1;
        }
        let body = lines.get(index + 1..).unwrap_or_default().join("\n");
        let body = body.trim();
        if let Some(file) = body.strip_prefix("< ") {
            request["body"] = json!({"type":"binary","file":file.trim()});
        } else if !body.is_empty() {
            request["body"] = json!({"type":"raw","language":language(content),"text":body});
        }
        budget.spend(&request)?;
        add_request(&mut collection, request, None);
    }
    if collection["order"].as_array().is_none_or(Vec::is_empty) {
        return Err("No requests found in .http/.rest input".into());
    }
    Ok(collection)
}

/// `{% name %}` tags become `{{name}}`.
fn template_tags(url: &str) -> String {
    let mut out = String::new();
    let mut rest = url;
    while let Some(at) = rest.find("{%") {
        let inner = &rest[at + 2..];
        match inner.find('%') {
            Some(end) if end > 0 && inner[end..].starts_with("%}") => {
                out.push_str(&rest[..at]);
                out.push_str(&format!("{{{{{}}}}}", inner[..end].trim()));
                rest = &inner[end + 2..];
            }
            _ => {
                out.push_str(&rest[..at + 2]);
                rest = inner;
            }
        }
    }
    out.push_str(rest);
    out
}

fn insomnia_request(resource: &Value) -> Result<Value, String> {
    let name = resource["name"].as_str().unwrap_or("Request");
    let mut request = new_request(name, template_tags(&scalar(&resource["url"])));
    request["method"] = json!(method(text(resource, "method"))?);
    let rows = |source: &Value| -> Value {
        list(source)
            .map(|row| pair(scalar(&row["name"]), &row["value"], row["disabled"] != true))
            .collect()
    };
    request["headers"] = rows(&resource["headers"]);
    request["params"] = rows(&resource["parameters"]);
    let auth = &resource["authentication"];
    let kind = text(auth, "type");
    match kind {
        "bearer" => request["auth"] = json!({"type":"bearer","token":scalar(&auth["token"])}),
        "basic" | "digest" => {
            request["auth"] = json!({"type":kind,"username":scalar(&auth["username"]),
                "password":scalar(&auth["password"])});
        }
        "apikey" => {
            request["auth"] = json!({"type":"apikey","key":scalar(&auth["key"]),
                "value":scalar(&auth["value"]),
                "addTo": if auth["addTo"] == "query" { "query" } else { "header" }});
        }
        _ => {}
    }
    let body = &resource["body"];
    let mime = text(body, "mimeType");
    match mime {
        "application/x-www-form-urlencoded" => {
            request["body"] = json!({"type":"urlencoded","fields":rows(&body["params"])});
        }
        "multipart/form-data" => {
            let fields: Vec<Value> = list(&body["params"])
                .map(|row| {
                    let file = row["type"] == "file";
                    let value = &row[if file { "fileName" } else { "value" }];
                    let mut field = pair(scalar(&row["name"]), value, row["disabled"] != true);
                    field["type"] = json!(if file { "file" } else { "text" });
                    field
                })
                .collect();
            request["body"] = json!({"type":"form","fields":fields});
        }
        _ if !scalar(&body["text"]).is_empty() => {
            request["body"] =
                json!({"type":"raw","language":language(mime),"text":scalar(&body["text"])});
        }
        _ => {}
    }
    Ok(request)
}

struct Insomnia<'a> {
    children: HashMap<&'a str, Vec<&'a Value>>,
    seen: HashSet<&'a str>,
    budget: Budget,
}

impl<'a> Insomnia<'a> {
    fn walk(
        &mut self,
        collection: &mut Value,
        parent: &'a str,
        folder: Option<&str>,
        depth: usize,
    ) -> Result<(), String> {
        if depth > 50 {
            return Err("Insomnia folders are nested too deeply".into());
        }
        for resource in self.children.get(parent).cloned().unwrap_or_default() {
            match text(resource, "_type") {
                "request_group" => {
                    let id = fresh_import_id();
                    let group = json!({"id":id,"name":resource["name"].as_str().unwrap_or("Folder"),
                        "auth":{"type":"inherit"},
                        "scripts":{"preRequest":"","postResponse":""},"order":[]});
                    self.budget.spend(&group)?;
                    collection["folders"][&id] = group;
                    match folder {
                        Some(outer) => {
                            push(&mut collection["folders"][outer]["order"], json!(id));
                        }
                        None => push(&mut collection["order"], json!(id)),
                    }
                    let own = text(resource, "_id");
                    if !own.is_empty() && self.seen.insert(own) {
                        self.walk(collection, own, Some(&id), depth + 1)?;
                    }
                }
                "request" => {
                    let request = insomnia_request(resource)?;
                    self.budget.spend(&request)?;
                    add_request(collection, request, folder);
                }
                "environment" => {
                    for (key, value) in resource["data"].as_object().into_iter().flatten() {
                        let value = json!(value
                            .as_str()
                            .map_or_else(|| value.to_string(), str::to_owned));
                        let row = pair(key.as_str(), &value, true);
                        self.budget.spend(&row)?;
                        push(&mut collection["variables"], row);
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}

/// An Insomnia version 4 export, one collection for each workspace.
pub(crate) fn insomnia(document: &Value) -> Result<Vec<Value>, String> {
    let resources = document["resources"]
        .as_array()
        .filter(|_| document["__export_format"] == 4)
        .ok_or("Expected an Insomnia v4 JSON export")?;
    let mut children: HashMap<&str, Vec<&Value>> = HashMap::new();
    for resource in resources {
        children
            .entry(text(resource, "parentId"))
            .or_default()
            .push(resource);
    }
    let mut workspaces: Vec<(&str, &str)> = Vec::new();
    let mut known = HashSet::new();
    for resource in resources.iter().filter(|item| item["_type"] == "workspace") {
        let id = text(resource, "_id");
        if known.insert(id) {
            workspaces.push((id, resource["name"].as_str().unwrap_or("Insomnia")));
        }
    }
    if workspaces.is_empty() {
        workspaces.push(("", "Insomnia"));
    }
    let mut state = Insomnia {
        children,
        seen: HashSet::new(),
        budget: Budget::default(),
    };
    workspaces
        .into_iter()
        .map(|(id, name)| {
            let mut collection = new_collection(name);
            state.seen.clear();
            state.walk(&mut collection, id, None, 0)?;
            Ok(collection)
        })
        .collect()
}

/// A HAR file saved by a browser.
pub(crate) fn har(document: &Value) -> Result<Value, String> {
    let entries = document["log"]["entries"]
        .as_array()
        .ok_or("Expected a HAR document with log.entries")?;
    let mut collection = new_collection("HAR import");
    let mut budget = Budget::default();
    for entry in entries {
        let (source, response) = (&entry["request"], &entry["response"]);
        let url = scalar(&source["url"]);
        let name = entry["comment"].as_str().map_or_else(
            || format!("{} {url}", text(source, "method")),
            str::to_owned,
        );
        let mut request = new_request(name, url);
        request["method"] = json!(method(text(source, "method"))?);
        let rows = |source: &Value| -> Value {
            list(source)
                .map(|row| pair(scalar(&row["name"]), &row["value"], true))
                .collect()
        };
        request["headers"] = rows(&source["headers"]);
        let data = &source["postData"];
        if data["params"].is_array() {
            request["body"] = json!({"type":"urlencoded","fields":rows(&data["params"])});
        } else if !scalar(&data["text"]).is_empty() {
            request["body"] = json!({"type":"raw","language":language(text(data, "mimeType")),
                "text":scalar(&data["text"])});
        }
        request["examples"] = json!([{"id":fresh_import_id(),
            "name":response["statusText"].as_str().unwrap_or("Response"),
            "status":response["status"].as_u64().unwrap_or(200),
            "headers":rows(&response["headers"]),
            "body":scalar(&response["content"]["text"])}]);
        budget.spend(&request)?;
        add_request(&mut collection, request, None);
    }
    Ok(collection)
}

/// The top-level `name { … }` blocks of a Bruno document, in order.
fn blocks(source: &str) -> Vec<(&str, String)> {
    let mut found = Vec::new();
    let mut lines = source.lines();
    while let Some(line) = lines.next() {
        let Some(name) = line.trim_end().strip_suffix('{').map(str::trim_end) else {
            continue;
        };
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_:-".contains(c))
        {
            continue;
        }
        let mut inner = Vec::new();
        let mut closed = false;
        for line in lines.by_ref() {
            if line.starts_with('}') {
                closed = true;
                break;
            }
            inner.push(line);
        }
        if closed {
            found.push((name, inner.join("\n").trim().to_owned()));
        }
    }
    found
}

fn bruno_request(source: &str) -> Result<Value, String> {
    let blocks: Map<String, Value> = blocks(source)
        .into_iter()
        .map(|(name, inner)| (name.to_owned(), Value::String(inner)))
        .collect();
    let block = |name: &str| blocks.get(name).and_then(Value::as_str).unwrap_or("");
    let fields = |name: &str| -> Vec<(String, String)> {
        block(name)
            .lines()
            .filter_map(|line| header_line(line.trim()))
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .collect()
    };
    let lookup = |name: &str, key: &str| {
        fields(name)
            .into_iter()
            .rev()
            .find(|(found, _)| found == key)
            .map_or_else(String::new, |(_, value)| value)
    };
    let rows = |name: &str| -> Value {
        fields(name)
            .into_iter()
            .map(|(key, value)| pair(key, &json!(value), true))
            .collect()
    };
    let verb = blocks
        .keys()
        .find(|name| {
            ["get", "post", "put", "patch", "delete", "head", "options"]
                .iter()
                .any(|verb| name.eq_ignore_ascii_case(verb))
        })
        .ok_or("No HTTP request block found in Bruno input")?;
    let name = lookup("meta", "name");
    let name = if name.is_empty() {
        "Bruno request".to_owned()
    } else {
        name
    };
    let mut request = new_request(name, lookup(verb, "url"));
    request["method"] = json!(method(verb)?);
    request["headers"] = rows("headers");
    request["params"] = rows("params:query");
    request["pathVariables"] = rows("params:path");
    if !block("body:json").is_empty() {
        request["body"] = json!({"type":"raw","language":"json","text":block("body:json")});
    } else if !block("body:text").is_empty() {
        request["body"] = json!({"type":"raw","language":"text","text":block("body:text")});
    } else if !block("body:form-urlencoded").is_empty() {
        request["body"] = json!({"type":"urlencoded","fields":rows("body:form-urlencoded")});
    }
    let token = lookup("auth:bearer", "token");
    if !token.is_empty() {
        request["auth"] = json!({"type":"bearer","token":token});
    }
    let username = lookup("auth:basic", "username");
    if !username.is_empty() {
        request["auth"] = json!({"type":"basic","username":username,
            "password":lookup("auth:basic", "password")});
    }
    request["scripts"] = json!({"preRequest":block("script:pre-request"),
        "postResponse":block("script:post-response")});
    Ok(request)
}

/// A Bruno request file, or several of them joined by `###` lines.
pub(crate) fn bruno(source: &str) -> Result<Value, String> {
    let mut collection = new_collection("Bruno import");
    let mut documents = vec![String::new()];
    for line in source.trim_start_matches('\u{feff}').lines() {
        match documents.last_mut() {
            Some(last) if line != "###" => {
                last.push_str(line);
                last.push('\n');
            }
            _ => documents.push(String::new()),
        }
    }
    documents.retain(|part| !part.trim().is_empty());
    if documents.is_empty() {
        documents.push(String::new());
    }
    for document in documents {
        add_request(&mut collection, bruno_request(&document)?, None);
    }
    Ok(collection)
}
