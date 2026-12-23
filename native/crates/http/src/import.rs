//! Files of other tools coming in, and the credentials an import moves into secret variables.

use crate::import_formats::{bruno, dot_http, har, insomnia};
use crate::import_openapi::openapi;
use crate::sanitize::{
    move_secret, sanitize_auth, sanitize_collection, sanitize_json_text, sanitize_pairs,
    sanitize_request, MovedSecrets,
};
use crate::secret_name;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const METHODS: [&str; 7] = ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"];
/// What an imported file holds, ready to join a workspace.
#[derive(Debug, Default)]
pub struct Imported {
    /// Collections with their requests.
    pub collections: Vec<Value>,
    /// Environments.
    pub environments: Vec<Value>,
    /// Global variables, among them every credential taken out of the collections.
    pub globals: Vec<Value>,
    /// How many credentials were taken out.
    pub moved: usize,
    /// What the person should know about the result.
    pub warnings: Vec<String>,
}

/// A fresh id for something imported.
pub fn fresh_import_id() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    format!("{now:x}-{:x}", NEXT.fetch_add(1, Ordering::Relaxed))
}

pub(crate) fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or("")
}

pub(crate) fn list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn scalar(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn pair(source: &Value) -> Value {
    let key = source.get("key").or_else(|| source.get("name"));
    let mut row = json!({
        "key": key.map_or_else(String::new, scalar),
        "value": scalar(&source["value"]),
        "enabled": source["disabled"] != true,
    });
    if let Some(description) = source["description"].as_str().filter(|d| !d.is_empty()) {
        row["description"] = json!(description);
    }
    row
}

fn pairs(rows: &Value) -> Value {
    Value::Array(list(rows).map(pair).collect())
}

fn scripts(events: &Value) -> Value {
    let script = |listen: &str| {
        list(events)
            .filter(|event| event["listen"] == listen)
            .map(|event| match &event["script"]["exec"] {
                Value::Array(lines) => lines.iter().map(scalar).collect::<Vec<_>>().join("\n"),
                other => scalar(other),
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    json!({"preRequest": script("prerequest"), "postResponse": script("test")})
}

fn auth(input: &Value) -> Value {
    if !input.is_object() {
        return json!({"type":"inherit"});
    }
    let kind = text(input, "type");
    let values: BTreeMap<String, String> = list(&input[kind])
        .map(|entry| (scalar(&entry["key"]), scalar(&entry["value"])))
        .collect();
    let get = |key: &str| values.get(key).cloned().unwrap_or_default();
    match kind {
        "noauth" => json!({"type":"none"}),
        "bearer" => json!({"type":"bearer","token":get("token")}),
        "basic" | "digest" => {
            json!({"type":kind,"username":get("username"),"password":get("password")})
        }
        "ntlm" => json!({"type":kind,"username":get("username"),"password":get("password"),
            "domain":get("domain")}),
        "apikey" => json!({"type":"apikey","key":get("key"),"value":get("value"),
            "addTo": if get("in") == "query" { "query" } else { "header" }}),
        "awsv4" => json!({"type":"aws","accessKey":get("accessKey"),"secretKey":get("secretKey"),
            "region":get("region"),"service":get("service"),"sessionToken":get("sessionToken")}),
        "oauth2" => {
            let or = |key: &str, other: &str| {
                values.get(key).cloned().unwrap_or_else(|| other.to_owned())
            };
            json!({"type":"oauth2","grant":or("grant_type","client_credentials"),
                "tokenUrl":get("accessTokenUrl"),"authUrl":get("authUrl"),
                "clientId":get("clientId"),"clientSecret":get("clientSecret"),
                "username":get("username"),"password":get("password"),"scope":get("scope"),
                "tokenVariable":or("tokenVariable","accessToken")})
        }
        _ => json!({"type":"inherit"}),
    }
}

fn body(input: &Value) -> Value {
    match text(input, "mode") {
        "raw" => {
            let language = input["options"]["raw"]["language"]
                .as_str()
                .filter(|l| ["json", "xml", "html", "javascript"].contains(l))
                .unwrap_or("text");
            json!({"type":"raw","text":text(input, "raw"),"language":language})
        }
        "urlencoded" => json!({"type":"urlencoded","fields":pairs(&input["urlencoded"])}),
        "formdata" => {
            let fields: Vec<Value> = list(&input["formdata"])
                .map(|field| {
                    let file = field["type"] == "file";
                    let source = if file {
                        field["src"].get(0).unwrap_or(&field["src"])
                    } else {
                        &field["value"]
                    };
                    json!({"key":scalar(&field["key"]),"value":scalar(source),
                        "enabled":field["disabled"] != true,
                        "type": if file { "file" } else { "text" }})
                })
                .collect();
            json!({"type":"form","fields":fields})
        }
        "file" => json!({"type":"binary","file":text(&input["file"], "src")}),
        "graphql" => json!({"type":"graphql","query":text(&input["graphql"], "query"),
            "variables":input["graphql"]["variables"].as_str().unwrap_or("{}")}),
        _ => json!({"type":"none"}),
    }
}

fn request(item: &Value) -> Result<Value, String> {
    let input = match &item["request"] {
        Value::String(url) => json!({"url":url}),
        other => other.clone(),
    };
    let url = match &input["url"] {
        Value::String(raw) => json!({"raw":raw}),
        other => other.clone(),
    };
    let joined = |value: &Value, by: &str| match value {
        Value::Array(parts) => parts.iter().map(scalar).collect::<Vec<_>>().join(by),
        other => scalar(other),
    };
    let mut address = url["raw"].as_str().map_or_else(
        || {
            format!(
                "{}://{}/{}",
                url["protocol"].as_str().unwrap_or("https"),
                joined(&url["host"], "."),
                joined(&url["path"], "/")
            )
        },
        str::to_owned,
    );
    let method = input["method"].as_str().unwrap_or("GET").to_uppercase();
    if !METHODS.contains(&method.as_str()) {
        return Err(format!("Unsupported HTTP method: {method}"));
    }
    let params = pairs(&url["query"]);
    // The address already holds the enabled query rows; they stay editable as rows only.
    if params.as_array().is_some_and(|rows| !rows.is_empty()) {
        address = address.split('?').next().unwrap_or("").to_owned();
    }
    let body = body(&input["body"]);
    let examples: Vec<Value> = list(&item["response"])
        .map(|response| {
            json!({"id":fresh_import_id(),
                "name":response["name"].as_str().unwrap_or("Example"),
                "status":response["code"].as_u64().unwrap_or(200),
                "headers":pairs(&response["header"]),
                "body":scalar(&response["body"])})
        })
        .collect();
    let mut request = json!({"id":fresh_import_id(),
        "name":item["name"].as_str().unwrap_or("Request"),
        "kind": if body["type"] == "graphql" { "graphql" } else { "http" },
        "method":method,"url":address,"params":params,"pathVariables":pairs(&url["variable"]),
        "headers":pairs(&input["header"]),"body":body,"auth":auth(&input["auth"]),
        "scripts":scripts(&item["event"]),"settings":{},"examples":examples});
    let docs = input["description"]
        .as_str()
        .or_else(|| input["description"]["content"].as_str());
    if let Some(docs) = docs {
        request["docs"] = json!(docs);
    }
    Ok(request)
}

fn walk(
    items: &Value,
    order: &mut Vec<Value>,
    folders: &mut Map<String, Value>,
    requests: &mut Map<String, Value>,
    secrets: &mut MovedSecrets,
    depth: usize,
) -> Result<(), String> {
    if depth > 32 {
        return Err("The collection's folders are nested too deeply.".into());
    }
    for item in list(items) {
        if item["item"].is_array() {
            let id = fresh_import_id();
            let mut inner = Vec::new();
            walk(
                &item["item"],
                &mut inner,
                folders,
                requests,
                secrets,
                depth + 1,
            )?;
            let mut folder_auth = auth(&item["auth"]);
            sanitize_auth(&mut folder_auth, secrets);
            folders.insert(
                id.clone(),
                json!({"id":id,"name":item["name"].as_str().unwrap_or("Folder"),
                    "auth":folder_auth,"scripts":scripts(&item["event"]),"order":inner}),
            );
            order.push(Value::String(id));
        } else {
            let mut request = request(item)?;
            sanitize_request(&mut request, secrets);
            // Examples can carry credentials too.
            let mut examples = request["examples"].take();
            for example in examples.as_array_mut().into_iter().flatten() {
                sanitize_pairs(&mut example["headers"], secrets);
                sanitize_json_text(example, "body", secrets);
            }
            request["examples"] = examples;
            let id = text(&request, "id").to_owned();
            order.push(Value::String(id.clone()));
            requests.insert(id, request);
        }
    }
    Ok(())
}

fn collection(input: &Value, secrets: &mut MovedSecrets) -> Result<Value, String> {
    let (mut order, mut folders, mut requests) = (Vec::new(), Map::new(), Map::new());
    walk(
        &input["item"],
        &mut order,
        &mut folders,
        &mut requests,
        secrets,
        0,
    )?;
    let mut own = auth(&input["auth"]);
    sanitize_auth(&mut own, secrets);
    let mut variables = pairs(&input["variable"]);
    for row in variables.as_array_mut().into_iter().flatten() {
        let (key, value) = (text(row, "key").to_owned(), text(row, "value").to_owned());
        if secret_name(&key) {
            row["value"] = Value::String(move_secret(&key, &value, secrets));
        }
    }
    let name = input["info"]["name"]
        .as_str()
        .or_else(|| input["name"].as_str())
        .unwrap_or("Imported collection");
    Ok(
        json!({"id":fresh_import_id(),"name":name,"auth":own,"scripts":scripts(&input["event"]),
        "variables":variables,"order":order,"folders":folders,"requests":requests}),
    )
}

fn variables(values: &Value) -> Vec<Value> {
    list(values)
        .map(|value| {
            let key = value
                .get("key")
                .or_else(|| value.get("name"))
                .map_or_else(String::new, scalar);
            let held = scalar(value.get("value").unwrap_or(&value["sharedValue"]));
            let secret = value["type"] == "secret" || secret_name(&key);
            json!({"key":key,"type": if secret { "secret" } else { "default" },
                "sharedValue": if secret { "" } else { held.as_str() },
                "currentValue": if secret { held.as_str() } else { "" },
                "enabled": value["enabled"] != false && value["disabled"] != true})
        })
        .collect()
}

fn environment(document: &Value) -> Value {
    let values = document.get("values").unwrap_or(&document["variables"]);
    json!({"id":fresh_import_id(),
        "name":document["name"].as_str().unwrap_or("Imported environment"),
        "variables":variables(values)})
}

/// Reads a `postman-collection`, `postman-environment` or `postman-dump` file.
pub fn import_postman(format: &str, source: &str) -> Result<Imported, String> {
    let document: Value = serde_json::from_str(source.trim_start_matches('\u{feff}'))
        .ok()
        .filter(Value::is_object)
        .ok_or_else(|| format!("Invalid {format} JSON."))?;
    let mut secrets = MovedSecrets::new();
    let mut imported = Imported::default();
    match format {
        "postman-collection" => {
            if !document["item"].is_array() {
                return Err("That file is not a Postman collection.".into());
            }
            imported
                .collections
                .push(collection(&document, &mut secrets)?);
        }
        "postman-environment" => {
            if !document["values"].is_array() && !document["variables"].is_array() {
                return Err("That file is not a Postman environment.".into());
            }
            imported.environments.push(environment(&document));
        }
        "postman-dump" => {
            for item in list(&document["collections"]) {
                imported.collections.push(collection(item, &mut secrets)?);
            }
            imported.environments = list(&document["environments"]).map(environment).collect();
            let globals = &document["globals"];
            imported.globals = variables(if globals.is_array() {
                globals
            } else {
                &globals["values"]
            });
        }
        _ => return Err("Unsupported import format.".into()),
    }
    Ok(with_secrets(imported, secrets))
}

/// Adds the secrets the collections refer to as globals.
fn with_secrets(mut imported: Imported, secrets: MovedSecrets) -> Imported {
    imported.moved = secrets.len();
    let used = serde_json::to_string(&imported.collections).unwrap_or_default();
    let referenced: HashSet<&str> = used
        .split("{{")
        .skip(1)
        .filter_map(|rest| rest.split_once("}}").map(|(name, _)| name))
        .collect();
    let known: HashSet<String> = imported
        .globals
        .iter()
        .filter_map(|row| row["key"].as_str().map(str::to_owned))
        .collect();
    for (key, value) in secrets {
        if !known.contains(&key) && referenced.contains(key.as_str()) {
            imported
                .globals
                .push(json!({"key":key,"type":"secret","sharedValue":"",
                "currentValue":value,"enabled":true}));
        }
    }
    imported
}

/// Reads a file of any format in the Import menu.
pub fn import_file(format: &str, source: &str) -> Result<Imported, String> {
    let source = source.trim_start_matches('\u{feff}');
    let document = || {
        serde_json::from_str::<Value>(source)
            .ok()
            .filter(Value::is_object)
            .ok_or_else(|| {
                if format == "openapi" && !source.trim_start().starts_with('{') {
                    "OpenAPI YAML is not supported: this installation has no YAML parser; \
                     import JSON instead"
                        .to_owned()
                } else {
                    format!("Invalid {format} JSON.")
                }
            })
    };
    let mut imported = Imported::default();
    imported.collections = match format {
        "openapi" => vec![openapi(&document()?)?],
        "dothttp" => vec![dot_http(source)?],
        "insomnia" => insomnia(&document()?)?,
        "bruno" => {
            imported.warnings.push(
                "Bruno import is best effort: advanced tags, tests and collection \
                 configuration may need adjustment."
                    .to_owned(),
            );
            vec![bruno(source)?]
        }
        "har" => vec![har(&document()?)?],
        _ => return import_postman(format, source),
    };
    let mut secrets = MovedSecrets::new();
    for collection in &mut imported.collections {
        sanitize_collection(collection, &mut secrets);
    }
    Ok(with_secrets(imported, secrets))
}
