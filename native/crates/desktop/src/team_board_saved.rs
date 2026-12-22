//! The Board's tab and filters as they are kept across restarts, under Electron's names. The search is not kept. Pure.

use crate::team_board_ui::{BoardTab, PrShow, TeamBoardState};
use dawsha_devops::model::BoardScope;
use serde_json::{json, Value};

/// What the Board looked like when it was last used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoardFilters {
    tab: BoardTab,
    scope: BoardScope,
    show: PrShow,
    author: String,
    project: String,
    build: String,
    person: String,
    item_type: String,
}

impl Default for BoardFilters {
    fn default() -> Self {
        Self::of(&TeamBoardState::default())
    }
}

impl BoardFilters {
    pub fn of(state: &TeamBoardState) -> Self {
        Self {
            tab: state.tab,
            scope: state.scope,
            show: state.pr_show,
            author: state.pr_author.clone(),
            project: state.project_filter.clone(),
            build: state.pr_build.clone(),
            person: state.item_person.clone(),
            item_type: state.item_type.clone(),
        }
    }

    pub fn apply(&self, state: &mut TeamBoardState) {
        state.tab = self.tab;
        state.scope = self.scope;
        state.pr_show = self.show;
        state.pr_author.clone_from(&self.author);
        state.project_filter.clone_from(&self.project);
        state.pr_build.clone_from(&self.build);
        state.item_person.clone_from(&self.person);
        state.item_type.clone_from(&self.item_type);
    }

    /// Reads the saved value; anything that no longer fits takes its default.
    pub fn from_value(value: &Value) -> Self {
        let base = Self::default();
        let text = |group: &str, key: &str| {
            value
                .get(group)
                .and_then(|group| group.get(key))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        let person = text("item", "person");
        let build = text("pr", "build");
        Self {
            tab: match value.get("tab").and_then(Value::as_str) {
                Some("items") => BoardTab::Items,
                _ => BoardTab::PullRequests,
            },
            scope: match value.get("scope").and_then(Value::as_str) {
                Some("open") => BoardScope::Open,
                _ => BoardScope::Sprint,
            },
            show: match text("pr", "show").as_str() {
                "mine" => PrShow::Mine,
                "review" => PrShow::AskedToReview,
                _ => PrShow::Everything,
            },
            author: text("pr", "author"),
            project: text("pr", "project"),
            build: if ["passed", "failed", "running", "unknown"].contains(&build.as_str()) {
                build
            } else {
                String::new()
            },
            person: if person.is_empty() {
                base.person
            } else {
                person
            },
            item_type: text("item", "type"),
        }
    }

    pub fn to_value(&self) -> Value {
        json!({
            "tab": if self.tab == BoardTab::Items { "items" } else { "prs" },
            "scope": if self.scope == BoardScope::Open { "open" } else { "sprint" },
            "pr": {
                "show": match self.show {
                    PrShow::Everything => "all",
                    PrShow::Mine => "mine",
                    PrShow::AskedToReview => "review",
                },
                "author": self.author,
                "project": self.project,
                "build": self.build,
            },
            "item": { "person": self.person, "type": self.item_type, "project": self.project },
        })
    }
}

/// The entry a typed key or an arrow moves the menu's highlight to, as Electron's select menu does: a letter
/// goes to the next entry that starts with it.
pub fn menu_step(labels: &[&str], current: usize, step: MenuKey) -> Option<usize> {
    let last = labels.len().checked_sub(1)?;
    let current = current.min(last);
    match step {
        MenuKey::First => Some(0),
        MenuKey::Last => Some(last),
        MenuKey::Down => Some(if current == last { 0 } else { current + 1 }),
        MenuKey::Up => Some(current.checked_sub(1).unwrap_or(last)),
        MenuKey::Letter(letter) => {
            let wanted: String = letter.to_lowercase().collect();
            (1..=labels.len())
                .map(|offset| (current + offset) % labels.len())
                .find(|&at| labels[at].to_lowercase().starts_with(&wanted))
        }
    }
}

/// What a key asks of an open filter menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKey {
    First,
    Last,
    Up,
    Down,
    Letter(char),
}
