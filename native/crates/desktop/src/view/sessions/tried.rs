//! "Tried in the app" in the Checks tab, what is asked before a picture goes, and the buttons of the large view.

use crate::app::turns::{place, MockupMsg, TriedMsg, TurnMsg};
use crate::app::{App, Msg};
use crate::markup::Which;
use crate::pane::{Kind as Agent, Pane};
use crate::tried::{Copied, Shot, Tried};
use crate::ui::{self, icons, ChipSize, Ink, Kind, Look, Role, Tone};
use dawsha_core::ids::SessionId;
use iced::widget::{column, image, row, Column, Space};
use iced::{Alignment, ContentFit, Element, Length};

const THUMB: (f32, f32) = (96.0, 60.0);

pub(super) fn send(message: TriedMsg) -> Msg {
    Msg::Turn(TurnMsg::Tried(message))
}

/// The card; None where the agent has no tool to show anything with.
pub(super) fn card<'a>(app: &'a App, pane: &Pane, look: &Look) -> Option<Element<'a, Msg>> {
    let can = matches!(pane.kind, Agent::Claude | Agent::Codex);
    if !can || !app.settings.session_tools.checks {
        return None;
    }
    let session = pane.snapshot.session;
    let (project, name) = place(app, session)?;
    let on = app.settings.tried_projects.contains(&project);
    let list = app.turns.tries.of(session);
    let mut head = row![
        ui::inventory::section_mark(look, icons::EYE, Ink::Accent, !on),
        ui::line(look, Role::CardTitle, Ink::Text, "Tried in the app"),
        Space::new().width(Length::Fill),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center);
    if !list.is_empty() {
        let real = || list.iter().filter(|tried| !tried.drawn);
        let worked = real().filter(|tried| tried.worked).count();
        let words = match real().count() {
            0 => "Only mockups".to_owned(),
            all => format!("{worked} of {all} worked"),
        };
        head = head.push(ui::line(look, Role::Secondary, Ink::Text3, words));
    }
    let mut body = Column::new().spacing(ui::tokens::SP3).push(head);
    if !on && list.is_empty() {
        body = body.push(ui::tc(
            look,
            Role::Secondary,
            Ink::Text2,
            "After a change the agent opens your app, tries it and leaves a picture of each result here. Made for \
             websites. It takes the agent extra time and usage.",
        ));
    }
    if on && list.is_empty() {
        body = body.push(ui::empty_line(look, "Nothing tried yet."));
    }
    for tried in list {
        let older = app.turns.tries.older_marks(session, tried);
        body = body.push(item(app, look, session, tried, older));
        if let Some(offer) = &tried.suggested {
            body = body.push(suggestion(look, session, tried, &offer.shot));
        }
    }
    if on || !list.is_empty() {
        body = body.push(actions(app, session, list, look, on));
    }
    let switch = ui::switch::switch(look, on, move |on| send(TriedMsg::On(project.clone(), on)));
    body = body.push(
        row![
            ui::tc(
                look,
                Role::Secondary,
                Ink::Text2,
                format!("New sessions in {} do this", ui::fit_text(&name, 24)),
            )
            .width(Length::Fill),
            switch,
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center),
    );
    Some(ui::card_raised(look, body).width(Length::Fill).into())
}

fn actions<'a>(
    app: &App,
    session: SessionId,
    list: &[Tried],
    look: &Look,
    on: bool,
) -> Element<'a, Msg> {
    let mut actions = iced::widget::Row::new()
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center);
    let failed = on && list.iter().any(|tried| !tried.worked);
    if failed && app.turns.tries.sent.contains(&session) {
        let sent = ui::line(look, Role::Secondary, Ink::Text3, "Sent to the agent");
        actions = actions.push(sent);
    } else if failed {
        let button = ui::btn(look, Kind::Primary, "Send to the agent");
        actions = actions.push(button.on_press(send(TriedMsg::Send(session))));
    }
    let again = if list.is_empty() {
        "Ask the agent to try it"
    } else {
        "Try again"
    };
    if on {
        let again = ui::btn(look, Kind::Default, again).on_press(send(TriedMsg::Ask(session)));
        actions = actions.push(again);
    }
    if !list.is_empty() {
        let all = ui::btn(look, Kind::Ghost, "Remove all");
        actions = actions.push(all.on_press(send(TriedMsg::RemoveAsk(session, None))));
    }
    actions.wrap().into()
}

fn age(at: i64) -> String {
    let ms = chrono::Utc::now().timestamp_millis().saturating_sub(at);
    crate::live_info::age(u64::try_from(ms).unwrap_or(0))
}

fn sent_words(comments: usize) -> String {
    match comments {
        0 => "Sent back".to_owned(),
        1 => "Sent back, 1 comment".to_owned(),
        n => format!("Sent back, {n} comments"),
    }
}

/// Whether a picture is of the running app or a drawing of it, as its agent said.
pub(super) fn kind_chip<'a>(look: &Look, tried: &Tried) -> Element<'a, Msg> {
    let (tone, words) = if tried.drawn {
        (Tone::Needs, "Mockup")
    } else {
        (Tone::Accent, "Real")
    };
    ui::chip(look, tone, words).size(ChipSize::Sm).into()
}

/// Copies a picture; a tick says it is done.
pub(super) fn copy_button<'a>(app: &App, look: &Look, which: Copied) -> Element<'a, Msg> {
    let (icon, tip) = if app.turns.tries.copied.as_ref() == Some(&which) {
        (icons::CHECK, "Copied")
    } else {
        (icons::COPY, "Copy picture")
    };
    let copy = Some(send(TriedMsg::Copy(which)));
    ui::icon_btn(look, icon, tip, ui::IconSize::Sm, false, copy)
}

fn item<'a>(
    app: &App,
    look: &Look,
    session: SessionId,
    tried: &Tried,
    older: Option<Which>,
) -> Element<'a, Msg> {
    let (ink, words) = match (tried.worked, tried.right) {
        _ if older.is_some() => {
            let why = older.map_or("", super::markup::older_words);
            (Ink::Needs, format!("{why} Your marks are not sent."))
        }
        (_, false) if tried.told => (Ink::Accent, sent_words(tried.asked.len())),
        (_, true) => (Ink::Done, "You said it looks right".to_owned()),
        _ if tried.drawn => (Ink::Text3, format!("Added {} ago", age(tried.at))),
        (true, _) => (Ink::Text3, format!("Worked, {} ago", age(tried.at))),
        (false, _) => (
            Ink::Danger,
            tried.note.clone().unwrap_or("Did not work".into()),
        ),
    };
    let picture = image(tried.after.thumb.clone())
        .width(Length::Fixed(THUMB.0))
        .height(Length::Fixed(THUMB.1))
        .content_fit(ContentFit::Fill)
        .border_radius(ui::tokens::R_CONTROL);
    let open = ui::press::press(
        row![
            picture,
            column![
                ui::tc(look, Role::Body, Ink::Text, tried.title.clone()),
                row![
                    kind_chip(look, tried),
                    ui::tc(look, Role::Secondary, ink, words).width(Length::Fill),
                ]
                .spacing(ui::tokens::SP2)
                .align_y(Alignment::Center),
            ]
            .spacing(ui::tokens::SP1)
            .width(Length::Fill),
            ui::icon_ink(look, icons::CHEVRON_RIGHT, ui::tokens::ICON_SM, Ink::Text3),
        ]
        .spacing(ui::tokens::SP3)
        .align_y(Alignment::Center),
    )
    .row()
    .width(Length::Fill)
    .padding(0.0)
    .on_press(send(TriedMsg::Open(Some((session, tried.title.clone())))))
    .lit(look);
    let which = Copied {
        session,
        title: tried.title.clone(),
        before: false,
    };
    row![open, copy_button(app, look, which)]
        .spacing(ui::tokens::SP1)
        .align_y(Alignment::Center)
        .into()
}

/// A mockup the agent offers; it waits for the person.
fn suggestion<'a>(look: &Look, session: SessionId, tried: &Tried, shot: &Shot) -> Element<'a, Msg> {
    let picture = image(shot.thumb.clone())
        .width(Length::Fixed(THUMB.0 / 2.0))
        .height(Length::Fixed(THUMB.1 / 2.0))
        .content_fit(ContentFit::Fill)
        .border_radius(ui::tokens::R_BADGE);
    let title = tried.title.clone();
    let use_it = ui::btn(look, Kind::Default, "Use").on_press(Msg::Turn(TurnMsg::Mockup(
        MockupMsg::Use(session, title.clone()),
    )));
    let dismiss = ui::btn(look, Kind::Ghost, "Dismiss").on_press(Msg::Turn(TurnMsg::Mockup(
        MockupMsg::Dismiss(session, title),
    )));
    let words = ui::tc(look, Role::Secondary, Ink::Text2, "Suggested by the agent");
    row![picture, words.width(Length::Fill), use_it, dismiss]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center)
        .into()
}

pub(super) fn mockup_button<'a>(
    look: &Look,
    session: SessionId,
    tried: &Tried,
) -> Element<'a, Msg> {
    let title = tried.title.clone();
    let (words, message) = match tried.mockup {
        Some(_) => ("Compare with the mockup", MockupMsg::Open(session, title)),
        None => ("Use a mockup", MockupMsg::Pick(session, title)),
    };
    ui::btn(look, Kind::Ghost, words)
        .on_press(Msg::Turn(TurnMsg::Mockup(message)))
        .into()
}

pub(super) fn remove_button<'a>(
    look: &Look,
    session: SessionId,
    tried: &Tried,
) -> Element<'a, Msg> {
    let ask = TriedMsg::RemoveAsk(session, Some(tried.title.clone()));
    ui::btn(look, Kind::Ghost, "Remove")
        .on_press(send(ask))
        .into()
}

/// The question before pictures are removed.
pub(in crate::view) fn removal<'a>(app: &'a App, look: &Look) -> Option<Element<'a, Msg>> {
    let (session, title) = app.turns.tries.removing.as_ref()?;
    let (yes, no) = (send(TriedMsg::RemoveRun), send(TriedMsg::RemoveCancel));
    let stays = "Files on disk stay where they are.";
    if let Some(title) = title {
        let consequence = format!("is removed from Dawsha, with its mockup. {stays}");
        let verb = ui::Verb::Remove;
        return Some(ui::confirm(
            look,
            verb,
            "picture",
            title,
            &consequence,
            yes,
            no,
        ));
    }
    let (words, question) = match app.turns.tries.of(*session).len() {
        1 => ("Remove 1 picture".to_owned(), "Remove this picture?"),
        n => (format!("Remove all {n} pictures"), "Remove all pictures?"),
    };
    let body = ui::tc(
        look,
        Role::Body,
        Ink::Text2,
        format!("They are removed from Dawsha, with their mockups. {stays}"),
    );
    let cancel = ui::btn(look, Kind::Default, "Cancel").on_press(no);
    let confirm = ui::btn(look, Kind::Danger, words).on_press(yes);
    let actions = vec![cancel.into(), confirm.into()];
    Some(ui::dialog_layer(
        look,
        ui::dialog_frame(look, question, body.into(), actions),
    ))
}
