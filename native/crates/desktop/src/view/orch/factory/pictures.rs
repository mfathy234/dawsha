//! What stands over the page: a picture shown large, and the question before a clean-up is dropped or an item removed.

use super::send;
use crate::app::factory::{Ask, FactoryMsg, Large, Pic};
use crate::app::{App, Msg};
use crate::orch::words::{self, GOAL_SHOWN};
use crate::ui::tokens::{SP4, SP6};
use crate::ui::{self, icons, IconSize, Ink, Kind, Look, Role, Verb};
use iced::widget::{column, row};
use iced::{Alignment, Element, Length};

const WIDE: f32 = 1040.0;
/// The dialog without its picture.
const AROUND: f32 = 200.0;

pub(in crate::view) fn layers<'a>(app: &'a App, look: &Look) -> Vec<Element<'a, Msg>> {
    let mut layers = Vec::new();
    if let Some(large) = &app.factory.large {
        layers.push(ui::dialog_layer(look, picture(app, look, large)));
    }
    if let Some(ask) = app
        .factory
        .ask
        .as_ref()
        .and_then(|a| question(app, look, a))
    {
        layers.push(ui::dialog_layer(look, ask));
    }
    layers
}

fn picture<'a>(app: &App, look: &Look, large: &Large) -> Element<'a, Msg> {
    let close = ui::icon_btn(
        look,
        icons::CLOSE,
        "Close",
        IconSize::Sm,
        false,
        Some(send(FactoryMsg::Picture(None))),
    );
    let head = row![
        ui::tc(look, Role::DialogTitle, Ink::Text, large.title.clone()).width(Length::Fill),
        close
    ]
    .align_y(Alignment::Center);
    let tall = (app.window.height - AROUND).clamp(160.0, 640.0);
    let held = match &large.picture {
        Pic::Ready(handle) => Some(handle.clone()),
        Pic::Loading | Pic::Missing => None,
    };
    let mut body = column![head, ui::factory::picture_large(look, held, tall)].spacing(SP4);
    match large.picture {
        Pic::Loading => body = body.push(ui::loading(look, "Reading the picture…")),
        Pic::Missing => {
            let gone = crate::system_words::on(
                "The picture is not on this PC any more.",
                "The picture is not on this Mac any more.",
            );
            body = body.push(ui::tc(look, Role::Body, Ink::Text3, gone));
        }
        Pic::Ready(_) => {}
    }
    ui::dialog_card(look, WIDE.min(app.window.width - 2.0 * SP6), body)
}

/// The confirmation, which names the item in its words and on its button.
fn question<'a>(app: &App, look: &Look, ask: &Ask) -> Option<Element<'a, Msg>> {
    let yes = send(FactoryMsg::Confirmed);
    let no = send(FactoryMsg::Cancel);
    Some(match ask {
        Ask::DropWeed { run, weed } => {
            let run = app.orch_run(run)?;
            let weed = run.weeds.iter().find(|w| w.id == *weed)?;
            let name = ui::shorten(&weed.title, 28);
            let words = format!(
                "“{}” stays out of the run's branch. Its commit is kept on the weeding branch.",
                words::cut(&weed.title, GOAL_SHOWN)
            );
            let buttons = vec![
                ui::btn(look, Kind::Default, "Cancel").on_press(no).into(),
                ui::btn(look, Kind::Danger, format!("Drop “{name}”"))
                    .on_press(yes)
                    .into(),
            ];
            ui::dialog_frame(
                look,
                "Drop this clean-up?",
                ui::tc(look, Role::Body, Ink::Text2, words).into(),
                buttons,
            )
        }
        Ask::RemoveItem(key) => {
            let item = app.inbox.items.iter().find(|item| item.key == *key)?;
            ui::confirm(
                look,
                Verb::Remove,
                "item",
                &words::cut(&item.title, GOAL_SHOWN),
                "leaves the inbox. The agent that added it is not told.",
                yes,
                no,
            )
        }
    })
}
