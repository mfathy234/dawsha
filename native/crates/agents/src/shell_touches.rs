//! Files a shell command certainly reads or writes. It knows a short list of commands and skips anything it would have to guess.

/// What a command did to a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TouchKind {
    Read,
    Edit,
    Create,
}

#[derive(Debug)]
struct Token {
    text: String,
    op: bool,
}

const BASH_READ: &[&str] = &["cat", "head", "tail", "less", "more", "bat", "nl", "tac"];
const BASH_VALUE_FLAGS: &[&str] = &[
    "-n",
    "-c",
    "--lines",
    "--bytes",
    "-s",
    "--sleep-interval",
    "-w",
    "-b",
    "-v",
];
const PS_READ: &[&str] = &["get-content", "gc", "cat", "type"];
const PS_WRITE: &[&str] = &["set-content", "sc", "add-content", "ac", "out-file"];
const PS_CREATE: &[&str] = &["new-item", "ni"];
const PS_CD: &[&str] = &["cd", "set-location", "sl", "chdir", "pushd"];
const PS_PATH_PARAMS: &[&str] = &["-path", "-literalpath", "-lp", "-pspath", "-filepath"];
const PS_SWITCHES: &[&str] = &[
    "-raw",
    "-wait",
    "-force",
    "-nonewline",
    "-append",
    "-asbytestream",
    "-whatif",
    "-confirm",
    "-noclobber",
    "-passthru",
    "-recurse",
];
const PREFIXES: &[&str] = &["sudo", "time", "command", "env", "nohup", "exec", "&"];

/// Heredoc and here-string bodies are data, not commands.
fn strip_bodies(command: &str, powershell: bool) -> String {
    let mut out = String::new();
    let mut until: Option<String> = None;
    for line in command.lines() {
        if let Some(tag) = &until {
            let closed = if powershell {
                line.starts_with(tag.as_str())
            } else {
                line.trim() == tag
            };
            if closed {
                if powershell {
                    out.push_str(line.get(2..).unwrap_or_default());
                    out.push('\n');
                }
                until = None;
            }
            continue;
        }
        let trimmed = line.trim_end();
        if powershell {
            if let Some(start) = trimmed
                .strip_suffix("@\"")
                .map(|rest| (rest, "\"@"))
                .or_else(|| trimmed.strip_suffix("@'").map(|rest| (rest, "'@")))
            {
                out.push_str(start.0);
                out.push_str("\"\"");
                until = Some(start.1.to_string());
                continue;
            }
        } else if let Some((_, rest)) = line.split_once("<<") {
            if !rest.starts_with('<') {
                let tag: String = rest
                    .trim_start_matches('-')
                    .trim_start()
                    .trim_start_matches(['\'', '"'])
                    .chars()
                    .take_while(|ch| ch.is_alphanumeric() || *ch == '_' || *ch == '-')
                    .collect();
                if tag.starts_with(|ch: char| ch.is_alphabetic() || ch == '_') {
                    until = Some(tag);
                }
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// Splits a command line into simple commands of words and redirects, honouring quotes and escapes.
fn commands(command: &str, powershell: bool) -> Vec<Vec<Token>> {
    let chars = strip_bodies(command, powershell)
        .chars()
        .collect::<Vec<_>>();
    let mut parts = vec![Vec::new()];
    let mut word = String::new();
    let mut in_word = false;
    let mut index = 0;
    let at = |index: usize| chars.get(index).copied().unwrap_or('\0');
    macro_rules! flush {
        () => {
            if in_word {
                if let Some(part) = parts.last_mut() {
                    part.push(Token {
                        text: std::mem::take(&mut word),
                        op: false,
                    });
                }
                in_word = false;
            }
        };
    }
    while index < chars.len() {
        let ch = chars[index];
        let next = at(index + 1);
        match ch {
            '\'' | '"' => {
                let escape = if powershell { '`' } else { '\\' };
                index += 1;
                while index < chars.len() && chars[index] != ch {
                    if ch == '"' && chars[index] == escape && index + 1 < chars.len() {
                        index += 1;
                    }
                    word.push(chars[index]);
                    index += 1;
                }
                in_word = true;
            }
            '\\' if !powershell && next != '\0' => {
                if next != '\n' {
                    word.push(next);
                    in_word = true;
                }
                index += 1;
            }
            '\n' | ';' | '|' => {
                flush!();
                parts.push(Vec::new());
                if next == '|' {
                    index += 1;
                }
            }
            '&' if next == '&' => {
                flush!();
                parts.push(Vec::new());
                index += 1;
            }
            '>' | '<' => {
                // A descriptor digit just before a redirect belongs to it.
                let mut op = String::new();
                if in_word && word.len() == 1 && word.chars().all(|ch| ch.is_ascii_digit()) {
                    op = std::mem::take(&mut word);
                    in_word = false;
                }
                flush!();
                op.push(ch);
                if ch == '<' && next == '<' {
                    while at(index + 1) == '<' {
                        index += 1;
                    }
                    op = "<<".to_string();
                } else {
                    if at(index + 1) == '>' && ch == '>' {
                        op.push('>');
                        index += 1;
                    }
                    if at(index + 1) == '&' {
                        op.push('&');
                        index += 1;
                    }
                }
                if let Some(part) = parts.last_mut() {
                    part.push(Token { text: op, op: true });
                }
            }
            ' ' | '\t' | '\r' => {
                flush!();
            }
            '(' | ')' if !in_word => {}
            _ => {
                word.push(ch);
                in_word = true;
            }
        }
        index += 1;
    }
    if in_word {
        if let Some(part) = parts.last_mut() {
            part.push(Token {
                text: word,
                op: false,
            });
        }
    }
    parts.retain(|part| !part.is_empty());
    parts
}

fn join_path(base: &str, relative: &str) -> String {
    let base = base.replace('\\', "/");
    let relative = relative.replace('\\', "/");
    let mut out: Vec<&str> = Vec::new();
    for (index, part) in base.split('/').chain(relative.split('/')).enumerate() {
        match part {
            "" if index > 0 => {}
            "." => {}
            ".." if out.len() > 1 => {
                out.pop();
            }
            ".." => {}
            part => out.push(part),
        }
    }
    out.join("/")
}

fn absolute(path: &str) -> bool {
    path.starts_with('/')
        || path.starts_with("\\\\")
        || path.get(1..3).is_some_and(|rest| {
            rest.starts_with(':') && (rest.ends_with('/') || rest.ends_with('\\'))
        })
}

/// A word as a path to report, or `None` when it is not certainly one.
fn resolve(word: &str, cwd: &str) -> Option<String> {
    let text = word.trim();
    let lower = text.to_ascii_lowercase();
    if text.is_empty()
        || text.starts_with(['-', '~'])
        || text.contains(['$', '`', '*', '?', '{', '}', '<', '>', '|', ';'])
        || text.contains("://")
        || text.ends_with(['/', '\\'])
        || matches!(
            lower.as_str(),
            "." | ".." | "/dev/null" | "/dev/stdout" | "/dev/stderr" | "/dev/tty" | "nul"
        )
        || text.chars().all(|ch| ch.is_ascii_digit())
    {
        return None;
    }
    // Git Bash's /e/x is E:/x on Windows.
    if cwd.get(1..2) == Some(":") {
        let mut chars = text.chars();
        if let (Some('/'), Some(drive), rest) = (chars.next(), chars.next(), chars.as_str()) {
            if drive.is_ascii_alphabetic() && (rest.is_empty() || rest.starts_with('/')) {
                let rest = if rest.is_empty() { "/" } else { rest };
                return Some(format!("{}:{rest}", drive.to_ascii_uppercase()));
            }
        }
    }
    if absolute(text) {
        Some(text.replace('\\', "/"))
    } else if cwd.is_empty() {
        Some(text.replace('\\', "/").trim_start_matches("./").to_string())
    } else {
        Some(join_path(cwd, text))
    }
}

fn base_name(word: &str) -> String {
    let name = word
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(word)
        .to_lowercase();
    name.strip_suffix(".exe").unwrap_or(&name).to_string()
}

/// The files each word list of one command names, with the folder a `cd` moved to.
fn read_command(
    words: &[Token],
    powershell: bool,
    cwd: &str,
    out: &mut Vec<(String, TouchKind)>,
) -> Option<String> {
    let mut found: Vec<(String, TouchKind)> = Vec::new();
    let mut args: Vec<&str> = Vec::new();
    let mut index = 0;
    while let Some(token) = words.get(index) {
        index += 1;
        if !token.op {
            args.push(&token.text);
            continue;
        }
        let Some(target) = words.get(index).filter(|target| !target.op) else {
            continue;
        };
        index += 1;
        if token.text.ends_with('&') || token.text == "<<" {
            continue;
        }
        if token.text.contains('<') {
            found.push((target.text.clone(), TouchKind::Read));
        } else if token.text.starts_with(['>', '1']) {
            found.push((target.text.clone(), TouchKind::Edit));
        }
    }
    let start = args
        .iter()
        .position(|arg| {
            let assignment = !powershell
                && arg.split_once('=').is_some_and(|(name, _)| {
                    !name.is_empty()
                        && name
                            .chars()
                            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
                });
            !(assignment || PREFIXES.contains(&arg.to_lowercase().as_str()))
        })
        .unwrap_or(args.len());
    let name = args
        .get(start)
        .map(|arg| base_name(arg))
        .unwrap_or_default();
    let rest = args.get(start + 1..).unwrap_or_default();
    if powershell {
        powershell_command(&name, rest, &mut found);
    } else {
        bash_command(&name, rest, &mut found);
    }
    for (word, kind) in found {
        if let Some(path) = resolve(&word, cwd) {
            out.push((path, kind));
        }
    }
    let moves = if powershell {
        PS_CD.contains(&name.as_str())
    } else {
        name == "cd" || name == "pushd"
    };
    moves
        .then(|| {
            rest.iter()
                .find(|word| !powershell || !word.starts_with('-'))
        })
        .flatten()
        .and_then(|word| resolve(word, cwd))
}

fn bash_command(name: &str, rest: &[&str], found: &mut Vec<(String, TouchKind)>) {
    let mut add = |word: &str, kind| found.push((word.to_string(), kind));
    let plain = |skip: &[&str]| {
        let mut files = Vec::new();
        let mut index = 0;
        while let Some(word) = rest.get(index) {
            if skip.contains(word) {
                index += 1;
            } else if !word.starts_with('-') && !word.starts_with('+') {
                files.push(*word);
            }
            index += 1;
        }
        files
    };
    if BASH_READ.contains(&name) {
        for word in plain(BASH_VALUE_FLAGS) {
            add(word, TouchKind::Read);
        }
    } else if name == "sed" {
        let in_place = rest.iter().any(|word| {
            *word == "--in-place"
                || word.starts_with('-') && !word.starts_with("--") && word.contains('i')
        });
        let scripted = rest
            .iter()
            .any(|word| matches!(*word, "-e" | "-f" | "--expression" | "--file"));
        let kind = if in_place {
            TouchKind::Edit
        } else {
            TouchKind::Read
        };
        for word in plain(&["-e", "-f", "--expression", "--file"])
            .into_iter()
            .skip(usize::from(!scripted))
        {
            add(word, kind);
        }
    } else if name == "awk" || name == "gawk" {
        let from_file = rest.contains(&"-f");
        for word in plain(&["-f", "-v", "-F"])
            .into_iter()
            .skip(usize::from(!from_file))
        {
            add(word, TouchKind::Read);
        }
    } else if name == "tee" {
        for word in plain(&[]) {
            add(word, TouchKind::Edit);
        }
    }
}

fn powershell_command(name: &str, rest: &[&str], found: &mut Vec<(String, TouchKind)>) {
    let kind = if PS_READ.contains(&name) {
        TouchKind::Read
    } else if PS_WRITE.contains(&name) {
        TouchKind::Edit
    } else if PS_CREATE.contains(&name) {
        TouchKind::Create
    } else {
        return;
    };
    // PowerShell writes lists as `a, b`.
    let mut words: Vec<String> = Vec::new();
    for word in rest {
        match words.last_mut() {
            Some(last) if last.ends_with(',') || word.starts_with(',') => last.push_str(word),
            _ => words.push((*word).to_string()),
        }
    }
    if kind == TouchKind::Create
        && words
            .iter()
            .position(|word| {
                word.eq_ignore_ascii_case("-itemtype") || word.eq_ignore_ascii_case("-type")
            })
            .and_then(|index| words.get(index + 1))
            .is_some_and(|value| !value.eq_ignore_ascii_case("file"))
    {
        return;
    }
    let mut paths = Vec::new();
    let mut positional = None;
    let mut index = 0;
    while let Some(word) = words.get(index) {
        let lower = word.to_lowercase();
        if PS_PATH_PARAMS.contains(&lower.as_str()) {
            paths.extend(words.get(index + 1));
            index += 1;
        } else if lower.starts_with('-') && lower.len() > 1 {
            if !PS_SWITCHES.contains(&lower.as_str()) {
                index += 1;
            }
        } else if positional.is_none() {
            positional = Some(word);
        }
        index += 1;
    }
    if paths.is_empty() {
        paths.extend(positional);
    }
    for path in paths {
        for one in path.split(',') {
            found.push((one.to_string(), kind));
        }
    }
}

/// The files a command line reads and writes, resolved against the folder it ran in.
pub(crate) fn shell_touches(
    command: &str,
    powershell: bool,
    cwd: &str,
) -> Vec<(String, TouchKind)> {
    let mut folder = cwd.replace('\\', "/");
    let mut out = Vec::new();
    for words in commands(command, powershell) {
        if let Some(moved) = read_command(&words, powershell, &folder, &mut out) {
            folder = moved;
        }
    }
    let mut unique: Vec<(String, TouchKind)> = Vec::new();
    for touch in out {
        if !unique.contains(&touch) {
            unique.push(touch);
        }
    }
    unique
}
