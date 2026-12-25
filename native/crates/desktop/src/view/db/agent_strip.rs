//! The question an agent waits on in the database pane: may it read a connection, and will the person run its query.
//! It is the strip under the pane's bar, or the floating card of an HTTP request when no pane is on screen.

use crate::app::db::{beside, AgentMsg, Question};
use crate::app::{App, Layout, Msg};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, Size};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, opaque, row};
use iced::{Element, Length};

const WIDTH: f32 = 460.0;

/// Whether a database pane that draws the strip is on screen.
fn on_screen(app: &App) -> bool {
    let page = app.layout == Layout::Databases
        && !app.db.connections.is_empty()
        && app.db.load_error.is_none();
    !app.show_settings && app.recording_replay.is_none() && (page || beside::shown(app))
}

/// The strip the pane draws right under its bar while an agent waits.
pub(crate) fn strip<'a>(look: &Look, app: &'a App) -> Option<Element<'a, Msg>> {
    let question = app.db.agents.question()?;
    let body = question_view(look, app, &question, false);
    Some(
        container(ui::tile(look, ui::Tile::Well, body).width(Length::Fill))
            .padding([ui::tokens::SP2, ui::tokens::SP3])
            .width(Length::Fill)
            .into(),
    )
}

/// The same question in the bottom-right corner when no pane can show it.
pub(crate) fn layer(app: &App, p: Palette) -> Option<Element<'static, Msg>> {
    let question = app.db.agents.question()?;
    if on_screen(app) {
        return None;
    }
    let look = Look::new(p);
    let card = ui::floating_card(&look, question_view(&look, app, &question, true), WIDTH);
    Some(
        container(ui::focus::layer(opaque(card)))
            .padding(ui::tokens::SP4)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Horizontal::Right)
            .align_y(Vertical::Bottom)
            .into(),
    )
}

fn waiting(more: usize) -> Option<String> {
    (more > 0).then(|| format!("{more} more waiting"))
}

fn answer_button(
    look: &Look,
    kind: Kind,
    label: impl Into<String>,
    id: u64,
    message: Msg,
) -> ui::Btn<'static, Msg> {
    ui::btn(look, kind, label)
        .consent(id)
        .size(Size::Sm)
        .on_press(message)
}

fn question_view(
    look: &Look,
    app: &App,
    question: &Question,
    floating: bool,
) -> Element<'static, Msg> {
    let answer = |choice| question.answer(choice);
    let (head, line, more, buttons) = match question {
        Question::Read {
            id,
            agent,
            connection,
            session,
            project,
            more,
        } => {
            let pane = app.panes.iter().find(|p| p.snapshot.session == *session);
            let from = [
                project.clone(),
                pane.map(|pane| app.shown_name(pane).into_owned()),
            ]
            .into_iter()
            .flatten()
            .map(|part| ui::fit_text(&part, 30))
            .collect::<Vec<_>>()
            .join(" · ");
            let mut buttons = row![answer_button(
                look,
                Kind::Default,
                "Don't allow",
                *id,
                answer(AgentMsg::Deny)
            )];
            if project.is_some() {
                buttons = buttons.push(answer_button(
                    look,
                    Kind::Default,
                    "Always in this project",
                    *id,
                    answer(AgentMsg::Always),
                ));
            }
            buttons = buttons.push(answer_button(
                look,
                Kind::Primary,
                "Allow",
                *id,
                answer(AgentMsg::Allow),
            ));
            (
                format!("{agent} asks to read {}", ui::fit_text(connection, 30)),
                from,
                *more,
                buttons,
            )
        }
        Question::Run {
            id,
            agent,
            connection,
            title,
            changes,
            more,
        } => {
            let title = ui::fit_text(title, 30);
            let verb = if *changes { "changes" } else { "may change" };
            let first = if floating {
                answer_button(look, Kind::Primary, "Show it", *id, answer(AgentMsg::Show))
            } else {
                answer_button(look, Kind::Primary, "Run", *id, answer(AgentMsg::Run))
            };
            let buttons = row![
                answer_button(
                    look,
                    Kind::Default,
                    format!("Remove {title}"),
                    *id,
                    answer(AgentMsg::Remove)
                ),
                first
            ];
            (
                format!("{agent} wrote {title} on {}.", ui::fit_text(connection, 30)),
                format!("It {verb} data, so it waits for you."),
                *more,
                buttons,
            )
        }
    };
    let mut body =
        column![ui::t(look, Role::CardTitle, head).width(Length::Fill)].spacing(ui::tokens::SP2);
    if !line.is_empty() {
        body = body.push(ui::tc(look, Role::Caption, Ink::Text2, line).width(Length::Fill));
    }
    if let Some(more) = waiting(more) {
        body = body.push(ui::tc(look, Role::Caption, Ink::Text2, more));
    }
    let buttons = buttons
        .spacing(ui::tokens::SP2)
        .align_y(Vertical::Center)
        .wrap()
        .vertical_spacing(ui::tokens::SP2);
    body.push(container(buttons).align_right(Length::Fill))
        .into()
}
