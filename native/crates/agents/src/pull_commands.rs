//! Finds the `gh pr` and `az repos pr` calls a shell command really runs, not ones it only mentions.

use crate::pull_links::{github_link, pull_url};
use std::collections::HashMap;

/// One pull request call inside a shell command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShellPull {
    /// `github` or `azure`.
    pub host: &'static str,
    /// `opened`, `reopened`, `merged`, `closed` or `seen`.
    pub action: &'static str,
    pub number: u64,
    /// The link, when the command itself names enough to make it.
    pub url: String,
    pub title: String,
    /// The folder the call runs in; `None` when a `cd` before it cannot be followed.
    pub cwd: Option<String>,
}

/// Splits a command into the word lists of its simple commands, keeping quoted text as one word.
fn segments(command: &str) -> Vec<Vec<String>> {
    let mut all = Vec::new();
    let mut words: Vec<String> = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    let mut heredoc: Vec<String> = Vec::new();
    let joined = command.replace("\\\r\n", " ").replace("\\\n", " ");
    let joined = joined.replace("`\r\n", " ").replace("`\n", " ");
    for line in joined.lines() {
        if let Some(end) = heredoc.last() {
            if line.trim() == end {
                heredoc.pop();
            }
            continue;
        }
        for ch in line.chars() {
            match quote {
                Some(open) if ch == open => quote = None,
                Some(_) => word.push(ch),
                None if ch == '"' || ch == '\'' => quote = Some(ch),
                None if ch.is_whitespace() => end_word(&mut word, &mut words),
                None if ";&|(){}".contains(ch) => {
                    end_word(&mut word, &mut words);
                    end_segment(&mut words, &mut all);
                }
                None => word.push(ch),
            }
        }
        if quote.is_some() {
            word.push('\n');
            continue;
        }
        end_word(&mut word, &mut words);
        for (at, each) in words.iter().enumerate() {
            let Some(tag) = each.strip_prefix("<<") else {
                continue;
            };
            let tag = tag.trim_start_matches('-');
            let tag = if tag.is_empty() {
                words.get(at + 1).map_or("", String::as_str)
            } else {
                tag
            };
            if !tag.is_empty() {
                heredoc.push(tag.to_string());
            }
        }
        end_segment(&mut words, &mut all);
    }
    end_word(&mut word, &mut words);
    end_segment(&mut words, &mut all);
    all
}

fn end_word(word: &mut String, words: &mut Vec<String>) {
    if !word.is_empty() {
        words.push(std::mem::take(word));
    }
}

fn end_segment(words: &mut Vec<String>, all: &mut Vec<Vec<String>>) {
    if !words.is_empty() {
        all.push(std::mem::take(words));
    }
}

fn absolute(path: &str) -> bool {
    path.get(1..2) == Some(":") || path.starts_with('/') || path.starts_with('\\')
}

/// Where `cd target` leaves a command that ran in `from`.
fn moved(from: Option<&str>, target: &str) -> Option<String> {
    if target.contains(['$', '~', '%', '*']) || target == "-" {
        return None;
    }
    let bytes = target.as_bytes();
    if bytes.len() > 2 && bytes[0] == b'/' && bytes[1].is_ascii_alphabetic() && bytes[2] == b'/' {
        let drive = char::from(bytes[1]).to_ascii_uppercase();
        return Some(format!("{drive}:{}", &target[2..]));
    }
    if absolute(target) {
        return target.get(1..2).map(|_| target.to_string());
    }
    from.filter(|from| !from.is_empty())
        .map(|from| format!("{}/{target}", from.trim_end_matches(['/', '\\'])))
}

/// The value of `--name value`, `--name=value` or `-n value`.
fn value_of<'a>(words: &'a [String], names: &[&str]) -> Option<&'a str> {
    words.iter().enumerate().find_map(|(at, word)| {
        names.iter().find_map(|name| {
            if word == name {
                words.get(at + 1).map(String::as_str)
            } else {
                word.strip_prefix(name)?.strip_prefix('=')
            }
        })
    })
}

const GH_VALUES: &[&str] = &[
    "-R",
    "--repo",
    "-b",
    "--body",
    "-F",
    "--body-file",
    "-t",
    "--title",
    "--subject",
    "-B",
    "--base",
    "-H",
    "--head",
    "--json",
    "-q",
    "--jq",
    "--template",
    "--match-head-commit",
    "-A",
    "--author-email",
    "--comment",
    "--reviewer",
    "--label",
    "--interval",
];

fn github(args: &[String]) -> Option<ShellPull> {
    let verb = args.first()?.as_str();
    let action = match verb {
        "create" => "opened",
        "reopen" => "reopened",
        "merge" if !args.iter().any(|word| word == "--auto") => "merged",
        "close" => "closed",
        "merge" | "view" | "checks" | "comment" | "review" | "edit" | "diff" | "ready"
        | "checkout" => "seen",
        _ => return None,
    };
    let mut target = None;
    let mut skip = false;
    for word in &args[1..] {
        if std::mem::take(&mut skip) {
            continue;
        }
        if word.starts_with('-') {
            skip = GH_VALUES.contains(&word.as_str()) || (verb == "close" && word == "-c");
        } else if target.is_none() {
            target = Some(word.as_str());
        }
    }
    let target = target.filter(|_| verb != "create").unwrap_or_default();
    let number = target.trim_start_matches('#').parse::<u64>().unwrap_or(0);
    let url = pull_url(target)
        .or_else(|| {
            let repository = value_of(args, &["-R", "--repo"])?;
            github_link(repository.trim_start_matches("github.com/"), number)
        })
        .unwrap_or_default();
    let title = if verb == "create" {
        value_of(args, &["--title", "-t"]).unwrap_or_default()
    } else {
        ""
    };
    Some(ShellPull {
        host: "github",
        action,
        number,
        url,
        title: title.chars().take(200).collect(),
        cwd: None,
    })
}

fn azure(args: &[String]) -> Option<ShellPull> {
    let verb = args.first()?.as_str();
    let action = match verb {
        "create" => "opened",
        "update" => match value_of(args, &["--status"]) {
            Some("completed") => "merged",
            Some("abandoned") => "closed",
            _ => "seen",
        },
        "show" | "set-vote" | "reviewer" | "work-item" | "checkout" | "policy" => "seen",
        _ => return None,
    };
    let number = value_of(args, &["--id"])
        .and_then(|id| id.parse::<u64>().ok())
        .unwrap_or(0);
    let title = if verb == "create" {
        value_of(args, &["--title"]).unwrap_or_default()
    } else {
        ""
    };
    Some(ShellPull {
        host: "azure",
        action,
        number,
        url: String::new(),
        title: title.chars().take(200).collect(),
        cwd: None,
    })
}

/// `NAME=value`, when the value is plain text.
fn assigned(word: &str) -> Option<(String, String)> {
    let (name, value) = word.split_once('=')?;
    let plain = !name.is_empty()
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_');
    (plain && !value.contains('$')).then(|| (name.to_string(), value.to_string()))
}

/// The words with each `$NAME` that was set before replaced by its value.
fn filled(words: Vec<String>, named: &HashMap<String, String>) -> Vec<String> {
    let value = |word: &String| named.get(word.strip_prefix('$')?);
    words
        .into_iter()
        .flat_map(|word| match value(&word) {
            Some(value) => value.split_whitespace().map(str::to_string).collect(),
            None => vec![word],
        })
        .collect()
}

/// The pull request calls `command` runs, from the folder `cwd`.
pub(crate) fn pull_calls(command: &str, cwd: &str) -> Vec<ShellPull> {
    if !command.contains("pr") {
        return Vec::new();
    }
    let mut here = Some(cwd.to_string());
    let mut calls = Vec::new();
    let mut named: HashMap<String, String> = HashMap::new();
    for words in segments(command) {
        let words = filled(words, &named);
        let start = words
            .iter()
            .position(|word| !(word.contains('=') && !word.starts_with('-')) && word != "$")
            .unwrap_or(words.len());
        // Kept for the calls after it; one set for a single call has a program behind it.
        if start == words.len() {
            named.extend(words.iter().filter_map(|word| assigned(word)));
        }
        let words = &words[start..];
        let program = words.first().map_or("", String::as_str);
        let rest = words.get(1..).unwrap_or_default();
        let word = |at: usize| rest.get(at).map_or("", String::as_str);
        let call = match program {
            "cd" | "Set-Location" | "pushd" => {
                let target = rest.iter().find(|each| !each.starts_with('-'));
                here = target.and_then(|target| moved(here.as_deref(), target));
                None
            }
            "gh" | "gh.exe" if word(0) == "pr" => github(&rest[1..]),
            "az" | "az.cmd" if word(0) == "repos" && word(1) == "pr" => azure(&rest[2..]),
            _ => None,
        };
        if let Some(mut call) = call {
            call.cwd.clone_from(&here);
            calls.push(call);
        }
    }
    calls
}
