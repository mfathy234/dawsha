//! Editing highlight rules, and what a matching line does while a session runs.

use super::{change_settings, App, Msg};
use crate::highlights::{
    default_rules, first_match, problem, same_key, Color, Rule, Trigger, RULES_MAX,
};
use dawsha_core::ids::SessionId;
use dawsha_status::rules::RuleState;
use dawsha_system::NotificationText;
use iced::Task;
use serde_json::json;
use std::collections::{BTreeSet, HashMap};

/// What the question on screen is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    Remove(usize),
    Reset,
}

/// The rule being typed, and what the triggers have already seen.
#[derive(Debug, Default)]
pub struct State {
    pub pattern: String,
    pub color: Color,
    pub regex: bool,
    pub trigger: Option<Trigger>,
    pub editing: Option<usize>,
    pub error: Option<&'static str>,
    pub ask: Option<Ask>,
    seen: HashMap<SessionId, BTreeSet<String>>,
    pub(super) needs: BTreeSet<SessionId>,
}

#[derive(Debug, Clone)]
pub enum HighlightMsg {
    Enabled(bool),
    Pattern(String),
    Color(Color),
    Regex(bool),
    Trigger(Option<Trigger>),
    Submit,
    Edit(usize),
    CancelEdit,
    AskRemove(usize),
    AskReset,
    Confirm,
    Cancel,
}

pub(super) fn apply(app: &mut App, message: HighlightMsg) -> Task<Msg> {
    let state = &mut app.highlights;
    match message {
        HighlightMsg::Enabled(on) => change_settings(app, |s| s.highlights.enabled = on),
        HighlightMsg::Pattern(text) => {
            state.pattern = text;
            state.error = None;
        }
        HighlightMsg::Color(color) => state.color = color,
        HighlightMsg::Regex(on) => {
            state.regex = on;
            state.error = None;
        }
        HighlightMsg::Trigger(trigger) => state.trigger = trigger,
        HighlightMsg::Submit => submit(app),
        HighlightMsg::Edit(index) => {
            if let Some(rule) = app.settings.highlights.rules.get(index) {
                state.pattern = rule.pattern.clone();
                state.color = rule.color;
                state.regex = rule.regex;
                state.trigger = rule.trigger;
                state.editing = Some(index);
                state.error = None;
            }
        }
        HighlightMsg::CancelEdit => clear_form(state),
        HighlightMsg::AskRemove(index) => state.ask = Some(Ask::Remove(index)),
        HighlightMsg::AskReset => state.ask = Some(Ask::Reset),
        HighlightMsg::Confirm => match state.ask.take() {
            Some(Ask::Remove(index)) => {
                clear_form(state);
                change_settings(app, |s| {
                    if index < s.highlights.rules.len() {
                        s.highlights.rules.remove(index);
                    }
                });
            }
            Some(Ask::Reset) => {
                clear_form(state);
                change_settings(app, |s| s.highlights.rules = default_rules());
            }
            None => {}
        },
        HighlightMsg::Cancel => state.ask = None,
    }
    Task::none()
}

fn clear_form(state: &mut State) {
    state.pattern.clear();
    state.color = Color::default();
    state.regex = false;
    state.trigger = None;
    state.editing = None;
    state.error = None;
}

fn submit(app: &mut App) {
    let state = &app.highlights;
    let rule = Rule {
        pattern: state.pattern.trim().to_string(),
        color: state.color,
        regex: state.regex,
        trigger: state.trigger,
    };
    let editing = state.editing;
    let rules = &app.settings.highlights.rules;
    let doubled = rules
        .iter()
        .enumerate()
        .any(|(at, other)| Some(at) != editing && same_key(other) == same_key(&rule));
    let error = problem(&rule.pattern, rule.regex)
        .or_else(|| doubled.then_some("That rule already exists."))
        .or_else(|| (editing.is_none() && rules.len() >= RULES_MAX).then_some("At most 30 rules."));
    if error.is_some() {
        app.highlights.error = error;
        return;
    }
    change_settings(app, |s| match editing {
        Some(at) => {
            if let Some(slot) = s.highlights.rules.get_mut(at) {
                *slot = rule;
            }
        }
        None => s.highlights.rules.push(rule),
    });
    clear_form(&mut app.highlights);
}

/// Runs the triggers of lines that appeared since the last look, and keeps marked sessions waiting.
pub(super) fn scan(app: &mut App) {
    let open: BTreeSet<SessionId> = app.panes.iter().map(|p| p.snapshot.session).collect();
    app.highlights.seen.retain(|id, _| open.contains(id));
    app.highlights.needs.retain(|id| open.contains(id));
    let settings = &app.settings.highlights;
    let watching = settings.enabled && settings.rules.iter().any(|r| r.trigger.is_some());
    if !watching {
        app.highlights.seen.clear();
        app.highlights.needs.clear();
        return;
    }
    let mut notices = Vec::new();
    let watched = app.watched();
    for (index, pane) in app.panes.iter_mut().enumerate() {
        let session = pane.snapshot.session;
        let looking = watched == Some(index);
        let above = usize::from(pane.snapshot.cursor.row);
        let matched: Vec<(String, Trigger)> = pane
            .snapshot
            .lines
            .iter()
            .take(above)
            .filter_map(|line| {
                let trigger = first_match(&settings.rules, line)?.trigger?;
                Some((line.trim().to_string(), trigger))
            })
            .collect();
        let now: BTreeSet<String> = matched.iter().map(|(line, _)| line.clone()).collect();
        let before = app.highlights.seen.insert(session, now);
        if looking {
            app.highlights.needs.remove(&session);
        } else if let Some(before) = before {
            let fresh = |wanted: Trigger| {
                matched
                    .iter()
                    .any(|(line, t)| *t == wanted && !before.contains(line))
            };
            if fresh(Trigger::Needs) {
                app.highlights.needs.insert(session);
            }
            if fresh(Trigger::Notify) {
                notices.push((session, pane.name.clone()));
            }
        }
        if app.highlights.needs.contains(&session) && pane.exit.is_none() {
            pane.activity = Some(RuleState::Blocked);
        }
    }
    if app.settings.notify_needs && !notices.is_empty() {
        deliver(app, notices);
    }
}

/// Says which session matched; the line itself is left out, as it can hold anything.
fn deliver(app: &App, notices: Vec<(SessionId, String)>) {
    let Some(folder) = app.notification_folder.clone() else {
        return;
    };
    let silent = !app.settings.notification_sound;
    std::thread::spawn(move || {
        for (session, name) in notices {
            let title = format!("A highlighted line in {name}");
            let text = NotificationText {
                title: title.clone(),
                body: name,
                attribution: String::new(),
            };
            let saved = crate::notify::append_history(&folder, |id| {
                json!({
                    "id": id,
                    "message": title,
                    "kind": "needs",
                    "source": "highlight",
                    "at": crate::services::now_millis(),
                    "read": false,
                    "target": {"type": "pane", "paneId": session.0.to_string()}
                })
            });
            let shown = crate::notify_toast::show(&text, silent, session.0, None);
            if let Some(error) = saved.err().or(shown.err()) {
                eprintln!("{error}");
            }
        }
    });
}
