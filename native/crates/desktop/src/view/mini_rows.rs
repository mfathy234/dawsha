//! The parts of one Mini session card: its mark, the sentence under its name, the command it asks about and the
//! answers.

use crate::app::{App, Msg};
use crate::frame::model::State;
use crate::mini::{Pill, Row};
use crate::pane::{Kind, Pane};
use crate::settings::Theme;
use crate::theme::mark;
use crate::ui::{self, icons, Ink, Kind as Button, Look, Role};
use dawsha_status::prompt::{command_box, whole_command, CommandBox, CUT_COMMAND};
use iced::widget::{container, row};
use iced::{Element, Length};

/// The agent's lettered mark at `side` pixels, or the terminal icon for a shell.
pub(super) fn session_mark<'a>(
    look: &Look,
    kind: Kind,
    theme: Theme,
    side: f32,
) -> Element<'a, Msg> {
    let radius = (side * 0.3).round();
    let letters = (side * 0.46).round().min(18.0);
    let (face, fill): (Element<'a, Msg>, _) = if kind == Kind::Shell {
        let icon = ui::icon_sized(icons::TERMINAL, letters + 1.0, look.p.text2);
        (icon, look.fill_neutral)
    } else {
        let (letter, fill, ink) = mark(kind, theme);
        let letter = ui::line(look, Role::Caption, Ink::Text, letter)
            .size(letters)
            .font(ui::fonts::ui_semi())
            .color(ink);
        (letter.into(), fill)
    };
    let face = container(face)
        .center_x(Length::Fixed(side))
        .center_y(Length::Fixed(side));
    ui::plate::plate(face, fill, radius).into()
}

/// The words under a session's name, in the colour of its state.
pub(super) fn state_line(app: &App, row: &Row, pane: &Pane, prompt: Option<&str>) -> String {
    let session = pane.snapshot.session;
    match row.pill {
        Pill::NeedsYou => match prompt {
            Some(prompt) => crate::home_needs::card_ask(prompt),
            None => crate::home_needs::card_ask(&crate::pane::status_tail(pane.live_lines())),
        },
        Pill::Working => app
            .todo_feed
            .get(&session)
            .map(|todo| todo.current.clone())
            .filter(|step| !step.is_empty())
            .unwrap_or_else(|| "Thinking".to_string()),
        Pill::Idle => {
            let mut words = "Idle".to_string();
            let held = crate::todo_truth::active(app.todo_plans.get(&session).map(Vec::as_slice));
            if held > 0 {
                let paused = crate::todo_truth::active_words(held, Some(State::Idle));
                words = format!("{words} · {paused}");
            }
            if let Some(pull) = app.pr_watch.states.get(&session.0.to_string()) {
                words = format!("{words} · {}", dawsha_devops::watch_text::pr_line(pull));
            }
            words
        }
        Pill::Ended => "Exited".to_string(),
    }
}

/// The command or file the question is about, as plain text; the end of the screen when it names none.
pub(super) fn asked_command(pane: &Pane, prompt: &str) -> String {
    if let Some(command) = whole_command(prompt) {
        return command;
    }
    if command_box(prompt) == Some(CommandBox::Cut) {
        return CUT_COMMAND.to_owned();
    }
    let target = dawsha_status::prompt::parse_permission_detail(prompt).target;
    if target.trim().is_empty() {
        super::mini_detail::screen_tail(pane, 6)
    } else {
        target
    }
}

/// "3 files +42 −7".
pub(super) fn changes_words(files: usize, added: u64, removed: u64) -> String {
    format!(
        "{} +{added} −{removed}",
        crate::home_summary::many(files, "file")
    )
}

/// The words "Review" as a press of their own.
pub(super) fn review<'a>(look: &Look, session: u64) -> Element<'a, Msg> {
    let words = ui::line(look, Role::Secondary, Ink::Accent, "Review").font(ui::fonts::ui_semi());
    let ink = look.accent_ink;
    ui::press::press(words)
        .padding(0)
        .ring(ui::tokens::R_MICRO)
        .key(("mini-review", session))
        .on_press(Msg::MiniReview(dawsha_core::ids::SessionId(session)))
        .words(ink, ink)
        .into()
}

/// Allow and Deny, each sent with the very question shown, which is checked again before anything is typed. A command
/// that does not show whole gets no Allow.
pub(super) fn answers<'a>(look: &Look, session: u64, prompt: String) -> iced::widget::Row<'a, Msg> {
    let answer = |allow: bool, prompt: String| {
        Msg::NotifyActivated(crate::notify_toast::Activation {
            session,
            answer: Some(allow),
            prompt: Some(prompt),
        })
    };
    let allow = crate::home_needs::shows_all(&prompt).then(|| {
        ui::btn(look, Button::Primary, "Allow")
            .consent((session, prompt.as_str()))
            .size(ui::Size::Xs)
            .on_press(answer(true, prompt.clone()))
    });
    let deny = ui::btn(look, Button::Default, "Deny")
        .size(ui::Size::Xs)
        .on_press(answer(false, prompt));
    row![].push(allow).push(deny).spacing(6)
}
