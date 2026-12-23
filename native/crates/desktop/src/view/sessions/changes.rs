//! The Side panel's Changes tab: the totals, the two ways on, and one row for each changed file.

use super::send;
use crate::app::sessions::SessionsMsg;
use crate::app::turns::TurnMsg;
use crate::app::{App, Msg, PaneGitStatus};
use crate::pane::Pane;
use crate::ui::{self, Ink, Kind, Look, Role};
use crate::view::files_scm::{counts_of, letter};
use dawsha_git::GitFileEntry;
use iced::widget::{column, container, row, Column};
use iced::{Element, Length};

/// How many files are listed before "Show all".
const LISTED: usize = 60;
/// The room of the status letter, so the names line up.
const LETTER: f32 = 14.0;

pub(super) fn changes<'a>(app: &'a App, pane: &'a Pane, look: &Look) -> Element<'a, Msg> {
    let status = match super::panel::status(app, pane) {
        Some(PaneGitStatus::Ready(status)) => status,
        Some(PaneGitStatus::Failed(error)) => {
            return ui::tc(look, Role::Secondary, Ink::Danger, error.clone()).into()
        }
        Some(PaneGitStatus::NotRepository) => {
            return ui::empty_line(look, "This folder is not a Git repository.")
        }
        None => return ui::empty_line(look, "Reading the folder's changes."),
    };
    let files = &status.info.files;
    if files.is_empty() {
        return super::panel::nothing(
            look,
            "No changes yet.",
            "Files a reply changes show up here.",
        );
    }
    let count = files.len();
    let added: u64 = files.iter().filter_map(|file| file.added).sum();
    let removed: u64 = files.iter().filter_map(|file| file.removed).sum();
    let plural = if count == 1 { "file" } else { "files" };
    let line = row![
        ui::tc(
            look,
            Role::Body,
            Ink::Text,
            format!("{count} {plural} changed in this session")
        ),
        // The two totals wrap together, never one of them alone.
        row![
            ui::tc(look, Role::Body, Ink::Done, format!("+{added}")),
            ui::tc(look, Role::Body, Ink::Danger, format!("−{removed}")),
        ]
        .spacing(ui::tokens::SP2),
    ]
    .spacing(ui::tokens::SP2);
    let folder = pane
        .launch
        .as_ref()
        .map_or_else(String::new, |launch| launch.cwd.clone());
    let actions = row![
        ui::btn(look, Kind::Default, "Review changes")
            .size(ui::Size::Sm)
            .on_press(Msg::Turn(TurnMsg::Review(folder.clone()))),
        ui::btn(look, Kind::Default, "Open in Files")
            .size(ui::Size::Sm)
            .on_press(Msg::OpenPaneGit(app.focused)),
    ]
    .spacing(ui::tokens::SP2);
    let session = pane.snapshot.session.0;
    let shown = if app.sessions.all_changes == Some(session) {
        count
    } else {
        LISTED.min(count)
    };
    let mut list = Column::new().spacing(2);
    for file in &files[..shown] {
        list = list.push(file_row(look, &folder, file));
    }
    if shown < count {
        list = list.push(
            ui::btn(look, Kind::Ghost, format!("Show all {count}"))
                .size(ui::Size::Sm)
                .on_press(send(SessionsMsg::AllChanges(session))),
        );
    }
    column![line.wrap(), actions, list]
        .spacing(ui::tokens::SP3)
        .into()
}

/// One changed file: its letter, name, quiet folder and line counts. A click opens its diff in Files.
fn file_row<'a>(look: &Look, root: &str, file: &GitFileEntry) -> Element<'a, Msg> {
    let (code, ink) = letter(file);
    let path = file.path.as_str();
    let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
    let trailing: Option<Element<'a, Msg>> = if file.untracked {
        let mut words =
            row![ui::tc(look, Role::Caption, Ink::Text3, "new")].spacing(ui::tokens::SP1);
        if let Some(added) = file.added {
            words = words.push(ui::tc(
                look,
                Role::Caption,
                Ink::Accent,
                format!("+{added}"),
            ));
        }
        Some(words.into())
    } else if file.added.is_some() || file.removed.is_some() {
        Some(counts_of(
            look,
            file.added.unwrap_or(0),
            file.removed.unwrap_or(0),
        ))
    } else {
        None
    };
    ui::file_row(
        look,
        ui::FileRow {
            lead: container(ui::tc(look, Role::Caption, ink, code.to_string()))
                .width(Length::Fixed(LETTER))
                .into(),
            name: name.to_owned(),
            folder: ui::isolate(parent),
            trailing,
            selected: false,
            on_press: send(SessionsMsg::ChangedFile(root.to_owned(), file.path.clone())),
            on_right_press: None,
        },
    )
}
