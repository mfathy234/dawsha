//! How the run configurations are listed, the same in the run bar's menu and the Run panel: the saved
//! ones first, then each project with what it offers.

use dawsha_debug::model::{ConfigKind, RunConfig};

/// One configuration under its project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunItem {
    /// The configuration's id.
    pub id: String,
    /// What tells it apart from the others of its project: the profile, script or program.
    pub label: String,
    /// The port it listens on, when known.
    pub hint: Option<String>,
}

/// One project's configurations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunGroup {
    /// The project's name, with its folder when two projects share the name.
    pub heading: String,
    /// Its configurations.
    pub items: Vec<RunItem>,
}

const SAVED: &str = "Saved configurations";

/// The group a configuration belongs to: what keeps it apart, and the words above it.
fn owner(config: &RunConfig) -> (&str, &str) {
    if config.custom {
        return ("", SAVED);
    }
    match config.kind {
        ConfigKind::Docker => (&config.source, "Docker Compose"),
        ConfigKind::Python if !config.source.ends_with("launch.json") => ("python", "Python"),
        _ if config.source.ends_with("launch.json") => (&config.source, "launch.json"),
        _ => (&config.source, &config.app),
    }
}

fn label(config: &RunConfig) -> String {
    if config.custom || config.source.ends_with("launch.json") {
        return config.name.clone();
    }
    let rest = config
        .name
        .strip_prefix(&config.app)
        .map(|rest| rest.trim_start_matches([':', ' ']))
        .map(|rest| {
            rest.strip_prefix('(')
                .and_then(|rest| rest.strip_suffix(')'))
                .unwrap_or(rest)
        });
    match (config.kind, rest) {
        (ConfigKind::Docker, _) => config.app.clone(),
        (ConfigKind::Python, _) => config.source.clone(),
        (ConfigKind::Net, Some("")) => "No launch profile".to_string(),
        (_, Some(rest)) if !rest.is_empty() => rest.to_string(),
        _ => config.name.clone(),
    }
}

fn port(url: &str) -> Option<String> {
    let host = url.split("//").nth(1)?.split('/').next()?;
    let port = host.rsplit_once(':')?.1;
    (!port.is_empty() && port.bytes().all(|b| b.is_ascii_digit())).then(|| format!(":{port}"))
}

fn folder(source: &str) -> &str {
    source.rsplit_once('/').map_or("", |(folder, _)| folder)
}

/// The configurations matching every word of `query` (in the name, project or file), grouped.
pub fn groups(configs: &[RunConfig], query: &str) -> Vec<RunGroup> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let mut groups: Vec<(&str, &str, Vec<RunItem>)> = Vec::new();
    for config in configs {
        let text = format!("{} {} {}", config.name, config.app, config.source).to_lowercase();
        if !words.iter().all(|word| text.contains(word.as_str())) {
            continue;
        }
        let (key, heading) = owner(config);
        let item = RunItem {
            id: config.id.clone(),
            label: label(config),
            hint: config.url.as_deref().and_then(port),
        };
        match groups.iter_mut().find(|group| group.0 == key) {
            Some(group) => group.2.push(item),
            None => groups.push((key, heading, vec![item])),
        }
    }
    groups.sort_by_key(|group| !group.0.is_empty());
    let headings: Vec<&str> = groups.iter().map(|group| group.1).collect();
    groups
        .into_iter()
        .map(|(key, heading, items)| {
            let shared = headings.iter().filter(|other| **other == heading).count() > 1;
            let place = folder(key);
            RunGroup {
                heading: if shared && !place.is_empty() {
                    format!("{heading} · {place}")
                } else {
                    heading.to_string()
                },
                items,
            }
        })
        .collect()
}
