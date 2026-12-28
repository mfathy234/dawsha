//! The MCP tools of `dawsha-app`: what the caller's project cost, its release, the order agents take over at a limit,
//! leftovers to clean up, approved mockups beside the built screen, and what happened while the person was away. A
//! session reads and prepares; it never releases, switches, deletes or approves anything.

use std::io::{self, BufRead, Write};

use crate::missions_mcp::{serve, Server};
use serde_json::{json, Map, Value};

/// The tools in the order the MCP page lists them.
pub const TOOLS: [&str; 10] = [
    "cost_report",
    "release_status",
    "release_draft",
    "limits_order",
    "limits_suggest",
    "cleanup_list",
    "cleanup_suggest",
    "mockup_suggest",
    "mockup_compare",
    "away_summary",
];
pub const NOTES_MAX: usize = 8_000;
pub const WORDS_MAX: usize = 1_000;
const NAME_MAX: usize = 200;
const RANGES: &[&str] = &["today", "7d", "30d"];
const GROUPS: &[&str] = &["day", "session", "release"];

const WRONG: &str = "Invalid tool arguments.";

/// One argument: its name, the most characters, whether it may hold lines, and the only words it takes.
struct Arg {
    name: &'static str,
    max: usize,
    lines: bool,
    one_of: &'static [&'static str],
    needed: bool,
}

const fn arg(name: &'static str, max: usize, needed: bool) -> Arg {
    Arg {
        name,
        max,
        lines: false,
        one_of: &[],
        needed,
    }
}

const fn choice(name: &'static str, one_of: &'static [&'static str]) -> Arg {
    Arg {
        one_of,
        ..arg(name, NAME_MAX, false)
    }
}

/// What a tool tells the agent, and the arguments it takes.
fn about(name: &str) -> Option<(&'static str, Vec<Arg>)> {
    Some(match name {
        "cost_report" => (
            "What this project's sessions used, at API prices. An estimate, not a bill.",
            vec![choice("range", RANGES), choice("by", GROUPS)],
        ),
        "release_status" => (
            "Read where the next release of this project stands: pull request, checks, version and notes.",
            Vec::new(),
        ),
        "release_draft" => (
            "Suggest the version and the notes of the next release. The person reads them and is the only one who can release.",
            vec![
                arg("version", 40, false),
                Arg {
                    lines: true,
                    ..arg("notes", NOTES_MAX, true)
                },
            ],
        ),
        "limits_order" => (
            "Read which agent takes over when one reaches its usage limit, and which have room.",
            Vec::new(),
        ),
        "limits_suggest" => (
            "Suggest another order, as agent ids from limits_order separated by commas. It changes nothing until the person accepts.",
            vec![arg("order", NAME_MAX, true), arg("why", WORDS_MAX, false)],
        ),
        "cleanup_list" => (
            "List what this project left behind: worktrees, build folders and finished branches, with sizes and what is locked.",
            Vec::new(),
        ),
        "cleanup_suggest" => (
            "Suggest what to clean up, as ids from cleanup_list separated by commas. It deletes nothing; the person decides.",
            vec![arg("ids", WORDS_MAX, true), arg("why", WORDS_MAX, false)],
        ),
        "mockup_suggest" => (
            "Suggest a picture as the mockup of one check you showed with checks_show, by its title. Only the person can approve it.",
            vec![arg("check", NAME_MAX, true), arg("path", WORDS_MAX, true)],
        ),
        "mockup_compare" => (
            "Read where the built screen differs from the approved mockup of a check, and what the person sent back. You may name places with lines such as \"1: Stamps are smaller\". The person can also send comments on a picture.",
            vec![
                arg("check", NAME_MAX, true),
                Arg {
                    lines: true,
                    ..arg("names", WORDS_MAX, false)
                },
            ],
        ),
        "away_summary" => (
            "Read what happened in this project while the person was away: what waits for them, what failed and what got done.",
            Vec::new(),
        ),
        _ => return None,
    })
}

fn tools() -> Value {
    TOOLS
        .iter()
        .filter_map(|name| about(name).map(|(words, args)| described(name, words, &args)))
        .collect()
}

fn described(name: &str, words: &str, args: &[Arg]) -> Value {
    let properties: Map<String, Value> = args
        .iter()
        .map(|arg| {
            let value = match arg.one_of {
                [] => json!({ "type": "string", "maxLength": arg.max }),
                words => json!({ "type": "string", "enum": words }),
            };
            (arg.name.to_owned(), value)
        })
        .collect();
    let needed: Vec<&str> = args.iter().filter(|a| a.needed).map(|a| a.name).collect();
    json!({
        "name": name,
        "description": words,
        "inputSchema": {
            "type": "object",
            "properties": properties,
            "required": needed,
            "additionalProperties": false
        }
    })
}

fn checked(arg: &Arg, value: &Value) -> Result<Value, String> {
    let text = value.as_str().map(str::trim).ok_or(WRONG)?;
    let plain = !text
        .chars()
        .any(|c| c.is_control() && !(arg.lines && matches!(c, '\n' | '\r' | '\t')));
    let fits = text.chars().count() <= arg.max && !(arg.needed && text.is_empty());
    if !plain || !fits {
        return Err(format!(
            "Give {} as text of at most {} characters.",
            arg.name, arg.max
        ));
    }
    if !arg.one_of.is_empty() && !arg.one_of.contains(&text) {
        return Err(format!(
            "{} is one of: {}.",
            arg.name,
            arg.one_of.join(", ")
        ));
    }
    Ok(text.into())
}

/// Maps a validated tool call to the words sent to the window.
pub fn request_args(name: &str, input: &Value) -> Result<Vec<String>, String> {
    let (_, args) = about(name).ok_or("Unknown tool.")?;
    let input = input.as_object().ok_or(WRONG)?;
    let known = input.keys().all(|key| args.iter().any(|a| a.name == key));
    let whole = args.iter().all(|a| !a.needed || input.contains_key(a.name));
    if !known || !whole {
        return Err(WRONG.into());
    }
    let mut kept = Map::new();
    for arg in &args {
        if let Some(value) = input.get(arg.name) {
            kept.insert(arg.name.to_owned(), checked(arg, value)?);
        }
    }
    Ok(vec![
        "app".to_owned(),
        name.to_owned(),
        Value::Object(kept).to_string(),
    ])
}

/// Serves the tools over stdio.
pub fn serve_app<R, W, F>(input: R, output: W, send: F) -> io::Result<()>
where
    R: BufRead,
    W: Write,
    F: FnMut(Vec<String>) -> Result<crate::Reply, String>,
{
    let server = Server {
        name: "dawsha-app",
        tools,
        request_args,
    };
    serve(input, output, send, &server)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_is_checked_before_it_is_sent() {
        assert_eq!(tools().as_array().map(Vec::len), Some(TOOLS.len()));
        let sent = request_args("cost_report", &json!({ "range": "7d" })).expect("fits");
        assert_eq!(sent, ["app", "cost_report", r#"{"range":"7d"}"#]);
        for (name, input) in [
            ("cost_report", json!({ "range": "year" })),
            ("cost_report", json!({ "project": "other" })),
            ("release_draft", json!({ "version": "1.0.0" })),
            ("release_draft", json!({ "notes": "a\u{1b}[2J" })),
            ("cleanup_suggest", json!({ "ids": " " })),
            ("release", json!({})),
        ] {
            assert!(request_args(name, &input).is_err(), "{name} {input}");
        }
    }
}
