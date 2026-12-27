//! The chat's message actions, the edit box, the lines a rewind leaves and the dialogs of rewind and try another way.

use crate::app::turns::{RewindMsg, Row, TurnMsg};
use crate::app::{App, Msg};
use crate::pane::Kind;
use crate::rewind_plan::{files_word, time_label};
use crate::theme::Palette;
use crate::turns_state::{Edit, RestoreAsk, TryDialog};
use crate::ui::{self, chat_rows, Ink, Look, Role};
use iced::alignment::Alignment;
use iced::widget::{center_x, column, container, row, Column, Space};
use iced::{Element, Length};

const ASK_WIDTH: f32 = 480.0;
const TRY_WIDTH: f32 = 500.0;
const LIST_HEIGHT: f32 = 240.0;
const NO_SNAPSHOT: &str = "No snapshot to go back to. Messages sent from this chat get one.";

fn act(message: RewindMsg) -> Msg {
    Msg::Turn(TurnMsg::Rewind(message))
}

fn text_action(
    look: &Look,
    label: &'static str,
    message: Option<RewindMsg>,
) -> Element<'static, Msg> {
    chat_rows::text_action(look, label, message.map(act))
}

/// The quiet row under a message you sent: time, Edit, Rewind to here, Try another way, Copy.
pub(super) fn actions(
    app: &App,
    look: &Look,
    id: &str,
    at: Option<i64>,
    text: &str,
) -> Element<'static, Msg> {
    let snapshot = app.turns.rewind.refs.contains_key(id);
    let working = app.chat.active_session().is_some_and(|session| {
        app.panes.iter().any(|pane| {
            pane.snapshot.session == session
                && pane.activity == Some(dawsha_status::rules::RuleState::Working)
        })
    });
    let idle = snapshot && !working;
    let mut bar = row![].spacing(ui::tokens::SP3).align_y(Alignment::Center);
    if let Some(time) = time_label(at) {
        bar = bar.push(ui::line(look, Role::Caption, Ink::Text3, time));
    }
    if !id.is_empty() {
        bar = bar
            .push(text_action(
                look,
                "Edit",
                idle.then(|| RewindMsg::Edit(id.to_string())),
            ))
            .push(text_action(
                look,
                "Rewind to here",
                idle.then(|| RewindMsg::Ask(id.to_string())),
            ))
            .push(text_action(
                look,
                "Try another way",
                snapshot.then(|| RewindMsg::Try(id.to_string())),
            ));
    }
    bar = bar.push(text_action(
        look,
        "Copy",
        Some(RewindMsg::Copy(text.to_string())),
    ));
    if !snapshot && !id.is_empty() {
        ui::tip_on(look, bar, NO_SNAPSHOT.to_string())
    } else {
        bar.into()
    }
}

/// The bubble turned into a text box in place.
pub(super) fn edit_box<'a>(look: &Look, edit: &'a Edit) -> Element<'a, Msg> {
    let count = edit.paths.len();
    let note = if count == 0 {
        "No files to put back. Sends the new text".to_string()
    } else {
        format!(
            "Puts back {} this and later replies changed, then sends",
            files_word(count)
        )
    };
    let empty = edit.content.text().trim().is_empty();
    let foot = row![
        container(ui::t(look, Role::Caption, note)).width(Length::Fill),
        ui::btn(look, ui::Kind::Default, "Cancel")
            .size(ui::Size::Sm)
            .on_press(act(RewindMsg::EditCancel)),
        ui::btn(look, ui::Kind::Primary, "Send")
            .size(ui::Size::Sm)
            .on_press_maybe((!empty).then(|| act(RewindMsg::EditSend))),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center);
    let boxed = column![
        ui::field::send_box(
            look,
            &edit.content,
            "rewind-prompt",
            |action| act(RewindMsg::EditText(action)),
            act(RewindMsg::EditSend),
            72.0
        ),
        foot,
    ]
    .spacing(ui::tokens::SP2);
    row![
        Space::new().width(Length::FillPortion(18)),
        container(boxed).width(Length::FillPortion(82)),
    ]
    .into()
}

/// "Rewound to 10:42 · 2 files put back", with a way back.
pub(super) fn mark_line(look: &Look, at: Option<i64>, count: usize) -> Element<'static, Msg> {
    let when = time_label(at).unwrap_or_else(|| "before that message".to_string());
    row![
        ui::seam(look),
        ui::t(
            look,
            Role::Caption,
            format!("Rewound to {when} · {} put back", files_word(count))
        ),
        text_action(look, "Undo rewind", Some(RewindMsg::Redo)),
        ui::seam(look),
    ]
    .spacing(ui::tokens::SP3)
    .align_y(Alignment::Center)
    .into()
}

/// The line at the top of a session started with "Try another way".
pub(super) fn tried_line(app: &App, look: &Look) -> Option<Element<'static, Msg>> {
    let session = app.chat.active_session()?;
    let tried = app
        .turns
        .rewind
        .naming
        .iter()
        .find(|tried| tried.session == Some(session))?;
    let time = time_label(tried.at).map_or(String::new(), |time| format!(" at {time}"));
    let words = format!("Tried from “{}”{time} · ", tried.title);
    let compare = ui::btn(
        look,
        ui::Kind::Ghost,
        format!("Compare with try {}", tried.number - 1),
    )
    .size(ui::Size::Xs)
    .on_press(Msg::Compare(crate::app::compare::CompareMsg::Open));
    Some(
        center_x(row![ui::t(look, Role::Caption, words), compare].align_y(Alignment::Center))
            .into(),
    )
}

fn file_row(look: &Look, row_: &Row, folder: &str, kept: bool) -> Element<'static, Msg> {
    let plain = row_.file.path.replace('\\', "/");
    let base = format!("{}/", folder.replace('\\', "/").trim_end_matches('/'));
    let shown = plain
        .get(..base.len())
        .filter(|head| head.eq_ignore_ascii_case(&base))
        .and_then(|_| plain.get(base.len()..))
        .unwrap_or(&plain)
        .to_string();
    let trailing: Element<'static, Msg> = if row_.is_new {
        ui::t(look, Role::Caption, "new, will be deleted").into()
    } else if kept {
        ui::t(look, Role::Caption, "changed since, kept").into()
    } else {
        super::merge_back::counts(look, row_.file.added, row_.file.removed)
    };
    super::merge_back::file_line(look, &shown, trailing)
}

fn file_list(look: &Look, rows: &[Row], folder: &str, kept: bool) -> Element<'static, Msg> {
    let mut list = Column::new().spacing(ui::tokens::SP2);
    for item in rows {
        list = list.push(file_row(look, item, folder, kept));
    }
    ui::inset(
        look,
        ui::InsetFill::Well,
        ui::scroll_fit(look, list, LIST_HEIGHT),
    )
    .padding([ui::tokens::SP2, ui::tokens::SP3])
    .width(Length::Fill)
    .into()
}

fn ask_view<'a>(look: &Look, ask: &RestoreAsk) -> Element<'a, Msg> {
    let mut body = column![
        ui::t(look, Role::DialogTitle, ask.title.clone()),
        ui::tc(look, Role::Body, Ink::Text2, ask.body.clone()),
    ]
    .spacing(ui::tokens::SP3);
    if !ask.put.is_empty() {
        body = body.push(file_list(look, &ask.put, &ask.folder, false));
    }
    if !ask.kept.is_empty() {
        body = body
            .push(ui::t(look, Role::Caption, "Changed since, kept"))
            .push(file_list(look, &ask.kept, &ask.folder, true));
    }
    let actions = row![
        Space::new().width(Length::Fill),
        ui::btn(look, ui::Kind::Default, "Cancel").on_press(act(RewindMsg::Cancel)),
        ui::btn(look, ui::Kind::Primary, ask.button.clone()).on_press(act(RewindMsg::Confirm)),
    ]
    .spacing(ui::tokens::SP2);
    ui::dialog_card(look, ASK_WIDTH, body.push(actions))
}

fn try_view<'a>(look: &Look, dialog: &'a TryDialog) -> Element<'a, Msg> {
    let tabs = [Kind::Claude, Kind::Codex, Kind::Antigravity]
        .into_iter()
        .map(|kind| {
            ui::segment(
                kind.label(),
                dialog.agent == kind,
                act(RewindMsg::TryAgent(kind)),
            )
        })
        .collect();
    let when = time_label(dialog.at).map_or("before that message".to_string(), |time| {
        format!("at {time}")
    });
    let toggle = (!dialog.busy)
        .then(|| Box::new(|on| act(RewindMsg::TryBring(on))) as Box<dyn Fn(bool) -> Msg>);
    let mut body = column![
        ui::t(
            look,
            Role::DialogTitle,
            format!("Try another way from “{}”", dialog.heading)
        ),
        ui::tc(
            look,
            Role::Body,
            Ink::Text2,
            format!("A new session starts in its own worktree, with the files as they were {when}. This session keeps going untouched.")
        ),
        ui::segmented(look, ui::SegStyle::Quiet, false, tabs),
        column![
            ui::t(look, Role::Label, "Message"),
            ui::text_box(
                look,
                &dialog.content,
                |action| act(RewindMsg::TryText(action)),
                92.0
            ),
        ]
        .spacing(ui::tokens::SP1),
        ui::check_maybe(
            look,
            "Bring the conversation up to this message",
            dialog.bring,
            toggle
        ),
    ]
    .spacing(ui::tokens::SP3);
    if let Some(error) = &dialog.error {
        body = body.push(ui::callout(look, ui::Severity::Error, error.clone(), None));
    }
    let actions = row![
        Space::new().width(Length::Fill),
        ui::btn(look, ui::Kind::Ghost, "Cancel")
            .on_press_maybe((!dialog.busy).then(|| act(RewindMsg::TryCancel))),
        ui::btn(
            look,
            ui::Kind::Primary,
            format!("Start try {}", dialog.number)
        )
        .on_press_maybe((!dialog.busy).then(|| act(RewindMsg::TryStart))),
    ]
    .spacing(ui::tokens::SP2);
    ui::dialog_card(look, TRY_WIDTH, body.push(actions))
}

pub(super) fn layers(app: &App, p: Palette) -> Vec<Element<'_, Msg>> {
    let look = Look::new(p);
    let state = &app.turns.rewind;
    let mut layers = Vec::new();
    if let Some(dialog) = &state.try_again {
        layers.push(ui::dialog_layer(&look, try_view(&look, dialog)));
    }
    if let Some(ask) = &state.ask {
        layers.push(ui::dialog_layer(&look, ask_view(&look, ask)));
    }
    if let Some((words, redo)) = &state.undone {
        let mut actions = Vec::new();
        if redo.is_some() {
            actions.push(
                ui::btn(&look, ui::Kind::Ghost, "Redo")
                    .size(ui::Size::Sm)
                    .on_press(act(RewindMsg::UndoRedo))
                    .into(),
            );
        }
        layers.push(ui::toast(
            &look,
            ui::Severity::Info,
            words.clone(),
            actions,
            act(RewindMsg::DismissUndo),
        ));
    }
    layers
}
