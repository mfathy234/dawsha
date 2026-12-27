//! "Tried in the app" in the Checks tab, and one of its pictures shown large with what it was before.

use crate::app::turns::{place, TriedMsg, TurnMsg};
use crate::app::{App, Msg};
use crate::pane::{Kind as Agent, Pane};
use crate::tried::{Shot, Tried};
use crate::ui::{self, icons, IconSize, Ink, Kind, Look, Role};
use dawsha_core::ids::SessionId;
use iced::widget::{column, container, image, row, Column, Space};
use iced::{Alignment, ContentFit, Element, Length};

const THUMB: (f32, f32) = (96.0, 60.0);
const WIDE: f32 = 1040.0;
/// The dialog without its pictures, at its tallest.
const AROUND: f32 = 460.0;
const STEPS_TALL: f32 = 120.0;

fn send(message: TriedMsg) -> Msg {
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
        let worked = list.iter().filter(|tried| tried.worked).count();
        let words = format!("{worked} of {} worked", list.len());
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
    body = body.extend(list.iter().map(|tried| item(look, session, tried)));
    if on {
        body = body.push(actions(app, session, list, look));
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

fn actions<'a>(app: &App, session: SessionId, list: &[Tried], look: &Look) -> Element<'a, Msg> {
    let mut actions = iced::widget::Row::new()
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center);
    let failed = list.iter().any(|tried| !tried.worked);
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
    let again = ui::btn(look, Kind::Default, again).on_press(send(TriedMsg::Ask(session)));
    actions.push(again).into()
}

fn age(at: i64) -> String {
    let ms = chrono::Utc::now().timestamp_millis().saturating_sub(at);
    crate::live_info::age(u64::try_from(ms).unwrap_or(0))
}

fn item<'a>(look: &Look, session: SessionId, tried: &Tried) -> Element<'a, Msg> {
    let (ink, words) = match (tried.worked, tried.right) {
        (_, true) => (Ink::Done, "You said it looks right".to_owned()),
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
    ui::press::press(
        row![
            picture,
            column![
                ui::tc(look, Role::Body, Ink::Text, tried.title.clone()),
                ui::tc(look, Role::Secondary, ink, words),
            ]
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
    .lit(look)
    .into()
}

fn large<'a>(look: &Look, label: &'static str, shot: &Shot, tall: f32) -> Element<'a, Msg> {
    let picture = image(shot.full.clone())
        .width(Length::Fill)
        .height(Length::Fixed(tall))
        .content_fit(ContentFit::ScaleDown);
    column![
        ui::line(look, Role::Label, Ink::Text, label),
        ui::card::slab(look, picture).padding(ui::tokens::SP2),
    ]
    .spacing(ui::tokens::SP2)
    .width(Length::Fill)
    .into()
}

/// The open picture, before and after.
pub(in crate::view) fn dialog<'a>(app: &'a App, look: &Look) -> Option<Element<'a, Msg>> {
    let (_, tried) = app.turns.tries.opened()?;
    let close = send(TriedMsg::Open(None));
    let head = row![
        ui::tc(look, Role::DialogTitle, Ink::Text, tried.title.clone()).width(Length::Fill),
        ui::icon_btn(
            look,
            icons::CLOSE,
            "Close",
            IconSize::Sm,
            false,
            Some(close)
        ),
    ]
    .align_y(Alignment::Center);
    let width = WIDE.min(app.window.width - 2.0 * ui::tokens::SP4);
    let most = (app.window.height - AROUND).clamp(120.0, 420.0);
    // The frame is as tall as its picture needs, so no empty bands show above and below it.
    let (each, ratio) = match &tried.before {
        Some(before) => (
            (width - 2.0 * ui::tokens::SP6 - ui::tokens::SP4) / 2.0,
            before.ratio.max(tried.after.ratio),
        ),
        None => (width - 2.0 * ui::tokens::SP6, tried.after.ratio),
    };
    let tall = ((each - 2.0 * ui::tokens::SP2) * ratio).clamp(120.0, most);
    let after = large(look, "After", &tried.after, tall);
    let pictures: Element<'a, Msg> = match &tried.before {
        Some(before) => row![large(look, "Before", before, tall), after]
            .spacing(ui::tokens::SP4)
            .into(),
        None => after,
    };
    let mut body = column![head, pictures].spacing(ui::tokens::SP4);
    if let Some(note) = tried.note.as_ref().filter(|_| !tried.worked) {
        body = body.push(ui::tc(look, Role::Body, Ink::Danger, note.clone()));
    }
    if !tried.steps.is_empty() {
        let steps = tried.steps.iter().map(|step| {
            row![
                ui::icon_ink(look, icons::CHECK, ui::tokens::ICON_SM, Ink::Text3),
                ui::tc(look, Role::Body, Ink::Text2, step.clone()).width(Length::Fill),
            ]
            .spacing(ui::tokens::SP2)
            .align_y(Alignment::Center)
            .into()
        });
        let steps = Column::with_children(steps).spacing(ui::tokens::SP1);
        body = body.push(
            column![
                ui::line(look, Role::Label, Ink::Text, "What the agent did"),
                ui::scroll_fit(look, steps, STEPS_TALL),
            ]
            .spacing(ui::tokens::SP2),
        );
    }
    let note = &app.turns.tries.note;
    let written = !note.trim().is_empty();
    let field = ui::field(look, "Something wrong? Write it here", note.clone())
        .on_input(|text| send(TriedMsg::Note(text)))
        .on_submit(send(TriedMsg::Back));
    let right = ui::btn(look, Kind::Primary, "Looks right").on_press(send(TriedMsg::Right));
    let back = ui::btn(look, Kind::Default, "Send back with the note")
        .on_press_maybe(written.then(|| send(TriedMsg::Back)));
    let body = body
        .push(field)
        .push(row![right, back].spacing(ui::tokens::SP2));
    Some(ui::dialog_layer(
        look,
        ui::dialog_card(look, width, container(body)),
    ))
}
