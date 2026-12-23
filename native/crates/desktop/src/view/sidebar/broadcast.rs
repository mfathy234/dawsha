//! The "Send to several sessions" dialog.

use super::rows::send;
use crate::app::broadcast::{note_for, targets, BroadcastMsg, Pick, Plan, Target, MESSAGE_ID};
use crate::app::sidebar::SidebarMsg;
use crate::app::{App, Msg};
use crate::ui::{self, Ink, Kind, Look, Role, Size};
use iced::widget::{column, container, row, Row, Space};
use iced::{Alignment, Element, Length};

const MESSAGE_HEIGHT: f32 = 72.0;
const LIST_HEIGHT: f32 = 280.0;
const ROW: f32 = 34.0;
/// The released app's width: the picks and their count need one line.
const WIDTH: f32 = 560.0;
/// The state words at the end of a row, so the columns before them line up.
const STATE: f32 = 170.0;
/// Projects offered as quick picks; more would not fit on the line.
const PICKS: usize = 2;

fn msg(msg: BroadcastMsg) -> Msg {
    send(SidebarMsg::Broadcast(msg))
}

fn target_row<'a>(look: &Look, target: Target, picked: bool) -> Element<'a, Msg> {
    let skip = target.plan() == Plan::Skip;
    let id = target.session;
    let toggle: Option<Box<dyn Fn(bool) -> Msg>> =
        (!skip).then(|| Box::new(move |on| msg(BroadcastMsg::Toggle(id, on))) as _);
    let ink = if skip { Ink::Text3 } else { Ink::Text };
    row![
        ui::check_maybe(look, "", picked, toggle),
        container(ui::fit_line(look, Role::Body, ink, target.name.clone()))
            .width(Length::FillPortion(3))
            .clip(true),
        container(ui::fit_line(
            look,
            Role::Caption,
            Ink::Text3,
            target.project.clone()
        ))
        .width(Length::FillPortion(2))
        .clip(true),
        container(ui::line(
            look,
            Role::Caption,
            Ink::Text3,
            note_for(target.kind, target.state)
        ))
        .align_right(Length::Fixed(STATE)),
    ]
    .spacing(ui::tokens::SP2)
    .height(Length::Fixed(ROW))
    .align_y(Alignment::Center)
    .into()
}

pub(super) fn layer<'a>(app: &'a App, look: &Look) -> Option<Element<'a, Msg>> {
    let dialog = app.sidebar.broadcast.dialog.as_ref()?;
    let targets = targets(app);
    let total = targets
        .iter()
        .filter(|t| t.plan() != Plan::Skip && dialog.picked.contains(&t.session))
        .count();
    let chip = |label: String, pick: Pick| -> Element<'a, Msg> {
        ui::btn(look, Kind::Default, label)
            .size(Size::Sm)
            .on_press(msg(BroadcastMsg::Pick(pick)))
            .into()
    };
    let mut picks = Row::new()
        .spacing(ui::tokens::SP1)
        .align_y(Alignment::Center)
        .push(chip("Idle sessions".to_owned(), Pick::Idle));
    let mut seen: Vec<&str> = Vec::new();
    for target in &targets {
        if seen.len() < PICKS && !seen.contains(&target.project_id.as_str()) {
            seen.push(&target.project_id);
            picks = picks.push(chip(
                ui::fit_text(&target.project, 12),
                Pick::Project(target.project_id.clone()),
            ));
        }
    }
    picks = picks
        .push(chip("All".to_owned(), Pick::All))
        .push(Space::new().width(Length::Fill))
        .push(ui::line(
            look,
            Role::Caption,
            Ink::Text3,
            format!("{total} of {} selected", targets.len()),
        ));
    let height = (targets.len() as f32 * ROW).min(LIST_HEIGHT);
    let rows = column(targets.into_iter().map(|target| {
        let picked = dialog.picked.contains(&target.session);
        target_row(look, target, picked)
    }))
    .width(Length::Fill);
    let body = column![
        ui::line(look, Role::Secondary, Ink::Text2, "Message"),
        ui::message_box(
            look,
            &dialog.message,
            MESSAGE_ID,
            "What should they do?",
            |action| msg(BroadcastMsg::Edit(action)),
            MESSAGE_HEIGHT,
        ),
        picks,
        container(ui::scroll(look, rows)).height(Length::Fixed(height)),
        ui::tc(
            look,
            Role::Caption,
            Ink::Text3,
            "A working session gets the message when it finishes, never in the middle of a turn. A session waiting on a question is skipped."
        ),
    ]
    .spacing(ui::tokens::SP2);
    let words = if total == 1 {
        "Send to 1 session".to_owned()
    } else {
        format!("Send to {total} sessions")
    };
    let ready = total > 0 && !dialog.message.text().trim().is_empty();
    let actions = vec![
        ui::btn(look, Kind::Ghost, "Cancel")
            .on_press(send(SidebarMsg::Cancel))
            .into(),
        ui::btn(look, Kind::Primary, words)
            .on_press_maybe(ready.then(|| msg(BroadcastMsg::Send)))
            .into(),
    ];
    let frame = ui::dialog::dialog_frame_sized(
        look,
        "Send to several sessions",
        body.into(),
        actions,
        WIDTH,
    );
    Some(ui::dialog::dialog_layer(look, frame))
}
