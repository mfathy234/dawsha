//! The Add and Edit form's state, its validation (Electron's sentences, word for word) and the draft it saves.

use crate::mcp_service::{is_secret_name, EditTarget, NewServer, Projects};
use dawsha_mcp::ServerDraft;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The longest server name, in characters.
const NAME_MAX: usize = 64;
/// The longest command, in characters.
const COMMAND_MAX: usize = 1000;
/// The most arguments, and the longest argument.
const ARGS_MAX: usize = 100;
const ARG_MAX: usize = 2000;
/// The most environment variables or headers.
const PAIRS_MAX: usize = 100;
/// The longest variable or header name, and value.
const KEY_MAX: usize = 200;
const VALUE_MAX: usize = 4000;
/// The longest URL.
const URL_MAX: usize = 2000;

/// The agents the form can add a server to, in the order the form shows them.
pub const AGENTS: [&str; 2] = ["claude", "codex"];

/// Which list of name and value rows a row belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairGroup {
    /// Environment variables of a command server.
    Env,
    /// Headers of an HTTP or SSE server.
    Headers,
}

/// One name and value row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pair {
    /// The variable or header name.
    pub key: String,
    /// Its value; secret values are shown masked.
    pub value: String,
}

/// Which half of a row a text change is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairPart {
    /// The name.
    Key,
    /// The value.
    Value,
}

/// A change the user makes in the form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormEdit {
    /// The server name.
    Name(String),
    /// Tick or untick an agent by its id.
    ToggleAgent(&'static str),
    /// The scope: `user`, `project` or `shared`.
    Scope(&'static str),
    /// The project the scope belongs to, by its index in the form's project list.
    Project(usize),
    /// The connection: `stdio`, `http` or `sse`.
    Transport(&'static str),
    /// The program to run.
    Command(String),
    /// The text of one argument row.
    Arg {
        /// The row's index.
        index: usize,
        /// The text now in the field.
        text: String,
    },
    /// Add an empty argument row.
    AddArg,
    /// Remove one argument row.
    RemoveArg(usize),
    /// The URL.
    Url(String),
    /// Text typed into one row.
    Pair {
        /// The list the row is in.
        group: PairGroup,
        /// The row's index.
        index: usize,
        /// The name or the value.
        part: PairPart,
        /// The text now in the field.
        text: String,
    },
    /// Add an empty row to a list.
    AddPair(PairGroup),
    /// Remove one row from a list.
    RemovePair(PairGroup, usize),
}

/// The form's state while it is open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McpForm {
    /// The listed server being edited, or None when adding.
    pub editing: Option<EditTarget>,
    /// The server name.
    pub name: String,
    /// The agents ticked in Add; Edit keeps the one agent of the server.
    pub agents: Vec<&'static str>,
    /// The scope: `user`, `project` or `shared`.
    pub scope: &'static str,
    /// The projects the scopes can use, as the window knows them.
    pub projects: Projects,
    /// The index of the chosen project.
    pub project: usize,
    /// The connection: `stdio`, `http` or `sse`.
    pub transport: &'static str,
    /// The program to run.
    pub command: String,
    /// The arguments, in order.
    pub args: Vec<String>,
    /// The URL.
    pub url: String,
    /// The environment variables.
    pub env: Vec<Pair>,
    /// The headers.
    pub headers: Vec<Pair>,
    /// The problem with each field, keyed by field name (`name`, `command`, `env0`, ...).
    pub errors: BTreeMap<String, String>,
    /// A sentence from a failed save.
    pub message: Option<String>,
    /// True while a save or removal runs.
    pub saving: bool,
}

/// The default form for a new server: Claude Code, user scope, a command.
pub fn new_form(projects: Projects) -> McpForm {
    McpForm {
        editing: None,
        name: String::new(),
        agents: vec!["claude"],
        scope: "user",
        projects,
        project: 0,
        transport: "stdio",
        command: String::new(),
        args: Vec::new(),
        url: String::new(),
        env: Vec::new(),
        headers: Vec::new(),
        errors: BTreeMap::new(),
        message: None,
        saving: false,
    }
}

/// The form for a listed server, filled from its file.
pub fn edit_form(target: EditTarget, projects: Projects) -> McpForm {
    let draft = &target.draft;
    let agent = AGENTS
        .into_iter()
        .find(|agent| *agent == target.agent)
        .unwrap_or("claude");
    let scope = match target.scope.as_str() {
        "project" => "project",
        "shared" => "shared",
        _ => "user",
    };
    let project = target
        .project
        .as_ref()
        .and_then(|chosen| projects.iter().position(|item| item == chosen))
        .unwrap_or(0);
    let (env, headers) = (pairs_of(&draft.env), pairs_of(&draft.headers));
    let transport = match draft.transport.as_str() {
        "sse" => "sse",
        "http" => "http",
        _ => "stdio",
    };
    McpForm {
        name: draft.name.clone(),
        agents: vec![agent],
        scope,
        project,
        transport,
        command: draft.command.clone(),
        args: draft.args.clone(),
        url: draft.url.clone(),
        env,
        headers,
        editing: Some(target),
        ..new_form(projects)
    }
}

fn pairs_of(pairs: &[(String, String)]) -> Vec<Pair> {
    pairs
        .iter()
        .map(|(key, value)| Pair {
            key: key.clone(),
            value: value.clone(),
        })
        .collect()
}

/// Whether a value in a row should be shown as a secret.
pub fn is_secret_row(pair: &Pair) -> bool {
    is_secret_name(&pair.key)
}

impl McpForm {
    /// Applies one change. The errors shown for a field clear when the field changes.
    pub fn apply(&mut self, edit: FormEdit) {
        match edit {
            FormEdit::Name(text) => self.name = text,
            FormEdit::ToggleAgent(agent) => self.toggle_agent(agent),
            FormEdit::Scope(scope) => {
                if scope == "user" || !self.project_scopes_off() {
                    self.scope = scope;
                }
            }
            FormEdit::Project(index) => self.project = index,
            FormEdit::Transport(transport) => self.transport = transport,
            FormEdit::Command(text) => self.command = text,
            FormEdit::Arg { index, text } => {
                if let Some(arg) = self.args.get_mut(index) {
                    *arg = text;
                }
            }
            FormEdit::AddArg => self.args.push(String::new()),
            FormEdit::RemoveArg(index) => {
                if index < self.args.len() {
                    self.args.remove(index);
                }
            }
            FormEdit::Url(text) => self.url = text,
            FormEdit::Pair {
                group,
                index,
                part,
                text,
            } => {
                if let Some(pair) = self.rows_mut(group).get_mut(index) {
                    match part {
                        PairPart::Key => pair.key = text,
                        PairPart::Value => pair.value = text,
                    }
                }
            }
            FormEdit::AddPair(group) => self.rows_mut(group).push(Pair {
                key: String::new(),
                value: String::new(),
            }),
            FormEdit::RemovePair(group, index) => {
                let rows = self.rows_mut(group);
                if index < rows.len() {
                    rows.remove(index);
                }
            }
        }
        self.message = None;
    }

    fn toggle_agent(&mut self, agent: &'static str) {
        if self.agents.contains(&agent) {
            self.agents.retain(|item| *item != agent);
        } else {
            self.agents.push(agent);
        }
        self.agents
            .sort_by_key(|item| AGENTS.iter().position(|a| a == item));
        if self.agents.contains(&"codex") {
            self.scope = "user";
        }
    }

    fn rows_mut(&mut self, group: PairGroup) -> &mut Vec<Pair> {
        match group {
            PairGroup::Env => &mut self.env,
            PairGroup::Headers => &mut self.headers,
        }
    }

    /// Whether the scope choices other than User are off: Codex only has a user file.
    pub fn project_scopes_off(&self) -> bool {
        self.agents.contains(&"codex") || self.projects.is_empty()
    }

    /// Checks every field the way Electron does and stores the problems. Returns true when the form can be saved.
    pub fn validate(&mut self) -> bool {
        self.errors = self.problems();
        self.errors.is_empty()
    }

    /// The sentence above the form: how many fields need fixing, or the last save's message.
    pub fn banner(&self) -> Option<String> {
        match self.errors.len() {
            0 => self.message.clone(),
            1 => Some("1 thing needs fixing before this can be saved.".into()),
            n => Some(format!("{n} things need fixing before this can be saved.")),
        }
    }

    fn problems(&self) -> BTreeMap<String, String> {
        let mut errors = BTreeMap::new();
        if let Some(message) = name_problem(self.name.trim(), &self.agents) {
            errors.insert("name".into(), message);
        }
        if self.agents.is_empty() {
            errors.insert("agents".into(), "Choose at least one agent.".into());
        }
        if self.scope != "user"
            && (self.agents.iter().any(|agent| *agent != "claude") || self.projects.is_empty())
        {
            errors.insert(
                "scope".into(),
                "Choose a project, and only Claude Code can use project scopes.".into(),
            );
        }
        if self.agents.contains(&"codex") && self.transport == "sse" {
            errors.insert(
                "transport".into(),
                "Codex does not support SSE. Choose HTTP or Command.".into(),
            );
        }
        if self.env.len() > PAIRS_MAX || self.headers.len() > PAIRS_MAX {
            errors.insert("env0".into(), "There are too many entries.".into());
        }
        if self.transport == "stdio" {
            self.command_problems(&mut errors);
        } else {
            self.url_problems(&mut errors);
        }
        errors
    }

    fn command_problems(&self, errors: &mut BTreeMap<String, String>) {
        let command = self.command.trim();
        if command.is_empty() {
            errors.insert(
                "command".into(),
                "Enter the program to run, for example npx or uvx.".into(),
            );
        } else if self.command.chars().count() > COMMAND_MAX || has_line_break(&self.command) {
            errors.insert(
                "command".into(),
                "That command is too long or has a line break.".into(),
            );
        }
        let args = self.draft_args();
        if args.len() > ARGS_MAX || args.iter().any(|arg| arg.chars().count() > ARG_MAX) {
            errors.insert(
                "args".into(),
                "There are too many arguments, or one is too long.".into(),
            );
        }
        pair_problems(&self.env, "env", errors);
    }

    fn url_problems(&self, errors: &mut BTreeMap<String, String>) {
        if !valid_url(self.url.trim()) {
            errors.insert(
                "url".into(),
                "Enter a full address that starts with http:// or https://.".into(),
            );
        }
        pair_problems(&self.headers, "hdr", errors);
    }

    fn draft_args(&self) -> Vec<String> {
        self.args
            .iter()
            .filter(|arg| !arg.trim().is_empty())
            .cloned()
            .collect()
    }

    /// The draft the form saves, with names and addresses trimmed.
    pub fn draft(&self) -> ServerDraft {
        ServerDraft {
            name: self.name.trim().into(),
            transport: self.transport.into(),
            command: self.command.trim().into(),
            args: self.draft_args(),
            env: pairs_out(&self.env),
            url: self.url.trim().into(),
            headers: pairs_out(&self.headers),
        }
    }

    /// The save request for Add: the draft with the agents and the scope's project.
    pub fn new_server(&self) -> NewServer {
        NewServer {
            draft: self.draft(),
            agents: self
                .agents
                .iter()
                .map(|agent| (*agent).to_string())
                .collect(),
            scope: self.scope.into(),
            project: self.projects.get(self.project).cloned(),
        }
    }

    /// The project's folder the scope uses, when the scope needs one.
    pub fn project_folder(&self) -> Option<PathBuf> {
        self.projects
            .get(self.project)
            .map(|(_, folder)| folder.clone())
    }
}

fn pairs_out(rows: &[Pair]) -> Vec<(String, String)> {
    rows.iter()
        .map(|pair| (pair.key.trim().to_string(), pair.value.clone()))
        .collect()
}

fn has_line_break(text: &str) -> bool {
    text.chars().any(|c| c == '\r' || c == '\n' || c == '\0')
}

fn name_problem(name: &str, agents: &[&str]) -> Option<String> {
    if name.is_empty() {
        return Some("Enter a name for the server.".into());
    }
    if name.chars().count() > NAME_MAX {
        return Some(format!("Use {NAME_MAX} characters or fewer."));
    }
    let reserved = ["__proto__", "constructor", "prototype"].contains(&name);
    let starts_ok = name.chars().next().is_some_and(char::is_alphanumeric);
    let chars_ok = name
        .chars()
        .all(|c| c.is_alphanumeric() || " _.-".contains(c));
    if reserved || !starts_ok || !chars_ok {
        return Some(
            "Start with a letter or digit, then use letters, digits, spaces, dots, dashes and underscores."
                .into(),
        );
    }
    let codex = agents.contains(&"codex");
    let codex_ok = name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if codex && !codex_ok {
        return Some(
            "Codex names use letters, digits, dashes and underscores, with no spaces.".into(),
        );
    }
    None
}

fn pair_problems(rows: &[Pair], prefix: &str, errors: &mut BTreeMap<String, String>) {
    let env = prefix == "env";
    let mut seen: Vec<String> = Vec::new();
    for (index, pair) in rows.iter().enumerate() {
        let key = format!("{prefix}{index}");
        let key_ok = if env {
            env_name_ok(&pair.key)
        } else {
            header_name_ok(&pair.key)
        };
        if !key_ok || pair.key.chars().count() > KEY_MAX {
            let message = if env {
                "Variable names use letters, digits and underscores, with no spaces."
            } else {
                "Enter a valid header name, with no spaces."
            };
            errors.insert(key, message.into());
        } else if seen.contains(&pair.key.to_lowercase()) {
            let message = if env {
                "Variable names must be different."
            } else {
                "Header names must be different."
            };
            errors.insert(key, message.into());
        } else if pair.value.chars().count() > VALUE_MAX || has_line_break(&pair.value) {
            errors.insert(key, "That value is too long or has a line break.".into());
        }
        seen.push(pair.key.to_lowercase());
    }
}

fn env_name_ok(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn header_name_ok(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(c))
}

fn valid_url(url: &str) -> bool {
    if url.chars().count() > URL_MAX || has_line_break(url) {
        return false;
    }
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"));
    rest.is_some_and(|rest| {
        let host = rest.split('/').next().unwrap_or_default();
        !host.is_empty() && !host.chars().any(char::is_whitespace)
    })
}
