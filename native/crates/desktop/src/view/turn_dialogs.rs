//! The dialogs of the reply cards: choosing a folder's checks, confirming a push or a clear, and a run's full output.

use crate::app::turns::TurnMsg;
use crate::app::{App, Msg};
use crate::turns_state::{Commit, Picker};
use crate::ui::{self, Kind, Look, Role, Tile};
use iced::widget::{column, row, Column, Space};
use iced::{Element, Length};

const WIDTH: f32 = 480.0;
const OUTPUT_WIDTH: f32 = 720.0;
const LIST_HEIGHT: f32 = 320.0;

fn turn(message: TurnMsg) -> Msg {
    Msg::Turn(message)
}

/// Every dialog of the cards that is open.
pub(super) fn layers<'a>(app: &'a App, look: &Look) -> Vec<Element<'a, Msg>> {
    let mut layers = Vec::new();
    layers.extend(super::plan_dialog::layer(app, look));
    layers.extend(super::sessions::tried_gallery::dialog(app, look));
    layers.extend(super::sessions::tried_full::layer(app, look));
    layers.extend(super::sessions::mockup::dialog(app, look));
    layers.extend(super::sessions::tried::removal(app, look));
    layers.extend(super::sessions::markup::layers(app, look));
    if let Some(picker) = &app.turns.picker {
        layers.push(picker_dialog(look, picker));
    }
    if let Some(key) = &app.turns.push {
        if let Some(Commit::Done { branch, .. }) = app.turns.cards.get(key).map(|card| &card.commit)
        {
            layers.push(push_dialog(look, branch));
        }
    }
    if let Some(key) = &app.turns.output {
        let results = app
            .turns
            .cards
            .get(key)
            .and_then(|card| card.checks.as_ref())
            .map(|checks| &checks.results);
        if let Some(results) = results {
            let mut body = Column::new().spacing(ui::tokens::SP2);
            for result in results {
                body = body
                    .push(ui::t(look, Role::CardTitle, result.display.clone()))
                    .push(
                        ui::tile(
                            look,
                            Tile::Well,
                            ui::t(look, Role::MonoSm, result.output.clone()),
                        )
                        .width(Length::Fill),
                    );
            }
            layers.push(framed(
                look,
                OUTPUT_WIDTH,
                column![
                    ui::t(look, Role::SectionTitle, "Check output"),
                    ui::scroll_fit(look, body, LIST_HEIGHT),
                    footer(
                        ui::btn(look, Kind::Primary, "Close")
                            .on_press(turn(TurnMsg::ShowOutput(None)))
                            .into(),
                        None
                    ),
                ]
                .spacing(ui::tokens::SP4),
            ));
        }
    }
    if let Some(session) = app.turns.clear {
        let name = app
            .panes
            .iter()
            .find(|pane| pane.snapshot.session == session)
            .map_or_else(String::new, |pane| pane.name.clone());
        layers.push(ui::confirm(
            look,
            ui::Verb::Clear,
            "conversation in",
            &name,
            "sends /clear. The agent forgets what was said so far.",
            turn(TurnMsg::ClearRun(session)),
            turn(TurnMsg::ClearCancel),
        ));
    }
    layers
}

fn framed<'a>(look: &Look, width: f32, body: Column<'a, Msg>) -> Element<'a, Msg> {
    ui::dialog_layer(look, ui::dialog_card(look, width, body))
}

fn footer<'a>(primary: Element<'a, Msg>, cancel: Option<Element<'a, Msg>>) -> Element<'a, Msg> {
    let mut bar = row![Space::new().width(Length::Fill)].spacing(ui::tokens::SP2);
    if let Some(cancel) = cancel {
        bar = bar.push(cancel);
    }
    bar.push(primary).into()
}

fn push_dialog<'a>(look: &Look, branch: &str) -> Element<'a, Msg> {
    let (words, button) = if branch.is_empty() {
        ("this branch".to_string(), "Push".to_string())
    } else {
        (branch.to_string(), format!("Push {branch}"))
    };
    let cancel = ui::btn(look, Kind::Default, "Cancel").on_press(turn(TurnMsg::PushCancel));
    let push = ui::btn(look, Kind::Primary, button).on_press(turn(TurnMsg::PushRun));
    framed(
        look,
        WIDTH,
        column![
            ui::t(look, Role::SectionTitle, "Push commit"),
            ui::t(
                look,
                Role::Body,
                format!("Push the new commit on {words} to its remote?")
            ),
            footer(push.into(), Some(cancel.into())),
        ]
        .spacing(ui::tokens::SP4),
    )
}

fn picker_dialog<'a>(look: &Look, picker: &Picker) -> Element<'a, Msg> {
    let title = format!("Checks after each reply in {}", picker.name);
    let mut body = column![
        ui::t(look, Role::SectionTitle, title),
        ui::t(
            look,
            Role::Secondary,
            "These run in the session's folder after any reply that changes files."
        ),
    ]
    .spacing(ui::tokens::SP3);
    match &picker.commands {
        None => body = body.push(ui::empty_line(look, "Reading the run commands.")),
        Some(commands) if commands.is_empty() => {
            body = body.push(ui::empty_line(
                look,
                "This project has no run commands yet. Add some from the Run panel in Files.",
            ));
        }
        Some(commands) => {
            let mut list = Column::new().spacing(ui::tokens::SP2);
            for (id, words) in commands {
                let id = id.clone();
                let checked = picker.picked.contains(&id);
                list = list.push(ui::check(look, words.clone(), checked, move |on| {
                    turn(TurnMsg::PickToggle(id.clone(), on))
                }));
            }
            body = body.push(ui::scroll_fit(look, list, LIST_HEIGHT));
        }
    }
    body = body.push(ui::check(
        look,
        "Send failures to the agent automatically, up to 2 times in a row",
        picker.auto_send,
        |on| turn(TurnMsg::PickAuto(on)),
    ));
    let cancel = ui::btn(look, Kind::Default, "Cancel").on_press(turn(TurnMsg::PickCancel));
    let save = ui::btn(look, Kind::Primary, "Save")
        .on_press_maybe(picker.commands.is_some().then(|| turn(TurnMsg::PickSave)));
    framed(
        look,
        WIDTH,
        body.push(footer(save.into(), Some(cancel.into()))),
    )
}
