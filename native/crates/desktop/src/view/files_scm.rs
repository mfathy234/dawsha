//! The Files source control panel: the changed files to step through, then commit or discard.

use super::files_explorer;
use crate::app::{App, Msg};
use crate::files_ui::{FilesMsg, FilesState, ScmAction, ScmMenu, ScmState, ScmUi};
use crate::theme::Palette;
use crate::ui::{self, IconSize, Ink, Kind, Look, Role};
use dawsha_git::GitFileEntry;
use iced::widget::{column, container, row, Space};
use iced::{Element, Length};

#[path = "files_scm_dialogs.rs"]
mod files_scm_dialogs;
#[path = "files_scm_diff.rs"]
mod files_scm_diff;
#[path = "files_scm_review.rs"]
mod files_scm_review;
#[path = "files_scm_rows.rs"]
mod files_scm_rows;
pub(super) use files_scm_rows::{counts_of, letter};

pub(super) use files_scm_dialogs::{scm_dialog, switch_dialog};
pub(super) use files_scm_diff::changes;
use files_scm_rows::{counts, letter_ink, rows};

fn scm(message: ScmUi) -> Msg {
    Msg::Files(FilesMsg::Scm(message))
}

/// Draws the Files source control panel.
pub(super) fn source_control(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let state = &app.files.scm;
    let mut body = files_explorer::loc_head(&app.files, &look).push(ui::seam(&look));
    if let Some(notice) = &state.notice {
        body = body.push(notice_line(&look, notice));
    }
    body = body.push(files_scm_review::scope(&look, state));
    if state.panel.all {
        body = body.push(files_scm_review::all(app, &look));
        return panel(p, body);
    }
    let files = state.status.as_ref().map(|status| &status.info.files);
    let Some(files) = files.filter(|files| !files.is_empty()) else {
        if state.notice.is_none() || state.status.is_some() {
            let words = if state.busy {
                "Loading changes\u{2026}"
            } else {
                "Nothing to review. The agents have not changed any files yet."
            };
            body = body.push(
                container(ui::tc(&look, Role::Secondary, Ink::Text3, words))
                    .padding(ui::tokens::SP1),
            );
        }
        body = body.push(Space::new().height(Length::Fill));
        body = body.push(session(&app.files, &look));
        if let Some(comments) = files_scm_review::comments(app, &look) {
            body = body.push(comments);
        }
        return panel(p, body);
    };
    body = body.push(progress(&look, state, files));
    body = body.push(
        container(ui::scroll(
            &look,
            rows(&app.files, &look, files, app.window.width <= 1100.0),
        ))
        .height(Length::Fill),
    );
    body = body.push(session(&app.files, &look));
    if let Some(comments) = files_scm_review::comments(app, &look) {
        body = body.push(comments);
    }
    body = body.push(foot(app, &look, state, files));
    panel(p, body)
}

fn panel<'a>(p: Palette, body: iced::widget::Column<'a, Msg>) -> Element<'a, Msg> {
    ui::region(p.chrome, body.height(Length::Fill))
        .padding(ui::tokens::SP2)
        .height(Length::Fill)
        .into()
}

fn notice_line<'a>(look: &Look, notice: &str) -> Element<'a, Msg> {
    let failed = ![
        "Saved",
        "Replaced",
        "Committed",
        "Added",
        "This folder",
        "Save ",
    ]
    .iter()
    .any(|calm| notice.starts_with(calm));
    let ink = if failed { Ink::Danger } else { Ink::Text2 };
    row![
        container(ui::tc(look, Role::Secondary, ink, notice.to_string())).width(Length::Fill),
        ui::icon_btn(
            look,
            ui::icons::CLOSE_SMALL,
            "Dismiss",
            IconSize::Sm,
            false,
            Some(scm(ScmUi::Dismiss)),
        ),
    ]
    .spacing(ui::tokens::SP1)
    .padding([0.0, ui::tokens::SP1])
    .into()
}

fn progress<'a>(look: &Look, state: &ScmState, files: &[GitFileEntry]) -> Element<'a, Msg> {
    let total = files.len();
    let done = files
        .iter()
        .filter(|file| state.panel.viewed.contains(&file.path))
        .count();
    let meter = ui::bar(
        look,
        Some(done as f32 / total.max(1) as f32),
        ui::BarSize::Sm,
        ui::Level::Normal,
        false,
    );
    let step = |icon, tip: &'static str, forward| {
        ui::icon_btn(
            look,
            icon,
            tip,
            IconSize::Md,
            false,
            Some(scm(ScmUi::Step(forward))),
        )
    };
    row![
        column![
            ui::tc(
                look,
                Role::Secondary,
                Ink::Text3,
                format!("{done} of {total} viewed")
            ),
            meter,
        ]
        .spacing(ui::tokens::SP2)
        .width(Length::Fill)
        .padding(ui::tokens::SP1),
        step(ui::icons::CHEVRON_UP, "Previous file", false),
        step(ui::icons::CHEVRON_DOWN, "Next file", true),
    ]
    .spacing(ui::tokens::SP1)
    .into()
}

/// What this session changed since it started, folded under its own heading.
fn session<'a>(state: &'a FilesState, look: &Look) -> Element<'a, Msg> {
    let Some(files) = state
        .scm
        .since_status
        .as_ref()
        .map(|status| &status.info.files)
        .filter(|files| !files.is_empty())
    else {
        return Space::new().into();
    };
    let folded = state.scm.panel.session_folded;
    let chevron = if folded {
        ui::icons::CHEVRON_RIGHT
    } else {
        ui::icons::CHEVRON_DOWN
    };
    let head = ui::list_row(look, "Changed this session")
        .lead(ui::Lead::Element(ui::icon_ink(
            look,
            chevron,
            14.0,
            Ink::Text3,
        )))
        .compact()
        .trailing(ui::counter(look, ui::Tone::Muted, files.len().to_string()))
        .on_press(scm(ScmUi::SessionFold));
    let mut list = column![].spacing(2);
    for file in files {
        let (folder, name) = file.path.rsplit_once('/').unwrap_or(("", &file.path));
        list = list.push(ui::file_row(
            look,
            ui::FileRow {
                lead: ui::file_mark(look, &file.path),
                name: name.to_string(),
                folder: folder.to_string(),
                trailing: counts(look, file),
                selected: state.scm.since_selected.as_deref() == Some(file.path.as_str()),
                on_press: Msg::Files(FilesMsg::ScmSinceSelect(file.path.clone())),
                on_right_press: None,
            },
        ));
    }
    let mut body = column![ui::seam(look), head].spacing(ui::tokens::SP1);
    if !folded {
        body = body.push(if files.len() > 4 {
            Element::from(container(ui::scroll(look, list)).height(Length::Fixed(120.0)))
        } else {
            list.into()
        });
    }
    body.into()
}

fn foot<'a>(app: &App, look: &Look, state: &ScmState, files: &[GitFileEntry]) -> Element<'a, Msg> {
    let current = state
        .selected
        .as_ref()
        .filter(|path| files.iter().any(|file| &&file.path == path))
        .cloned();
    let more = ui::icon_btn(
        look,
        ui::icons::MORE,
        "More review actions",
        IconSize::Md,
        false,
        Some(scm(ScmUi::Menu(ScmMenu::More(current.clone())))),
    );
    let commit = ui::btn(look, Kind::Default, "Commit\u{2026}")
        .size(ui::Size::Sm)
        .on_press(scm(ScmUi::CommitOpen));
    let discard = ui::btn(look, Kind::DangerQuiet, "Discard\u{2026}")
        .size(ui::Size::Sm)
        .on_press_maybe(
            current.map(|path| Msg::Files(FilesMsg::ScmAction(ScmAction::Discard(path)))),
        );
    let first = row![files_scm_review::note_toggle(look), more]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center);
    let second = row![discard, Space::new().width(Length::Fill), commit]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center);
    let mut foot = column![ui::seam(look)].spacing(ui::tokens::SP2);
    if let Some(send) = files_scm_review::send_note(app, look) {
        foot = foot.push(send);
    }
    foot.push(first).push(second).into()
}
