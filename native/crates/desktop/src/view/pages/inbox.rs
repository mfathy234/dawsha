//! The Inbox page: the sessions that wait or finished unseen beside the selected one, with its answers and a reply.

use crate::app::pages::{InboxMsg, PageMsg, REPLY_ID};
use crate::app::{App, Msg, PaneGitStatus};
use crate::home_needs::QuickReply;
use crate::inbox_page::{self, Entry};
use crate::pane::Pane;
use crate::theme::Palette;
use crate::ui::tokens::{SP1, SP2, SP3, SP4, SP6, SP7};
use crate::ui::{self, Ink, Kind, Look, Role, Size};
use iced::alignment::Vertical;
use iced::widget::text::Wrapping;
use iced::widget::{column, container, row, Column, Space};
use iced::{Element, Length, Padding};

const LIST: f32 = 420.0;
const CONTENT: f32 = 760.0;
const INDENT: f32 = 26.0;
const LIST_NARROWEST: f32 = 270.0;
/// The least a project name is worth showing in.
const PROJECT_NARROWEST: f32 = 56.0;
/// Under this width the reply button takes a line under the field.
const REPLY_NARROWEST: f32 = 360.0;

fn send(message: InboxMsg) -> Msg {
    Msg::Page(PageMsg::Inbox(message))
}

struct Named {
    name: String,
    project: String,
}

fn named(app: &App, pane: &Pane) -> Named {
    let session = pane.snapshot.session.0;
    let found = crate::app::sidebar::sessions(app)
        .into_iter()
        .find(|s| s.id == session);
    let project = found.and_then(|s| {
        crate::app::sidebar::projects(app)
            .into_iter()
            .find(|p| p.id == s.project)
    });
    Named {
        name: pane.name.clone(),
        project: project.map(|p| p.name).unwrap_or_default(),
    }
}

/// The list's share of a page `width` wide, never so narrow that a name and its wait cannot sit side by side.
fn list_width(width: f32) -> f32 {
    LIST.min((width * 0.45).max(LIST_NARROWEST))
}

fn pane_of(app: &App, session: u64) -> Option<&Pane> {
    app.panes.iter().find(|p| p.snapshot.session.0 == session)
}

pub(super) fn page(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let state = &app.pages.inbox;
    if state.entries.is_empty() {
        return container(ui::empty_line(&look, inbox_page::EMPTY))
            .center(Length::Fill)
            .into();
    }
    let width = app.grid_area().w;
    let list_width = list_width(width);
    let selected = state
        .entries
        .iter()
        .find(|e| Some(e.session) == state.selected);
    let detail: Element<'_, Msg> = match selected.and_then(|e| Some((e, pane_of(app, e.session)?)))
    {
        Some((entry, pane)) => detail(app, &look, entry, pane),
        None => Space::new().width(Length::Fill).into(),
    };
    row![
        container(list(app, &look, list_width)).width(Length::Fixed(list_width)),
        container(detail)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(Padding {
                top: SP4,
                right: SP4,
                bottom: SP4,
                left: 0.0,
            }),
    ]
    .height(Length::Fill)
    .into()
}

fn branch(app: &App, pane: &Pane) -> Option<String> {
    let folder = &pane.launch.as_ref()?.cwd;
    let status = app
        .pane_git_roots
        .get(folder)
        .and_then(|root| app.pane_git_status.get(root))
        .or_else(|| app.pane_git_status.get(folder))?;
    match status {
        PaneGitStatus::Ready(status) => status.info.branch.clone(),
        PaneGitStatus::Failed(_) | PaneGitStatus::NotRepository => None,
    }
}

fn state_ink(needs: bool) -> Ink {
    if needs {
        Ink::Needs
    } else {
        Ink::Done
    }
}

fn list<'a>(app: &'a App, look: &Look, width: f32) -> Element<'a, Msg> {
    let state = &app.pages.inbox;
    let head = row![
        ui::line(look, Role::PageTitle, Ink::Text, "Inbox"),
        ui::line(
            look,
            Role::Secondary,
            Ink::Text2,
            inbox_page::summary(&state.entries)
        ),
    ]
    .spacing(SP3)
    .align_y(Vertical::Center);
    let mut rows = Column::new().spacing(SP1);
    for entry in &state.entries {
        let Some(pane) = pane_of(app, entry.session) else {
            continue;
        };
        let words = named(app, pane);
        let second = state.questions.get(&entry.session).map_or_else(
            || inbox_page::wait(entry.needs, 0),
            |question| question.text.clone(),
        );
        let wait = inbox_page::wait(entry.needs, entry.secs);
        // The wait is never cut: the name gives way to it and to the mark before it.
        let room = width
            - 2.0 * SP4
            - 2.0 * SP3
            - INDENT
            - SP2
            - ui::text_width(&wait, Role::Secondary, None);
        let name = ui::fit_width(
            &ui::fit_text(&words.name, 30),
            room.max(60.0),
            Role::Label,
            None,
        );
        // The project is shown only where the whole name leaves it room.
        let project: Element<'_, Msg> =
            if room - ui::text_width(&name, Role::Label, None) >= PROJECT_NARROWEST {
                container(ui::fill_line(
                    look,
                    Role::Secondary,
                    Ink::Text2,
                    ui::ltr(&words.project),
                ))
                .width(Length::Fill)
                .into()
            } else {
                Space::new().width(Length::Fill).into()
            };
        let top = row![
            super::super::home_marks::agent_mark(look, pane.kind, app.settings.theme),
            ui::line(look, Role::Label, Ink::Text, ui::ltr(&name)),
            project,
            ui::line(look, Role::Secondary, state_ink(entry.needs), wait),
        ]
        .spacing(SP2)
        .align_y(Vertical::Center);
        let text_width = width - 2.0 * SP4 - 2.0 * SP3 - INDENT;
        let under = container(ui::tc(
            look,
            Role::Body,
            Ink::Text2,
            ui::clamp_lines(&ui::ltr(&second), Role::Body, text_width, 2),
        ))
        .padding(Padding {
            left: INDENT,
            ..Padding::ZERO
        });
        let face = column![top, under].spacing(SP1);
        let selected = state.selected == Some(entry.session);
        rows = rows.push(ui::tall_row(
            look,
            face,
            selected,
            send(InboxMsg::Select(entry.session)),
        ));
    }
    let hint = |words: &'static str| ui::line(look, Role::Secondary, Ink::Text3, words);
    let hints = row![
        hint("↑↓ move"),
        hint("1–9 answer"),
        hint("Enter reply"),
        hint("E mark read"),
        hint("O open session"),
        hint("Esc close"),
    ]
    .spacing(SP4)
    .wrap();
    column![
        container(head).padding(Padding::from([SP2, SP3])),
        ui::scroll(look, rows),
        container(hints).padding(Padding::from([SP2, SP3])),
    ]
    .spacing(SP3)
    .padding(Padding::from([SP3, SP4]))
    .height(Length::Fill)
    .into()
}

fn detail<'a>(app: &'a App, look: &Look, entry: &Entry, pane: &'a Pane) -> Element<'a, Msg> {
    let state = &app.pages.inbox;
    let session = entry.session;
    let words = named(app, pane);
    let waited = inbox_page::wait(entry.needs, entry.secs).to_lowercase();
    let mut meta = vec![words.project.clone()];
    if let Some(branch) = branch(app, pane) {
        meta.push(branch);
    }
    meta.push(waited);
    meta.retain(|part| !part.is_empty());
    let head = row![
        super::super::home_marks::agent_mark(look, pane.kind, app.settings.theme),
        ui::line(
            look,
            Role::DialogTitle,
            Ink::Text,
            ui::ltr(&ui::fit_text(&words.name, 40))
        ),
        ui::fill_line(
            look,
            Role::Secondary,
            Ink::Text2,
            ui::ltr(&meta.join(" · "))
        ),
    ]
    .spacing(SP3)
    .align_y(Vertical::Center);
    let mut body = column![head].spacing(SP4).max_width(CONTENT);
    if let Some(note) = pane.mine.note.as_ref() {
        body = body.push(ui::tc(look, Role::Body, Ink::Text2, ui::ltr(&note.text)));
    }
    if let Some((id, detail)) = &state.detail {
        if *id == session {
            if let Some(asked) = &detail.asked {
                body = body.push(ui::tc(
                    look,
                    Role::Body,
                    Ink::Text2,
                    format!("You asked: {asked}"),
                ));
            }
            if let Some(reply) = &detail.reply {
                body = body.push(ui::tc(look, Role::Body, Ink::Text, ui::ltr(reply)));
            }
        }
    }
    if let Some(question) = state.questions.get(&session) {
        let agent = match pane.kind {
            crate::pane::Kind::Claude => "Claude",
            other => other.label(),
        };
        let mut block = column![
            ui::tc(
                look,
                Role::CardTitle,
                Ink::Needs,
                format!("{agent} is asking")
            ),
            ui::tc(look, Role::Body, Ink::Text, ui::ltr(&question.text)),
        ]
        .spacing(SP2);
        for reply in &question.replies {
            let (number, label) = match reply {
                QuickReply::Choice { number, label } => (*number, label.clone()),
                QuickReply::Allow => (1, reply.label()),
                QuickReply::Deny => (2, reply.label()),
            };
            let face = row![
                ui::line(look, Role::Mono, Ink::Text3, number.to_string()),
                ui::tc(look, Role::Body, Ink::Text, ui::ltr(&label))
                    .wrapping(Wrapping::WordOrGlyph)
                    .width(Length::Fill),
            ]
            .spacing(SP3)
            .align_y(Vertical::Center);
            block = block.push(ui::option_row(
                look,
                face,
                send(InboxMsg::Answer(
                    session,
                    question.screen.clone(),
                    reply.clone(),
                )),
            ));
        }
        if question.replies.is_empty() {
            block = block.push(ui::tc(
                look,
                Role::Secondary,
                Ink::Text2,
                "Write a reply below, or open the session to answer.",
            ));
        }
        body = body.push(block);
    }
    let mut actions = row![].spacing(SP2);
    if !entry.needs {
        actions = actions.push(
            ui::btn(look, Kind::Ghost, "Mark read")
                .size(Size::Sm)
                .on_press(send(InboxMsg::Read(session))),
        );
    }
    actions = actions.push(
        ui::btn(look, Kind::Ghost, "Open session")
            .size(Size::Sm)
            .on_press(send(InboxMsg::Open(session))),
    );
    body = body.push(actions);
    let draft = state.drafts.get(&session).cloned().unwrap_or_default();
    let empty = draft.trim().is_empty();
    let list_width = list_width(app.grid_area().w);
    let narrow = app.grid_area().w - list_width - SP4 - 2.0 * SP7 < REPLY_NARROWEST;
    let field: Element<'_, Msg> = ui::field(look, "Or write a reply…", draft)
        .id(iced::widget::Id::new(REPLY_ID))
        .on_input(move |text| send(InboxMsg::Draft(session, text)))
        .on_submit(send(InboxMsg::Send(session)))
        .into();
    let button = ui::btn(look, Kind::Primary, "Send and next")
        .size(Size::Lg)
        .on_press_maybe((!empty).then(|| send(InboxMsg::Send(session))));
    let reply: Element<'_, Msg> = if narrow {
        column![field, button].spacing(SP2).into()
    } else {
        row![field, button]
            .spacing(SP2)
            .align_y(Vertical::Center)
            .into()
    };
    let reply = container(reply).max_width(CONTENT);
    ui::flat_card(
        look,
        column![ui::scroll(look, body), reply]
            .spacing(SP4)
            .height(Length::Fill),
    )
    .padding(Padding::from([SP6, SP7]))
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}
