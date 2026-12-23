//! Whether a collection's scripts may run: the person trusts their text once on this computer.

use crate::resolve::by_id;
use crate::script_chain;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

/// What to do with the scripts around one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScriptTrust {
    /// Trusted on this computer, or there is nothing to run.
    Run,
    /// The person has to be asked; `entry` is what trusting them saves.
    Ask {
        /// Collection id and a digest of every script in it.
        entry: String,
        /// Collection name, for the question.
        name: String,
    },
    /// There is no collection to trust them under.
    Skip,
}

/// Judges the scripts that would run when `request` is sent from `collection_id`.
pub fn script_trust(
    workspace: &Value,
    collection_id: Option<&str>,
    request: &Value,
) -> ScriptTrust {
    let collection = by_id(workspace, "collections", collection_id);
    let runs = script_chain(collection, request).iter().any(|scripts| {
        texts(scripts)
            .iter()
            .any(|text| text.as_str().is_some_and(|text| !text.is_empty()))
    });
    if !runs {
        return ScriptTrust::Run;
    }
    let Some(collection) = collection else {
        return if collection_id.is_none() {
            ScriptTrust::Run
        } else {
            ScriptTrust::Skip
        };
    };
    let entry = entry(collection, request);
    let trusted = workspace["trustedScripts"]
        .as_array()
        .is_some_and(|all| all.iter().any(|item| item.as_str() == Some(&entry)));
    if trusted {
        ScriptTrust::Run
    } else {
        ScriptTrust::Ask {
            entry,
            name: collection["name"].as_str().unwrap_or("").to_owned(),
        }
    }
}

/// Adds `entry` to the trusted list in place of an older one of the same collection.
pub fn add_trust(trusted: &mut Value, entry: &str) {
    let prefix = entry.rsplit_once('@').map_or(entry, |(id, _)| id);
    let mut all: Vec<Value> = trusted.as_array().cloned().unwrap_or_default();
    all.retain(|item| {
        item.as_str()
            .and_then(|item| item.rsplit_once('@'))
            .is_none_or(|(id, _)| id != prefix)
    });
    all.push(Value::String(entry.to_owned()));
    *trusted = Value::Array(all);
}

fn texts(scripts: &Value) -> [Value; 2] {
    [
        scripts["preRequest"].clone(),
        scripts["postResponse"].clone(),
    ]
}

/// The digest covers the request as it is about to run, so an edited script asks again.
fn entry(collection: &Value, request: &Value) -> String {
    let scripts = |key: &str| -> BTreeMap<String, [Value; 2]> {
        collection[key]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(id, item)| (id.clone(), texts(&item["scripts"])))
            .collect()
    };
    let mut requests = scripts("requests");
    if let Some(id) = request["id"].as_str() {
        let own = texts(&request["scripts"]);
        let written = own
            .iter()
            .any(|text| text.as_str().is_some_and(|text| !text.is_empty()));
        if written || requests.contains_key(id) {
            requests.insert(id.to_owned(), own);
        }
    }
    let all = json!([texts(&collection["scripts"]), scripts("folders"), requests]);
    let digest: String = Sha256::digest(all.to_string().as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("{}@{digest}", collection["id"].as_str().unwrap_or(""))
}
