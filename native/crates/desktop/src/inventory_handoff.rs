//! The first message of a "Continue in a new session" run, built from what the In this chat tab
//! knows. The words are Dawsha 1's.

use dawsha_agents::inventory::ChatInventory;

const COMMANDS_MAX: usize = 5;
const LIST_MAX: usize = 30;

fn section(out: &mut Vec<String>, title: &str, mut lines: Vec<String>) {
    if lines.is_empty() {
        return;
    }
    if lines.len() > LIST_MAX {
        let more = lines.len() - LIST_MAX;
        lines.truncate(LIST_MAX);
        lines.push(format!("- and {more} more"));
    }
    out.push(String::new());
    out.push(format!("{title}:"));
    out.extend(lines);
}

fn inside<'a>(folder: &str, path: &'a str) -> &'a str {
    path.get(..folder.len())
        .filter(|head| head.eq_ignore_ascii_case(folder))
        .and_then(|_| path[folder.len()..].strip_prefix(['\\', '/']))
        .unwrap_or(path)
}

/// The handoff prompt for a session of `agent` that ran in `folder`.
pub fn build(inventory: &ChatInventory, agent: &str, folder: &str) -> String {
    let mut out = vec![
        format!("I am continuing work from an earlier {agent} session in this folder: {folder}"),
        "That session is not available to you, so this is what it did.".to_owned(),
    ];
    let steps = inventory.plan.iter().enumerate().map(|(at, step)| {
        let mark = match step.status.as_str() {
            "completed" => "[x]",
            "in_progress" => "[~]",
            _ => "[ ]",
        };
        format!("{}. {mark} {}", at + 1, step.label)
    });
    section(
        &mut out,
        "To-do list ([x] done, [~] in progress, [ ] not started)",
        steps.collect(),
    );
    let changed = |created: bool| -> Vec<String> {
        inventory
            .files
            .iter()
            .filter(|file| (file.edits > 0 || file.created) && file.created == created)
            .map(|file| format!("- {}", inside(folder, &file.path)))
            .collect()
    };
    section(&mut out, "Files it created", changed(true));
    section(&mut out, "Files it edited", changed(false));
    let connectors = inventory.connectors.iter().map(|entry| {
        let plural = if entry.calls == 1 { "" } else { "s" };
        let failed = match entry.failed {
            0 => String::new(),
            n => format!(", {n} failed"),
        };
        format!("- {} ({} call{plural}{failed})", entry.name, entry.calls)
    });
    section(&mut out, "Connectors it used", connectors.collect());
    let commands = &inventory.commands;
    let mut recent: Vec<String> = commands
        .recent
        .iter()
        .take(COMMANDS_MAX)
        .rev()
        .map(|run| {
            let words = if run.description.is_empty() {
                &run.text
            } else {
                &run.description
            };
            let failed = if run.failed { " (failed)" } else { "" };
            format!("- {words}{failed}")
        })
        .collect();
    if commands.count > recent.len() {
        let failed = match commands.failed {
            0 => String::new(),
            n => format!(", {n} failed"),
        };
        recent.push(format!("- {} in all{failed}", commands.count));
    }
    section(&mut out, "Latest commands it ran", recent);
    let skills = inventory
        .skills
        .iter()
        .map(|skill| format!("- {}", skill.name));
    section(&mut out, "Skills it used", skills.collect());
    let pages = inventory
        .artifacts
        .iter()
        .filter(|page| !page.deleted)
        .map(|page| {
            let name = [&page.title, &page.file]
                .into_iter()
                .find(|text| !text.is_empty())
                .map_or("Artifact", String::as_str);
            format!("- {name} {}", page.url).trim_end().to_owned()
        });
    section(&mut out, "Pages it published", pages.collect());
    let pulls = inventory.pulls.iter().map(|pull| {
        let name = if pull.title.is_empty() {
            &pull.url
        } else {
            &pull.title
        };
        format!("- {name} ({}) {}", pull.state, pull.url)
    });
    section(&mut out, "Pull requests it worked on", pulls.collect());
    out.push(String::new());
    let unfinished = inventory.plan.iter().any(|step| step.status != "completed");
    out.push(if unfinished {
        "Look at the current state of these files first, then carry on with the first step that is not done.".to_owned()
    } else {
        "Look at the current state of these files first, then ask me what to do next.".to_owned()
    });
    out.join("\n")
}
