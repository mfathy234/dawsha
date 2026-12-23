//! The right side of the Resume list: what the selected session was about, and the button that resumes it.

use super::home_marks::agent_mark;
use super::resume::{age_group, kind_of, message_word, start_of_today};
use crate::app::resume_picker::{open_pane, title_of, PickerMsg};
use crate::app::{App, Msg, ResumeEntry};
use crate::ui::{self, Ink, Look, Role};
use dawsha_core::ids::SessionId;
use dawsha_sessions::ResumeSession;
use iced::widget::{column, container, row, Space};
use iced::{Element, Length};

fn when_text(at: i64) -> String {
    let Some(time) = chrono::DateTime::from_timestamp_millis(at) else {
        return String::new();
    };
    let time = time.with_timezone(&chrono::Local);
    match age_group(start_of_today(), at) {
        group @ ("Today" | "Yesterday") => format!("{group} {}", time.format("%H:%M")),
        _ => time.format("%b %-d %Y, %H:%M").to_string(),
    }
}

fn facts(session: &ResumeSession) -> String {
    let worked: i64 = session
        .active_spans
        .iter()
        .flatten()
        .map(|(start, end)| end - start)
        .sum();
    let minutes = worked / 60_000;
    let mut parts = Vec::new();
    if session.message_count > 0 {
        parts.push(message_word(session.message_count));
    }
    if minutes >= 60 {
        parts.push(format!("{} h {} min of work", minutes / 60, minutes % 60));
    } else if minutes > 0 {
        parts.push(format!("{minutes} min of work"));
    }
    parts.push(when_text(session.started_at));
    parts.join(" · ")
}

fn field(
    look: &Look,
    label: &'static str,
    value: Option<&str>,
    chars: usize,
) -> Option<Element<'static, Msg>> {
    let value = value.filter(|v| !v.trim().is_empty())?;
    Some(
        column![
            ui::tc(look, Role::Caption, Ink::Text3, label),
            ui::t(look, Role::Secondary, ui::fit_text(value, chars)),
        ]
        .spacing(ui::tokens::SP1)
        .into(),
    )
}

pub(super) fn preview<'a>(
    app: &'a App,
    look: &Look,
    entry: Option<&'a ResumeEntry>,
) -> Element<'a, Msg> {
    let Some(entry) = entry else {
        return Space::new().into();
    };
    let details = app.resume_ui.details.get(&entry.session.id);
    let kind = kind_of(entry.session.agent);
    let agent = match details.and_then(|d| d.model.clone()) {
        Some(model) => format!("{} · {model}", kind.label()),
        None => kind.label().to_string(),
    };
    let mut body = column![
        row![
            agent_mark(look, kind, app.settings.theme),
            container(ui::t(
                look,
                Role::CardTitle,
                ui::fit_text(&title_of(app, entry), 90)
            ))
            .width(Length::Fill),
        ]
        .spacing(ui::tokens::SP2),
        ui::tc(look, Role::Secondary, Ink::Text3, agent),
        ui::tc(look, Role::MonoSm, Ink::Text3, entry.folder.clone()),
    ]
    .spacing(ui::tokens::SP2);
    match details {
        Some(details) => {
            body = body.push(ui::tc(look, Role::Secondary, Ink::Text2, facts(details)));
            let fields = [
                field(
                    look,
                    "What it was about",
                    details.first_prompt.as_deref(),
                    280,
                ),
                field(
                    look,
                    "Where it ended",
                    details.last_assistant.as_deref(),
                    420,
                ),
                field(
                    look,
                    "Matching content",
                    details.match_excerpt.as_deref(),
                    240,
                ),
            ];
            for part in fields.into_iter().flatten() {
                body = body.push(part);
            }
        }
        None => body = body.push(ui::loading(look, "Reading the session…")),
    }
    let label = match open_pane(app, &entry.session.id) {
        Some(pane) => format!("Go to pane {pane}"),
        None => "Resume in new pane".into(),
    };
    let mut actions = column![ui::btn(look, ui::Kind::Primary, label)
        .hint("Enter")
        .fill()
        .on_press(Msg::Resume(entry.clone()))]
    .spacing(ui::tokens::SP2);
    if open_pane(app, &entry.session.id).is_none() {
        actions = actions.push(
            ui::btn(look, ui::Kind::Ghost, "Resume in this pane")
                .hint("Shift+Enter")
                .fill()
                .on_press(Msg::Picker(PickerMsg::Here(entry.clone()))),
        );
    }
    column![
        container(ui::scroll(look, body)).height(Length::Fill),
        actions
    ]
    .spacing(ui::tokens::SP3)
    .padding(ui::tokens::SP4)
    .into()
}

/// Asked before a running terminal is stopped for a resumed session.
pub(super) fn question<'a>(
    app: &App,
    look: &Look,
    old: SessionId,
    entry: &ResumeEntry,
) -> Element<'a, Msg> {
    let pane = app.panes.iter().find(|pane| pane.snapshot.session == old);
    let name = pane.map_or_else(|| "this pane".to_string(), |pane| pane.name.clone());
    let terminal = pane.map_or_else(String::new, |pane| {
        let folder = pane
            .launch
            .as_ref()
            .map(|launch| launch.cwd.as_str())
            .or(pane.folder.as_deref());
        let project = folder.map_or_else(String::new, |folder| {
            format!(" in {}", ui::isolate(&crate::recent::label(folder)))
        });
        format!("({} terminal{project}) ", pane.kind.label())
    });
    let consequence = format!(
        "{terminal}will be stopped, and ‘{}’ resumed in its place. Its files stay on disk.",
        ui::isolate(&title_of(app, entry))
    );
    let question = ui::confirm(
        look,
        ui::Verb::Replace,
        "session",
        &name,
        &consequence,
        Msg::Picker(PickerMsg::ConfirmReplace),
        Msg::Picker(PickerMsg::CancelReplace),
    );
    ui::dialog_layer(look, question)
}
