//! The setup guide of a first start: a project folder, the agents and a first session.

use super::home_marks::agent_mark;
use crate::app::settings_screen::SettingsMsg;
use crate::app::settings_typed::{MoreMsg, STARTERS};
use crate::app::start_flow::StartMsg;
use crate::app::start_new::AGENTS;
use crate::app::start_relay::version_name;
use crate::app::{App, Msg};
use crate::data_import::ImportMsg;
use crate::pane::Kind;
use crate::theme::Palette;
use crate::ui::start_kit::cover;
use crate::ui::tokens::{ICON_MD, SP1, SP2, SP3, SP4, SP6};
use crate::ui::{self, icons, Ink, Look, Role, Size};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, opaque, row, Column, Space};
use iced::{Element, Length};

const WIDTH: f32 = 560.0;
const NUMBER: f32 = 20.0;

fn send(message: MoreMsg) -> Msg {
    Msg::SettingsScreen(SettingsMsg::More(message))
}

/// The launcher that starts `kind`.
fn launcher(kind: Kind) -> usize {
    crate::app::LAUNCHERS
        .iter()
        .position(|(known, ..)| *known == kind)
        .unwrap_or(1)
}

fn step<'a>(
    look: &Look,
    number: &'static str,
    title: &'static str,
    hint: &'static str,
    done: bool,
    locked: bool,
    body: Element<'a, Msg>,
) -> Element<'a, Msg> {
    let mark: Element<'a, Msg> = if done {
        ui::icon_ink(look, icons::CHECK, ICON_MD, Ink::Accent)
    } else {
        ui::line(look, Role::Label, Ink::Text3, number).into()
    };
    let ink = if locked { Ink::Text3 } else { Ink::Text };
    let words = column![
        ui::line(look, Role::Label, ink, title),
        ui::tc(look, Role::Secondary, Ink::Text3, hint),
        body,
    ]
    .spacing(SP1);
    row![
        container(mark).width(Length::Fixed(NUMBER)),
        words.width(Length::Fill)
    ]
    .spacing(SP2)
    .into()
}

fn project<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let Some(folder) = app.settings.folder.clone() else {
        return ui::btn(look, ui::Kind::Primary, "Add project")
            .size(Size::Sm)
            .on_press(Msg::PickFolder)
            .into();
    };
    let name = std::path::Path::new(&folder)
        .file_name()
        .map_or_else(|| folder.clone(), |n| n.to_string_lossy().into_owned());
    row![
        column![
            ui::line(look, Role::Label, Ink::Text, ui::fit_text(&name, 40)),
            ui::line(look, Role::MonoSm, Ink::Text3, ui::fit_text(&folder, 52)),
        ]
        .width(Length::Fill),
        ui::btn(look, ui::Kind::Ghost, "Add another")
            .size(Size::Sm)
            .on_press(Msg::PickFolder),
    ]
    .align_y(Vertical::Center)
    .into()
}

fn installed(app: &App, kind: Kind) -> Option<String> {
    app.agent_versions
        .rows
        .iter()
        .find(|row| row.name == version_name(kind))
        .and_then(|row| row.installed.clone())
}

fn agents<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    if app.agent_versions.rows.is_empty() {
        let words = if app.agent_versions.checking {
            "Checking installed agents…"
        } else {
            "Installed agents could not be checked."
        };
        return ui::t(look, Role::Secondary, words).into();
    }
    let mut list = column![].spacing(SP2);
    for kind in AGENTS {
        let trailing: Element<'a, Msg> = match installed(app, kind) {
            Some(version) => row![
                ui::icon_ink(look, icons::CHECK, ICON_MD, Ink::Done),
                ui::line(
                    look,
                    Role::Secondary,
                    Ink::Text2,
                    format!("Ready {version}")
                ),
            ]
            .spacing(SP1)
            .align_y(Vertical::Center)
            .into(),
            None => ui::btn(look, ui::Kind::Default, "Install")
                .size(Size::Sm)
                .on_press(Msg::StartUi(StartMsg::Install(version_name(kind))))
                .into(),
        };
        list = list.push(
            row![
                agent_mark(look, kind, app.settings.theme),
                container(ui::line(look, Role::Body, Ink::Text, kind.label())).width(Length::Fill),
                trailing,
            ]
            .spacing(SP2)
            .align_y(Vertical::Center),
        );
    }
    list.into()
}

fn first_session<'a>(app: &App, look: &Look, starter: Option<usize>) -> Element<'a, Msg> {
    let ready = app.settings.folder.is_some();
    let kind = AGENTS
        .into_iter()
        .find(|kind| installed(app, *kind).is_some())
        .unwrap_or(Kind::Claude);
    let mut chips = row![].spacing(SP2);
    for (at, (label, _)) in STARTERS.iter().enumerate() {
        let picked = starter == Some(at);
        let chip = ui::btn(look, ui::Kind::Default, *label).size(Size::Sm);
        let chip = if picked {
            chip.icon(icons::CHECK)
        } else {
            chip
        };
        chips = chips.push(
            chip.on_press_maybe(ready.then(|| send(MoreMsg::Guide(Some((!picked).then_some(at)))))),
        );
    }
    let label = app
        .settings
        .folder
        .as_deref()
        .and_then(|folder| std::path::Path::new(folder).file_name())
        .map_or("Start a session".to_string(), |name| {
            format!(
                "Start {} in {}",
                kind.label(),
                ui::fit_text(&name.to_string_lossy(), 24)
            )
        });
    let go = ui::btn(look, ui::Kind::Primary, label).on_press_maybe(
        (ready && app.link.is_some()).then(|| send(MoreMsg::StartFirst(launcher(kind)))),
    );
    column![chips.wrap(), go].spacing(SP3).into()
}

pub(super) fn setup_guide(app: &App, starter: Option<usize>, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let added = app.settings.folder.is_some();
    let some_agent = AGENTS
        .into_iter()
        .any(|kind| installed(app, kind).is_some());
    let progress = format!("{} of 3", u8::from(added) + u8::from(some_agent));
    let head = row![
        container(ui::t(&look, Role::DialogTitle, "Set up Dawsha")).width(Length::Fill),
        ui::line(&look, Role::Secondary, Ink::Text3, progress),
        ui::icon_btn(
            &look,
            icons::CLOSE,
            "Close",
            ui::IconSize::Sm,
            false,
            Some(send(MoreMsg::Guide(None)))
        ),
    ]
    .spacing(SP2)
    .align_y(Vertical::Center);
    let start_hint = if added {
        "Pick a prompt to type for you, or start empty."
    } else {
        "Add a project first."
    };
    let tip = row![
        ui::line(&look, Role::Secondary, Ink::Text3, "Tip: run "),
        ui::line(
            &look,
            Role::MonoSm,
            Ink::Accent,
            format!("{} .", crate::cli_path::COMMAND)
        ),
        ui::line(
            &look,
            Role::Secondary,
            Ink::Text3,
            " in any folder to open it here."
        ),
    ]
    .align_y(Vertical::Center);
    // Only where the command really answers in a terminal.
    let tip = (app.cli_on_path == Some(true)).then_some(tip);
    let close = ui::btn(
        &look,
        if added {
            ui::Kind::Primary
        } else {
            ui::Kind::Ghost
        },
        if added { "Done" } else { "Skip" },
    )
    .on_press(send(MoreMsg::Guide(None)));
    let body = column![
        head,
        step(
            &look,
            "1",
            "Add a project",
            "Pick a folder. Sessions you start open inside it.",
            added,
            false,
            project(app, &look)
        ),
        step(
            &look,
            "2",
            "Your agents",
            "Dawsha runs the agent CLIs you already use.",
            some_agent,
            false,
            agents(app, &look)
        ),
        step(
            &look,
            "3",
            "Start your first session",
            start_hint,
            false,
            !added,
            first_session(app, &look, starter)
        ),
        ui::btn(
            &look,
            ui::Kind::Default,
            "Bring everything over from Dawsha 1"
        )
        .size(Size::Sm)
        .on_press(Msg::DataImport(Box::new(ImportMsg::Open))),
        Column::new()
            .push(tip)
            .push(ui::tc(
                &look,
                Role::Secondary,
                Ink::Text3,
                "Everything stays on this computer. Nothing is sent anywhere."
            ))
            .spacing(SP1),
        row![Space::new().width(Length::Fill), close],
    ]
    .spacing(SP4);
    let card = ui::dialog_card(&look, WIDTH, body);
    crate::ui::focus::layer(opaque(
        cover(&look, ui::scroll_fit(&look, card, 760.0))
            .padding(SP6)
            .align_x(Horizontal::Center)
            .align_y(Vertical::Center),
    ))
}
