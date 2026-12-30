//! The To-do card.

use super::{card, empty};
use crate::agent_settings::FeatureId;
use crate::app::{App, Msg, SettingsSection};
use crate::panel::{ChatCard, InChatMsg, RowAction};
use crate::todo_truth::Mark;
use crate::ui::{self, icons, paper::Stuff, Ink, Look, Role};
use iced::widget::{container, row, Column};
use iced::{Element, Length, Padding};

pub(super) fn todo_card(app: &App, look: &Look) -> Element<'static, Msg> {
    let state = &app.panel.session;
    let plan = &state.inventory.plan;
    let done = plan
        .iter()
        .filter(|step| step.status == "completed")
        .count();
    let mut content = Column::new().spacing(ui::tokens::SP1);
    let count = if plan.is_empty() {
        content = match app.chat.todo.as_ref() {
            Some(todo) => content.push(
                ui::list_row(look, todo.current.clone())
                    .meta(format!("{} of {}", todo.done, todo.total)),
            ),
            None => nothing(app, look, content),
        };
        String::new()
    } else {
        let part = u16::try_from(done).unwrap_or(u16::MAX);
        let whole = u16::try_from(plan.len()).unwrap_or(u16::MAX);
        content = content.push(
            container(ui::bar(
                look,
                Some(f32::from(part) / f32::from(whole.max(1))),
                ui::BarSize::Sm,
                ui::Level::Normal,
                false,
            ))
            .padding([ui::tokens::SP1, ui::tokens::SP3]),
        );
        let folded = crate::panel::folded_steps(plan.iter().map(|step| step.status.as_str()));
        if folded > 0 {
            content = content.push(finished(look, folded, state.ui.done_steps));
        }
        let shown = plan
            .iter()
            .filter(|step| folded == 0 || state.ui.done_steps || step.status != "completed");
        let at = app
            .panes
            .get(app.focused)
            .map(crate::app::sidebar::pane_state);
        let mut notes: Vec<Element<'static, Msg>> = Vec::new();
        let mut listed = false;
        for step in shown {
            let held = crate::todo_truth::mark(&step.status, at);
            let running = held == Mark::Turning;
            let (mark, ink) = match held {
                Mark::Done if look.sharp() => (ui::paper::tick(look, true), Ink::Text3),
                Mark::Open if look.sharp() => (ui::paper::tick(look, false), Ink::Text),
                Mark::Done => (
                    ui::icon_ink(look, icons::CIRCLE_CHECK, ui::tokens::ICON_MD, Ink::Accent),
                    Ink::Text3,
                ),
                Mark::Turning => (ui::spinner::spinner(look), Ink::Text),
                Mark::Paused => (
                    ui::icon_ink(look, icons::CIRCLE_HALF, ui::tokens::ICON_MD, Ink::Text2),
                    Ink::Text,
                ),
                Mark::Open => (
                    ui::icon_ink(look, icons::CIRCLE, ui::tokens::ICON_MD, Ink::Text3),
                    Ink::Text,
                ),
            };
            let label = step
                .active
                .clone()
                .filter(|_| running)
                .unwrap_or_else(|| step.label.clone());
            let done = held == Mark::Done;
            let words: Element<'static, Msg> = match look.stuff {
                Some(Stuff::Slate) if done => ui::paper::struck(look, Role::Body, ink, label),
                // Quieter words would be too faint on a coloured note.
                Some(Stuff::Cork) if done => ui::tc(look, Role::Body, Ink::Text2, label)
                    .width(Length::Fill)
                    .into(),
                _ => {
                    let slanted = ui::fonts::slanted().filter(|_| done && label.is_ascii());
                    let words = ui::tc(look, Role::Body, ink, label).width(Length::Fill);
                    match slanted {
                        Some(font) => words.font(font).into(),
                        None => words.into(),
                    }
                }
            };
            let line =
                row![container(mark).padding(Padding::ZERO.top(2)), words].spacing(ui::tokens::SP2);
            let moved = state.ui.moved(&format!("todo:{}", step.label));
            if look.stuff == Some(Stuff::Cork) {
                let note = ui::paper::note(look, notes.len(), line);
                notes.push(ui::live::arrived(look, note, moved));
                continue;
            }
            let line = container(line).padding([ui::tokens::SP1, ui::tokens::SP3]);
            if listed && look.news() {
                content = content.push(ui::paper::dotted(look));
            }
            listed = true;
            content = content.push(ui::live::arrived(look, line, moved));
        }
        if !notes.is_empty() {
            content = content.push(board(notes));
        }
        format!("{done} of {}", plan.len())
    };
    card(look, state, ChatCard::Todo, count, false, content)
}

/// Cork board's tasks: sticky notes, two beside each other.
fn board(notes: Vec<Element<'static, Msg>>) -> Element<'static, Msg> {
    let mut rows = Column::new().spacing(ui::tokens::SP3);
    let mut notes = notes.into_iter();
    while let Some(first) = notes.next() {
        let second = notes
            .next()
            .unwrap_or_else(|| iced::widget::Space::new().width(Length::Fill).into());
        rows = rows.push(row![first, second].spacing(ui::tokens::SP3));
    }
    container(rows)
        .padding([ui::tokens::SP2, ui::tokens::SP3])
        .into()
}

/// The line that shows or folds the finished steps of a long list.
pub(in crate::view) fn finished<'a>(look: &Look, count: usize, open: bool) -> Element<'a, Msg> {
    let words = if open {
        format!("Hide {count} finished")
    } else {
        format!("Show {count} finished")
    };
    ui::btn(look, ui::Kind::Ghost, words)
        .size(ui::Size::Sm)
        .on_press(Msg::InChat(InChatMsg::DoneSteps))
        .into()
}

/// Why there is no list: none written yet, or Claude's tools for it are off.
fn nothing<'a>(app: &App, look: &Look, content: Column<'a, Msg>) -> Column<'a, Msg> {
    let settings = &app.agent_settings;
    let claude = app
        .panes
        .get(app.focused)
        .is_some_and(|pane| pane.kind == crate::pane::Kind::Claude);
    let off = settings.features_file.is_some()
        && settings.features_error.is_none()
        && settings
            .features
            .iter()
            .any(|feature| feature.id == FeatureId::TodoTools && !feature.on);
    if !(claude && off) {
        return content.push(empty(
            look,
            "No to-do list yet. The agent writes one for jobs with a few steps.",
        ));
    }
    let open = RowAction::Settings(SettingsSection::ClaudeFeatures);
    content
        .push(empty(
            look,
            "No to-do list yet. Claude's to-do tools are off, so it won't keep one. Turn them on, then start a new session.",
        ))
        .push(
            container(
                ui::btn(look, ui::Kind::Default, "Open Claude Code features")
                    .size(ui::Size::Sm)
                    .on_press(Msg::InChat(InChatMsg::Do(open))),
            )
            .padding([ui::tokens::SP1, ui::tokens::SP3]),
        )
}
