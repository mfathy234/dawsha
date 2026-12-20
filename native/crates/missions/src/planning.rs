//! Plan analysis: screens the document, matches tasks to repository files and reports what the person must still decide.

use regex::Regex;
use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

use crate::drafts::{list_drafts, named_paths, prose_drafts, shared, Draft};
use crate::import::{read_sections, section_lines, Kind, ReadPlan};
use crate::limits::{js_len, truncate_utf16, DOCUMENT_BYTES, DOCUMENT_CHARS, TEXT_CHARS};
use crate::model::{allowed_path, impacted, MissionTask, Plan};

/// A repository's committed files at the revision a plan is written against.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inventory {
    pub root: String,
    pub head: String,
    pub files: Vec<String>,
}

/// The parts of a plan that decide which tasks must be planned again.
#[derive(Debug, Clone, PartialEq)]
pub struct Scope {
    pub tasks: Vec<MissionTask>,
    pub bases: Option<BTreeMap<String, String>>,
    pub constraints: String,
}

/// What a document analysis produced: draft tasks, open questions, shared constraints and a title.
#[derive(Debug, Clone, PartialEq)]
pub struct Analysis {
    pub tasks: Vec<MissionTask>,
    pub questions: Vec<String>,
    pub constraints: String,
    pub title: String,
}

fn credential_re() -> &'static Regex {
    static CELL: OnceLock<Regex> = OnceLock::new();
    CELL.get_or_init(|| {
        Regex::new(r#"(?i)-----BEGIN [^-\n]*PRIVATE KEY|Bearer\s+\S+|(?:api[_-]?key|password|token|secret)["']?\s*[:=]\s*\S|(?:gh[pousr]_|github_pat_|sk-|AKIA)[A-Za-z0-9_-]{12,}|://[^/\s]+:[^/\s]+@"#)
            .expect("static pattern compiles")
    })
}

fn has_control(text: &str) -> bool {
    text.chars()
        .any(|c| matches!(c, '\0' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
}

/// Rejects binary text, hidden direction marks and likely credentials, at any length. Returns the trimmed text.
pub fn screen_text(text: &str) -> Result<String, String> {
    if text.trim().is_empty() || has_control(text) {
        return Err("Use plain text without control characters.".into());
    }
    if credential_re().is_match(text) {
        return Err("Remove possible credentials before planning.".into());
    }
    Ok(text.trim().to_string())
}

/// Checks the size and encoding limits of a whole plan document, then screens it.
pub fn source_text(text: &str) -> Result<String, String> {
    if js_len(text) > DOCUMENT_CHARS || text.len() > DOCUMENT_BYTES {
        return Err(format!(
            "Use plain text with 1 to {} characters and at most {} UTF-8 bytes.",
            group_thousands(DOCUMENT_CHARS),
            group_thousands(DOCUMENT_BYTES)
        ));
    }
    screen_text(text)
}

fn group_thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Task ids whose planning inputs differ between two scopes, in the order the tasks appear.
pub fn plan_impact(before: &Scope, after: &Scope) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for id in changed(before, after)
        .into_iter()
        .chain(changed(after, before))
    {
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

fn changed(scope: &Scope, baseline: &Scope) -> Vec<String> {
    let original: BTreeMap<&str, String> = baseline
        .tasks
        .iter()
        .map(|t| (t.id.as_str(), serde_json::to_string(t).unwrap_or_default()))
        .collect();
    let base_of = |s: &Scope, repo: &str| s.bases.as_ref().and_then(|b| b.get(repo)).cloned();
    let edited: Vec<String> = scope
        .tasks
        .iter()
        .filter(|t| {
            scope.constraints != baseline.constraints
                || base_of(scope, &t.repo) != base_of(baseline, &t.repo)
                || original.get(t.id.as_str()).map(String::as_str)
                    != Some(serde_json::to_string(t).unwrap_or_default().as_str())
        })
        .map(|t| t.id.clone())
        .collect();
    impacted(&scope.tasks, &edited)
}

fn stem(path: &str) -> String {
    let base = path.rsplit('/').next().unwrap_or("");
    base.split('.').next().unwrap_or("").to_lowercase()
}

/// Matches of a file to a repository: the repository's index and the path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileMatch {
    pub path: String,
    pub repo: usize,
}

/// Lookup tables over every repository's files: by path and by name stem for implementation files, and test files grouped by stem.
pub struct FileIndex {
    pub index: HashMap<String, Vec<FileMatch>>,
    pub tests: Vec<HashMap<String, Vec<String>>>,
}

fn is_test_file(path: &str) -> bool {
    let lower = path.to_lowercase();
    lower.contains(".test.") || lower.contains(".spec.")
}

/// Builds the lookup tables. Paths the mission may not own are left out.
pub fn index_files(repos: &[Inventory]) -> FileIndex {
    let mut index: HashMap<String, Vec<FileMatch>> = HashMap::new();
    let mut tests = Vec::new();
    for (repo_index, repo) in repos.iter().enumerate() {
        let mut suite: HashMap<String, Vec<String>> = HashMap::new();
        for path in repo.files.iter().filter(|p| allowed_path(p)) {
            let key = stem(path);
            let found = FileMatch {
                path: path.clone(),
                repo: repo_index,
            };
            index
                .entry(format!("path:{}", path.to_lowercase()))
                .or_default()
                .push(found.clone());
            if is_test_file(path) {
                suite.entry(key).or_default().push(path.clone());
            } else if js_len(&key) > 2 {
                index.entry(format!("stem:{key}")).or_default().push(found);
            }
        }
        tests.push(suite);
    }
    FileIndex { index, tests }
}

/// Words a draft mentions, in first-seen order, lowercased, with one trailing dot dropped.
fn words_of(named: &[String], own: &str) -> Vec<String> {
    let mut joined = named.join(" ");
    joined.push(' ');
    joined.push_str(own);
    let lower = joined.to_lowercase();
    let mut words: Vec<String> = Vec::new();
    for token in lower
        .split(|c: char| !(c.is_ascii_alphanumeric() || "_@./+-".contains(c)))
        .filter(|t| !t.is_empty())
    {
        let word = token.strip_suffix('.').unwrap_or(token).to_string();
        if !words.contains(&word) {
            words.push(word);
        }
    }
    words
}

fn find(index: &FileIndex, words: &[String], prefix: &str) -> Vec<FileMatch> {
    words
        .iter()
        .flat_map(|word| {
            index
                .index
                .get(&format!("{prefix}{word}"))
                .cloned()
                .unwrap_or_default()
        })
        .collect()
}

fn unique(values: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for value in values {
        if !out.contains(&value) {
            out.push(value);
        }
    }
    out
}

fn collapse_whitespace(text: &str) -> String {
    let mut out = String::new();
    let mut in_space = false;
    for c in text.chars() {
        if c.is_whitespace() {
            if !in_space {
                out.push(' ');
            }
            in_space = true;
        } else {
            out.push(c);
            in_space = false;
        }
    }
    out
}

fn milestone_of(read: &ReadPlan, section: usize) -> String {
    let sections = &read.sections;
    let found = sections[section]
        .trail
        .iter()
        .rev()
        .find(|&&i| sections[i].kind == Kind::Work)
        .map(|&i| sections[i].heading.clone())
        .unwrap_or_default();
    if found.is_empty() {
        "Implementation".into()
    } else {
        found
    }
}

/// Everything a single draft needs to become a task: its id, owned paths, criteria and dependencies.
struct Ctx<'a> {
    read: &'a ReadPlan,
    drafts: &'a [Draft],
    repos: &'a [Inventory],
    files: &'a FileIndex,
}

fn repo_for(matches: &[FileMatch], named: &[String], repos: usize) -> Option<usize> {
    let mut found: Vec<usize> = Vec::new();
    for m in matches {
        if !found.contains(&m.repo) {
            found.push(m.repo);
        }
    }
    if found.len() == 1 {
        Some(matches[0].repo)
    } else if !named.is_empty() && repos == 1 {
        Some(0)
    } else {
        None
    }
}

fn paths_for(named: &[String], repo: Option<usize>, matches: &[FileMatch]) -> Vec<String> {
    if !named.is_empty() {
        named.to_vec()
    } else if repo.is_some() && matches.len() <= 10 {
        matches.iter().map(|m| m.path.clone()).collect()
    } else {
        vec![]
    }
}

fn checks_for(ctx: &Ctx, draft: &Draft, repo: Option<usize>, paths: &[String]) -> Vec<String> {
    let written: Vec<String> = draft
        .tests
        .iter()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .chain(shared(ctx.read, draft, ctx.drafts, Kind::Tests))
        .collect();
    let suites: Vec<String> = match repo {
        Some(r) if written.is_empty() => paths
            .iter()
            .flat_map(|p| {
                ctx.files.tests[r]
                    .get(&stem(p))
                    .cloned()
                    .unwrap_or_default()
            })
            .collect(),
        _ => vec![],
    };
    let own_head = draft.own.split("\n\n").next().unwrap_or("");
    let fallback = format!(
        "Reviewer confirms: {}",
        truncate_utf16(&collapse_whitespace(own_head), TEXT_CHARS - 100)
    );
    let source = if !written.is_empty() {
        written
    } else if !suites.is_empty() {
        suites
    } else {
        vec![fallback]
    };
    unique(source).into_iter().take(50).collect()
}

fn needs_for(tasks: &[MissionTask], milestone: &str) -> Vec<String> {
    match tasks.last() {
        None => vec![],
        Some(prev) if prev.milestone == milestone => prev.needs.clone(),
        Some(prev) => tasks
            .iter()
            .filter(|t| t.milestone == prev.milestone)
            .map(|t| t.id.clone())
            .collect(),
    }
}

fn build_task(
    ctx: &Ctx,
    draft: &Draft,
    tasks: &[MissionTask],
    questions: &mut Vec<String>,
) -> MissionTask {
    let id = format!("t{}", tasks.len() + 1);
    let milestone = milestone_of(ctx.read, draft.section);
    let named = named_paths(
        &[
            draft.paths.clone(),
            shared(ctx.read, draft, ctx.drafts, Kind::Paths),
        ]
        .concat(),
        questions,
    );
    let words = words_of(&named, &draft.own);
    let direct = find(ctx.files, &words, "path:");
    let matches = if !direct.is_empty() || !named.is_empty() {
        direct
    } else {
        find(ctx.files, &words, "stem:")
    };
    let repo = repo_for(&matches, &named, ctx.repos.len());
    let paths = paths_for(&named, repo, &matches);
    if paths.is_empty() {
        questions.push(format!("Which repository and paths should {id} own?"));
    }
    let tests = checks_for(ctx, draft, repo, &paths);
    let needs = needs_for(tasks, &milestone);
    MissionTask {
        id,
        title: draft.text.clone(),
        milestone,
        repo: repo.map(|r| ctx.repos[r].root.clone()).unwrap_or_default(),
        minutes: 15
            + i64::try_from(paths.len())
                .unwrap_or(i64::MAX)
                .saturating_mul(15),
        paths,
        needs,
        tests,
        quota: 5,
        verify_command: None,
    }
}

fn first_line(text: &str) -> &str {
    text.split('\n').next().unwrap_or("")
}

fn constraints_of(read: &ReadPlan, context: Vec<String>) -> String {
    let mut lines = context;
    for section in read.sections.iter().filter(|s| s.kind == Kind::Constraints) {
        let items = section_lines(section);
        if !items.is_empty() {
            lines.push(format!("{}: {}", section.heading, items.join("; ")));
        }
    }
    lines.join("\n")
}

/// Turns a plan document into draft tasks against the repositories' files, with the questions the person must answer.
pub fn analyze(source: &str, repos: &[Inventory]) -> Result<Analysis, String> {
    let read = read_sections(&source_text(source)?);
    let mut questions = read.questions.clone();
    if repos.is_empty() || repos.len() > 10 {
        return Err("Choose one to ten repositories.".into());
    }
    let mut context: Vec<String> = Vec::new();
    let has_list = read
        .sections
        .iter()
        .any(|s| s.kind == Kind::Work && !s.items.is_empty());
    let drafts = if has_list {
        list_drafts(&read, &mut questions, &mut context)
    } else {
        prose_drafts(&read, &mut context)
    };
    if drafts.is_empty() {
        return Err("Add a goal or unfinished tasks.".into());
    }
    if drafts.len() > 250 || drafts.iter().any(|d| js_len(&d.text) > TEXT_CHARS) {
        return Err("Split this plan into smaller tasks.".into());
    }
    let files = index_files(repos);
    let ctx = Ctx {
        read: &read,
        drafts: &drafts,
        repos,
        files: &files,
    };
    let mut tasks: Vec<MissionTask> = Vec::new();
    for draft in &drafts {
        let task = build_task(&ctx, draft, &tasks, &mut questions);
        tasks.push(task);
    }
    let limits = constraints_of(&read, context);
    let title = read
        .sections
        .iter()
        .find(|s| !s.heading.is_empty() && s.level < 7 && s.kind == Kind::Work)
        .map(|s| s.heading.clone())
        .unwrap_or_else(|| first_line(&tasks[0].title).to_string());
    Ok(Analysis {
        constraints: limits,
        title: truncate_utf16(&title, 200).to_string(),
        tasks,
        questions,
    })
}

/// The plan's settings as a scope, for comparing two versions of a plan.
pub fn scope_of(plan: &Plan) -> Scope {
    Scope {
        tasks: plan.tasks.clone(),
        bases: plan.bases.clone(),
        constraints: plan.constraints.clone(),
    }
}
