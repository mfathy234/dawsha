//! The commit box of a reply card.

use crate::app::turns::TurnMsg;
use crate::app::Msg;
use crate::turns_state::{CardKey, CommitForm};
use crate::ui::{self, Ink, Kind, Look, Role, Size};
use iced::widget::{column, container, row, Column};
use iced::{Element, Length};

fn turn(message: TurnMsg) -> Msg {
    Msg::Turn(message)
}

pub(super) fn commit_box(look: &Look, key: &CardKey, form: &CommitForm) -> Element<'static, Msg> {
    let typed = key.clone();
    let message = ui::field(look, "Commit message", form.message.clone())
        .mono()
        .bare()
        .on_input(move |text| turn(TurnMsg::CommitMessage(typed.clone(), text)));
    let mut files = Column::new().spacing(2);
    for file in &form.files {
        let (key, path) = (key.clone(), file.path.clone());
        let label = if file.other {
            format!("{path} (edited since this reply)")
        } else {
            path.clone()
        };
        files = files.push(ui::check(look, label, file.ticked, move |on| {
            turn(TurnMsg::CommitTick(key.clone(), path.clone(), on))
        }));
    }
    let count = form.files.iter().filter(|file| file.ticked).count();
    let note = if count == 0 {
        "Tick a file to commit.".to_string()
    } else {
        commit_note(count, &form.branch, form.others + form.files.len() - count)
    };
    let mut body = column![message, files].spacing(ui::tokens::SP2);
    if let Some(error) = &form.error {
        body = body.push(ui::tc(look, Role::Secondary, Ink::Danger, error.clone()));
    }
    let ready = !form.busy && count > 0 && !form.message.trim().is_empty();
    let label = if form.busy {
        "Committing…".to_string()
    } else {
        format!("Commit {count} file{}", if count == 1 { "" } else { "s" })
    };
    let cancel = ui::btn(look, Kind::Default, "Cancel")
        .size(Size::Sm)
        .on_press_maybe((!form.busy).then(|| turn(TurnMsg::CommitCancel(key.clone()))));
    let commit = ui::btn(look, Kind::Primary, label)
        .size(Size::Sm)
        .on_press_maybe(ready.then(|| turn(TurnMsg::CommitRun(key.clone()))));
    body.push(
        row![
            container(ui::t(look, Role::Caption, note)).width(Length::Fill),
            cancel,
            commit,
        ]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center),
    )
    .into()
}

/// "Commits these 2 files on main. 3 other changed files stay uncommitted."
fn commit_note(count: usize, branch: &str, others: usize) -> String {
    let what = if count == 1 {
        "this file".to_string()
    } else {
        format!("these {count} files")
    };
    let place = if branch.is_empty() {
        String::new()
    } else {
        format!(" on {branch}")
    };
    let rest = match others {
        0 => String::new(),
        1 => " 1 other changed file stays uncommitted.".into(),
        n => format!(" {n} other changed files stay uncommitted."),
    };
    format!("Commits {what}{place}.{rest}")
}
