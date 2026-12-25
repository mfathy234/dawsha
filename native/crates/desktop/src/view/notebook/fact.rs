//! One fact, open: its words, where it came from, what it depends on, and what the person can do with it.

use super::page::when;
use crate::app::knowledge::KnowledgeMsg;
use crate::app::Msg;
use crate::knowledge_work::{Row, View};
use crate::ui::tokens::{SP1, SP2, SP3, SP4, SP_H};
use crate::ui::{self, Ink, Kind, Look, Role, Severity, Size};
use dawsha_knowledge::{Entry, Fact, Kind as FactKind, Source, State};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Column, Row as Line, Space};
use iced::{Element, Length, Padding};

const LABEL: f32 = 112.0;
/// History lines shown.
const HISTORY: usize = 6;

fn know(message: KnowledgeMsg) -> Msg {
    Msg::Knowledge(message)
}

pub(super) fn kind_word(kind: FactKind) -> &'static str {
    match kind {
        FactKind::Rule => "Rule",
        FactKind::Decision => "Decision",
        FactKind::Gotcha => "Trap",
        FactKind::Howto => "How to",
    }
}

/// Who a fact is from, to start a sentence.
pub(super) fn who(source: &Source) -> &'static str {
    match source.agent.as_str() {
        "you" => "You",
        "claude" => "Claude",
        "codex" => "Codex",
        "agy" => "Antigravity",
        _ => "An agent",
    }
}

/// Who a fact is from, inside a sentence.
pub(super) fn from_short(source: &Source) -> &'static str {
    match source.agent.as_str() {
        "you" => "you",
        _ => who(source),
    }
}

/// "2 minutes ago" for today, else "yesterday", the weekday or the date.
pub(super) fn ago(at: i64) -> String {
    let day = when(at);
    let minutes = (crate::services::now_millis() - at).max(0) / 60_000;
    match (day.as_str(), minutes) {
        ("Today", 0) => "just now".into(),
        ("Today", 1) => "1 minute ago".into(),
        ("Today", 2..=59) => format!("{minutes} minutes ago"),
        ("Today", 60..=119) => "1 hour ago".into(),
        ("Today", _) => format!("{} hours ago", minutes / 60),
        ("Yesterday", _) => "yesterday".into(),
        _ => day,
    }
}

/// The same words where they start a line.
fn ago_first(at: i64) -> String {
    let words = ago(at);
    let mut letters = words.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => words,
    }
}

fn from_long(fact: &Fact) -> String {
    let source = &fact.source;
    let day = ago(fact.created_at);
    if source.agent == "you" || source.title.is_empty() {
        return format!("{}, {day}", who(source));
    }
    format!(
        "{}, in the session “{}”, {day}",
        who(source),
        ui::isolate(&ui::fit_text(&source.title, 50))
    )
}

fn used(fact: &Fact) -> String {
    match fact.found {
        0 => "Not yet".into(),
        1 => format!("Found once, {}", ago(fact.found_at)),
        count => format!("Found {count} times, last {}", ago(fact.found_at)),
    }
}

fn checked(fact: &Fact) -> String {
    match fact.confirmed_at {
        0 => "Not yet".into(),
        at => ago_first(at),
    }
}

/// One line of the history: what was done, by whom, and when.
fn history_line(entry: &Entry) -> String {
    let what = match entry.what.as_str() {
        "Pinned" => "Marked for the start",
        "Unpinned" => "Mark for the start taken away",
        "Removed" => "Deleted",
        other => other,
    };
    let who = match entry.who.as_str() {
        "you" | "the person" => "you",
        "claude" => "Claude",
        "codex" => "Codex",
        "agy" => "Antigravity",
        other => other,
    };
    format!("{what} by {who}, {}", ago(entry.at))
}

fn pair<'a>(look: &Look, label: &'static str, value: Element<'a, Msg>) -> Line<'a, Msg> {
    row![
        container(ui::line(look, Role::Body, Ink::Text3, label)).width(LABEL),
        container(value).width(Length::Fill),
    ]
    .spacing(SP3)
}

fn words<'a>(look: &Look, text: String) -> Element<'a, Msg> {
    ui::tc(look, Role::Body, Ink::Text, text)
        .width(Length::Fill)
        .into()
}

fn files<'a>(look: &Look, row: &Row) -> Element<'a, Msg> {
    if row.fact.files.is_empty() {
        return ui::line(look, Role::Body, Ink::Text3, "None").into();
    }
    row.fact
        .files
        .iter()
        .fold(Column::new().spacing(SP_H), |list, file| {
            let mut line = row![ui::tc(look, Role::Mono, Ink::Text, ui::ltr(&file.path))]
                .spacing(SP2)
                .align_y(Vertical::Center);
            if row.changed.contains(&file.path) {
                line = line.push(ui::line(
                    look,
                    Role::Secondary,
                    Ink::Text3,
                    "changed since it was checked",
                ));
            }
            list.push(line.wrap())
        })
        .into()
}

fn history<'a>(look: &Look, entries: &[Entry], fact: i64, act: bool) -> Column<'a, Msg> {
    let mine = entries.iter().filter(|entry| entry.fact == fact);
    mine.take(HISTORY)
        .enumerate()
        .fold(Column::new().spacing(SP_H), |list, (at, entry)| {
            let said = history_line(entry);
            let mut line = row![ui::line(look, Role::Secondary, Ink::Text3, said)]
                .spacing(SP2)
                .align_y(Vertical::Center);
            if at == 0 && act {
                line = line.push(
                    ui::btn(look, Kind::Ghost, "Undo")
                        .size(Size::Sm)
                        .on_press(know(KnowledgeMsg::Undo(entry.id))),
                );
            }
            list.push(line)
        })
}

fn head<'a>(look: &Look, row: &Row) -> Column<'a, Msg> {
    let fact = &row.fact;
    let state = match fact.state {
        State::Waiting => " · suggested",
        State::Removed => " · deleted",
        _ => "",
    };
    let mut head = column![
        ui::line(
            look,
            Role::Secondary,
            Ink::Text3,
            format!("{}{state}", kind_word(fact.kind))
        ),
        ui::tc(look, Role::PageTitle, Ink::Text, ui::isolate(&fact.title)).width(Length::Fill),
    ]
    .spacing(SP1);
    if !fact.body.is_empty() {
        head = head.push(container(words(look, fact.body.clone())).padding(Padding::ZERO.top(SP2)));
    }
    head
}

fn details<'a>(look: &Look, view: &View, row: &Row, act: bool) -> Column<'a, Msg> {
    let fact = &row.fact;
    let mut body = head(look, row).spacing(SP1);
    if let Some(doubt) = row.doubt.as_deref().filter(|_| fact.state == State::Kept) {
        let note = match fact.pinned {
            true => format!("{doubt}. Sessions no longer start with this fact."),
            false => format!("{doubt}."),
        };
        body = body.push(
            container(ui::callout(look, Severity::Warning, note, None))
                .padding(Padding::ZERO.top(SP3)),
        );
    }
    let mut pairs = Column::new().spacing(SP2);
    if let Some(old) = &row.replaces {
        let old = format!("“{}”. Keeping this retires it.", ui::isolate(old));
        pairs = pairs.push(pair(look, "Replaces", words(look, old)));
    }
    if !fact.why.is_empty() {
        pairs = pairs.push(pair(look, "Why", words(look, fact.why.clone())));
    }
    pairs = pairs
        .push(pair(look, "From", words(look, from_long(fact))))
        .push(pair(look, "Files", files(look, row)))
        .push(pair(look, "Last checked", words(look, checked(fact))))
        .push(pair(look, "Used", words(look, used(fact))));
    body = body.push(container(pairs).padding(Padding::ZERO.top(SP4)));
    if fact.state == State::Kept && act {
        let id = fact.id;
        body = body.push(
            container(ui::check(
                look,
                "Give it to every session when it starts",
                fact.pinned,
                move |on| know(KnowledgeMsg::Pin(id, on)),
            ))
            .padding(Padding::ZERO.top(SP4)),
        );
    }
    let past = history(look, &view.history, fact.id, act);
    body.push(container(past).padding(Padding::ZERO.top(SP4)))
}

fn buttons<'a>(look: &Look, row: &Row) -> Line<'a, Msg> {
    let fact = &row.fact;
    let id = fact.id;
    let plain = |kind: Kind, label: &'static str, message: KnowledgeMsg| {
        Element::from(ui::btn(look, kind, label).on_press(know(message)))
    };
    let remove = plain(Kind::DangerQuiet, "Delete", KnowledgeMsg::AskRemove(id));
    let fill = || Element::from(Space::new().width(Length::Fill));
    let line: Vec<Element<'a, Msg>> = match (fact.state, row.doubt.is_some()) {
        (State::Waiting, _) => vec![
            plain(Kind::Primary, "Keep", KnowledgeMsg::Keep(id)),
            plain(Kind::Default, "Edit", KnowledgeMsg::EditOpen(id)),
            plain(Kind::Ghost, "Dismiss", KnowledgeMsg::Decline(id)),
        ],
        (State::Removed, _) => vec![plain(Kind::Default, "Restore", KnowledgeMsg::Restore(id))],
        (_, true) => vec![
            plain(Kind::Default, "Still true", KnowledgeMsg::StillTrue(id)),
            plain(Kind::Default, "Replace", KnowledgeMsg::ReplaceOpen(id)),
            fill(),
            remove,
        ],
        _ => vec![
            plain(Kind::Default, "Replace", KnowledgeMsg::ReplaceOpen(id)),
            fill(),
            remove,
        ],
    };
    Line::from_vec(line).spacing(SP2).align_y(Vertical::Center)
}

pub(super) fn waiting_hint(fact: &Fact) -> &'static str {
    match fact.runnable {
        true => "Holds a command or an address. No other session sees it until you keep it.",
        false => {
            "Until you keep it, other sessions can find it when they ask, marked as not checked by you."
        }
    }
}

/// The open fact. `act` is false while Knowledge is off for the project: it can be read, not changed.
pub(super) fn sheet<'a>(look: &Look, view: &'a View, row: &'a Row, act: bool) -> Element<'a, Msg> {
    let body = ui::scroll(look, details(look, view, row, act));
    let mut card = column![container(body).height(Length::Fill)];
    if act {
        let mut foot = Column::new().spacing(SP2);
        if row.fact.state == State::Waiting {
            foot = foot.push(ui::tc(
                look,
                Role::Body,
                Ink::Text3,
                waiting_hint(&row.fact),
            ));
        }
        card = card
            .push(container(ui::rule(look)).padding(Padding::from([14.0, 0.0])))
            .push(foot.push(buttons(look, row)));
    }
    ui::note_sheet(look, card)
}
