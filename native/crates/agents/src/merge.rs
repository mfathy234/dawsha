//! Adds what a helper used to the session's own inventory.

use crate::file_touches::path_key;
use crate::inventory::{merge_pull_state, ArtifactEntry, ChatInventory};
use std::collections::{BTreeMap, HashSet};

const COMMANDS_MAX: usize = 100;
const CALLS_MAX: usize = 20;

/// Folds a helper's lists into `parent`, so one thing both used stays one row.
pub fn merge_helper(parent: &mut ChatInventory, child: ChatInventory) {
    merge_helpers(parent, [child]);
}

/// Adds many helpers at once: what the session already has is looked through once and not again for each.
pub fn merge_helpers(
    parent: &mut ChatInventory,
    children: impl IntoIterator<Item = ChatInventory>,
) {
    let mut files: BTreeMap<String, usize> = parent
        .files
        .iter()
        .enumerate()
        .map(|(at, file)| (path_key(&file.path), at))
        .collect();
    let mut read: HashSet<String> = parent.files_read.iter().cloned().collect();
    for child in children {
        merge_one(parent, child, &mut files, &mut read);
    }
}

fn merge_one(
    parent: &mut ChatInventory,
    child: ChatInventory,
    index: &mut BTreeMap<String, usize>,
    read: &mut HashSet<String>,
) {
    parent.commands.count = parent.commands.count.saturating_add(child.commands.count);
    parent.commands.failed = parent.commands.failed.saturating_add(child.commands.failed);
    parent
        .commands
        .recent
        .extend(child.commands.recent.into_iter().map(|mut command| {
            command.by_helper = true;
            command
        }));
    parent
        .commands
        .recent
        .sort_by_key(|command| std::cmp::Reverse(command.at_ms));
    parent.commands.recent.truncate(COMMANDS_MAX);
    for connector in child.connectors {
        if let Some(current) = parent
            .connectors
            .iter_mut()
            .find(|entry| entry.name == connector.name)
        {
            current.calls = current.calls.saturating_add(connector.calls);
            current.failed = current.failed.saturating_add(connector.failed);
            current.recent.extend(connector.recent);
            current.recent.sort_by_key(|call| call.at_ms);
            let extra = current.recent.len().saturating_sub(CALLS_MAX);
            current.recent.drain(..extra);
        } else {
            parent.connectors.push(connector);
        }
    }
    for skill in child.skills {
        if let Some(current) = parent
            .skills
            .iter_mut()
            .find(|entry| entry.name == skill.name)
        {
            current.uses = current.uses.saturating_add(skill.uses);
        } else {
            parent.skills.push(skill);
        }
    }
    merge_files(parent, child.files, index);
    merge_artifacts(&mut parent.artifacts, child.artifacts);
    for file in child.files_read {
        if read.insert(file.clone()) {
            parent.files_read.push(file);
        }
    }
    parent.command_windows.extend(child.command_windows);
    parent.commits.extend(child.commits);
    parent.pull_commands.extend(child.pull_commands);
    for pull in child.pulls {
        if let Some(current) = parent
            .pulls
            .iter_mut()
            .find(|existing| existing.url.eq_ignore_ascii_case(&pull.url))
        {
            current.state = merge_pull_state(&current.state, &pull.state);
            if current.title.is_empty() {
                current.title = pull.title;
            }
            current.last_at_ms = current.last_at_ms.max(pull.last_at_ms);
        } else {
            parent.pulls.push(pull);
        }
    }
    parent
        .connectors
        .sort_by(|left, right| left.name.cmp(&right.name));
    parent
        .skills
        .sort_by(|left, right| left.name.cmp(&right.name));
}

fn merge_files(
    parent: &mut ChatInventory,
    files: Vec<crate::inventory::FileTouch>,
    index: &mut BTreeMap<String, usize>,
) {
    for mut file in files {
        file.by_helper = true;
        let key = path_key(&file.path);
        if let Some(current) = index.get(&key).and_then(|at| parent.files.get_mut(*at)) {
            current.reads = current.reads.saturating_add(file.reads);
            current.edits = current.edits.saturating_add(file.edits);
            current.created |= file.created;
            current.added = current.added.saturating_add(file.added);
            current.removed = current.removed.saturating_add(file.removed);
            current.last_at_ms = current.last_at_ms.max(file.last_at_ms);
            current.via_shell &= file.via_shell;
        } else {
            index.insert(key, parent.files.len());
            parent.files.push(file);
        }
    }
}

fn merge_artifacts(parent: &mut Vec<ArtifactEntry>, child: Vec<ArtifactEntry>) {
    for page in child {
        let Some(at) = parent.iter().position(|each| each.key == page.key) else {
            parent.push(page);
            continue;
        };
        let current = &mut parent[at];
        let (mut newer, older) = if page.last_at_ms >= current.last_at_ms {
            (page, current.clone())
        } else {
            (current.clone(), page)
        };
        newer.publishes = newer.publishes.saturating_add(older.publishes);
        for (kept, was) in [
            (&mut newer.url, older.url),
            (&mut newer.title, older.title),
            (&mut newer.file, older.file),
        ] {
            if kept.is_empty() {
                *kept = was;
            }
        }
        *current = newer;
    }
    parent.sort_by_key(|page| std::cmp::Reverse(page.last_at_ms));
}
