//! A collection written out as a Postman v2.1 document.

use crate::import::{list, text};
use crate::sanitize::{
    sanitize_auth, sanitize_json_text, sanitize_pairs, sanitize_request, MovedSecrets,
};
use serde_json::{json, Value};

const RENAMED_AUTH: [(&str, &str); 3] = [
    ("addTo", "in"),
    ("grant", "grant_type"),
    ("tokenUrl", "accessTokenUrl"),
];

const SCHEMA: &str = "https://schema.getpostman.com/json/collection/v2.1.0/collection.json";

fn export_auth(auth: &Value) -> Option<Value> {
    let kind = match text(auth, "type") {
        "" | "inherit" => return None,
        "none" => return Some(json!({"type":"noauth"})),
        "aws" => "awsv4",
        other => other,
    };
    let rows: Vec<Value> = auth
        .as_object()?
        .iter()
        .filter(|(key, value)| key.as_str() != "type" && !value.is_null())
        .map(|(key, value)| {
            let name = RENAMED_AUTH
                .iter()
                .find(|(from, _)| from == key)
                .map_or(key.as_str(), |(_, to)| to);
            json!({"key":name,"value":value,"type":"string"})
        })
        .collect();
    let mut out = json!({"type":kind});
    out[kind] = Value::Array(rows);
    Some(out)
}

fn export_pairs(rows: &Value) -> Value {
    list(rows)
        .map(|row| {
            let mut out = json!({"key":row["key"],"value":row["value"],
                "disabled":row["enabled"] == false});
            if !text(row, "description").is_empty() {
                out["description"] = row["description"].clone();
            }
            out
        })
        .collect()
}

fn export_scripts(scripts: &Value) -> Value {
    [("prerequest", "preRequest"), ("test", "postResponse")]
        .iter()
        .filter(|(_, key)| !text(scripts, key).is_empty())
        .map(|(listen, key)| {
            json!({"listen":listen,"script":{"type":"text/javascript",
                "exec":text(scripts, key).split('\n').collect::<Vec<_>>()}})
        })
        .collect()
}

fn export_body(body: &Value) -> Option<Value> {
    Some(match text(body, "type") {
        "raw" => json!({"mode":"raw","raw":body["text"],
            "options":{"raw":{"language":body["language"]}}}),
        "urlencoded" => json!({"mode":"urlencoded","urlencoded":export_pairs(&body["fields"])}),
        "form" => {
            let fields: Vec<Value> = list(&body["fields"])
                .map(|field| {
                    let mut out = json!({"key":field["key"],"type":field["type"],
                        "disabled":field["enabled"] == false});
                    let slot = if field["type"] == "file" {
                        "src"
                    } else {
                        "value"
                    };
                    out[slot] = field["value"].clone();
                    out
                })
                .collect();
            json!({"mode":"formdata","formdata":fields})
        }
        "binary" => json!({"mode":"file","file":{"src":body["file"]}}),
        "graphql" => json!({"mode":"graphql",
            "graphql":{"query":body["query"],"variables":body["variables"]}}),
        _ => return None,
    })
}

fn put(target: &mut Value, key: &str, value: Option<Value>) {
    if let Some(value) = value {
        target[key] = value;
    }
}

fn export_items(collection: &Value, order: &Value, depth: usize) -> Vec<Value> {
    list(order)
        .filter_map(Value::as_str)
        .filter_map(|id| {
            if let Some(folder) = collection["folders"].get(id).filter(|_| depth < 32) {
                let mut out = json!({"name":folder["name"],
                    "event":export_scripts(&folder["scripts"]),
                    "item":export_items(collection, &folder["order"], depth + 1)});
                put(&mut out, "auth", export_auth(&folder["auth"]));
                return Some(out);
            }
            let request = collection["requests"].get(id)?;
            let mut sent = json!({"method":request["method"],
                "header":export_pairs(&request["headers"]),
                "url":{"raw":request["url"],"query":export_pairs(&request["params"]),
                    "variable":export_pairs(&request["pathVariables"])}});
            put(&mut sent, "auth", export_auth(&request["auth"]));
            put(&mut sent, "body", export_body(&request["body"]));
            if !text(request, "docs").is_empty() {
                sent["description"] = request["docs"].clone();
            }
            let examples: Vec<Value> = list(&request["examples"])
                .map(|example| {
                    json!({"name":example["name"],"code":example["status"],
                        "header":export_pairs(&example["headers"]),"body":example["body"]})
                })
                .collect();
            Some(
                json!({"name":request["name"],"event":export_scripts(&request["scripts"]),
                "request":sent,"response":examples}),
            )
        })
        .collect()
}

/// A collection as a Postman v2.1 document. No credential and no secret value is written into it.
pub fn export_postman(collection: &Value, secrets: &[String]) -> Value {
    let mut clean = collection.clone();
    let mut moved = MovedSecrets::new();
    if clean["auth"].is_object() {
        sanitize_auth(&mut clean["auth"], &mut moved);
    }
    for folder in clean["folders"]
        .as_object_mut()
        .into_iter()
        .flat_map(|m| m.values_mut())
    {
        if folder["auth"].is_object() {
            sanitize_auth(&mut folder["auth"], &mut moved);
        }
    }
    for request in clean["requests"]
        .as_object_mut()
        .into_iter()
        .flat_map(|m| m.values_mut())
    {
        sanitize_request(request, &mut moved);
        for example in request["examples"].as_array_mut().into_iter().flatten() {
            sanitize_pairs(&mut example["headers"], &mut moved);
            sanitize_json_text(example, "body", &mut moved);
        }
    }
    sanitize_pairs(&mut clean["variables"], &mut moved);
    let clean = crate::mask_secrets(&clean, secrets);
    let mut info = json!({"name":clean["name"],"_postman_id":clean["id"],"schema":SCHEMA});
    if !text(&clean, "docs").is_empty() {
        info["description"] = clean["docs"].clone();
    }
    let mut out = json!({"info":info,"event":export_scripts(&clean["scripts"]),
        "variable":export_pairs(&clean["variables"]),
        "item":export_items(&clean, &clean["order"], 0)});
    put(&mut out, "auth", export_auth(&clean["auth"]));
    out
}
