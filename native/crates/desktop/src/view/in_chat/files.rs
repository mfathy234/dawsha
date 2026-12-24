//! The Files card: the files the session read or changed, as a tree under its folder.

use super::{card, empty};
use crate::app::Msg;
use crate::chat_files::{Row, Shown, PAGE};
use crate::panel::{ChatCard, FileFilter, InChatMsg, RowAction, SessionState};
use crate::ui::{self, icons, Lead, Look, Tone};
use dawsha_agents::inventory::FileTouch;
use iced::widget::{container, responsive, Column};
use iced::{Element, Length, Padding};

pub(super) fn files_card(look: &Look, state: &SessionState, folder: &str) -> Element<'static, Msg> {
    let all = &state.inventory.files;
    let mut content = Column::new().spacing(ui::tokens::SP1);
    if all.is_empty() {
        content = content.push(empty(look, "No files read or changed yet."));
        return card(look, state, ChatCard::Files, String::new(), false, content);
    }
    let count = all.len().to_string();
    // A folded card draws none of its rows, so none are made.
    if state.ui.folded.contains(&ChatCard::Files) {
        return card(look, state, ChatCard::Files, count, false, content);
    }
    let changed = state.file_tree.changed;
    content = content.push(filters(*look, state.ui.filter, all.len(), changed));
    let shown = Shown {
        filter: state.ui.filter,
        closed: &state.ui.closed_folders,
        limit: PAGE.saturating_mul(state.ui.more_files.saturating_add(1)),
    };
    let listed = state.file_tree.rows(all, &shown);
    for row in listed.rows {
        let drawn = match row {
            Row::Folder {
                key,
                name,
                depth,
                count,
                closed,
            } => {
                let chevron = if closed {
                    icons::CHEVRON_RIGHT
                } else {
                    icons::CHEVRON_DOWN
                };
                let row = ui::list_row(look, name)
                    .light()
                    .dense(state.ui.compact)
                    .lead(Lead::Icon(chevron))
                    .meta(count.to_string())
                    .on_press(Msg::InChat(InChatMsg::Folder(key)));
                indented(depth, row)
            }
            Row::File { name, depth, index } => match all.get(index) {
                Some(file) => indented(depth, file_row(look, state, &name, file, folder)),
                None => continue,
            },
        };
        content = content.push(drawn);
    }
    if listed.hidden > 0 {
        content = content.push(
            ui::btn(
                look,
                ui::Kind::Ghost,
                format!("Show more ({} left)", listed.hidden),
            )
            .size(ui::Size::Sm)
            .on_press(Msg::InChat(InChatMsg::MoreFiles)),
        );
    }
    card(look, state, ChatCard::Files, count, false, content)
}

/// The narrowest card that holds "Read only" written out.
const FILTER_FULL: f32 = 250.0;

/// Which files are listed; a narrow panel says "Read" so the three stay inside the card.
fn filters(look: Look, chosen: FileFilter, all: usize, changed: usize) -> Element<'static, Msg> {
    container(responsive(move |size| {
        let segment = |label: String, filter: FileFilter| {
            ui::segment(
                label,
                chosen == filter,
                Msg::InChat(InChatMsg::Filter(filter)),
            )
        };
        let read = if size.width < FILTER_FULL {
            "Read"
        } else {
            "Read only"
        };
        ui::segmented(
            &look,
            ui::SegStyle::Quiet,
            true,
            vec![
                segment(format!("All {all}"), FileFilter::All),
                segment(format!("Changed {changed}"), FileFilter::Changed),
                segment(format!("{read} {}", all - changed), FileFilter::Read),
            ],
        )
    }))
    .height(Length::Fixed(ui::tokens::H_SM + 6.0))
    .into()
}

fn indented(depth: u16, row: impl Into<Element<'static, Msg>>) -> Element<'static, Msg> {
    let left = f32::from(depth.min(6)) * ui::tokens::SP3;
    container(row)
        .padding(Padding {
            left,
            ..Padding::ZERO
        })
        .into()
}

fn file_row(
    look: &Look,
    state: &SessionState,
    name: &str,
    file: &FileTouch,
    root: &str,
) -> Element<'static, Msg> {
    let mut row = ui::list_row(look, name.to_string())
        .light()
        .dense(state.ui.compact)
        .lead(Lead::Icon(icons::FILE));
    let tags = [
        (file.by_helper, "helper"),
        (file.seen_by_git, "git"),
        (file.via_shell, "shell"),
    ]
    .into_iter()
    .filter_map(|(on, tag)| on.then_some(tag))
    .collect::<Vec<_>>();
    let mut meta = tags.join(" · ");
    for (count, sign) in [(file.added, '+'), (file.removed, '−')] {
        if count > 0 {
            meta = format!("{meta} {sign}{count}");
        }
    }
    if !meta.is_empty() {
        row = row.meta(meta.trim().to_string());
    }
    let (tone, mark) = if file.created {
        (Tone::Accent, "C")
    } else if file.edits > 0 {
        (Tone::Needs, "E")
    } else {
        (Tone::Muted, "R")
    };
    let inside = super::inside(root, &file.path);
    let changed = file.created || file.edits > 0;
    let show = inside
        .clone()
        .filter(|_| changed)
        .map(|path| RowAction::ShowChanges(root.to_owned(), path));
    let open = inside
        .clone()
        .map(|path| RowAction::OpenInFiles(root.to_owned(), path));
    let typed = inside.unwrap_or_else(|| file.path.clone());
    let entries = vec![
        (
            "Show changes".into(),
            show.clone().unwrap_or(RowAction::Nothing),
        ),
        (
            "Open in Files".into(),
            open.clone().unwrap_or(RowAction::Nothing),
        ),
        ("Add to prompt".into(), RowAction::AddToPrompt(typed)),
        ("Copy path".into(), RowAction::Copy(file.path.clone())),
    ];
    row = row.trailing(ui::chip(look, tone, mark).size(ui::ChipSize::Sm));
    if let Some(open) = &open {
        row = row.trailing(ui::icon_btn(
            look,
            icons::TOOL_READ,
            "Open in Files",
            ui::IconSize::Sm,
            false,
            Some(Msg::InChat(InChatMsg::Do(open.clone()))),
        ));
    }
    row = row.trailing(ui::icon_btn(
        look,
        icons::MORE,
        "More actions",
        ui::IconSize::Sm,
        false,
        Some(Msg::InChat(InChatMsg::Menu(entries.clone()))),
    ));
    let menu = Msg::InChat(InChatMsg::Menu(entries));
    let press = show
        .or(open)
        .map_or_else(|| menu.clone(), |action| Msg::InChat(InChatMsg::Do(action)));
    let key = format!("file:{}", file.path);
    let row = super::live_row(look, state, &key, row.on_press(press));
    ui::context_area(row, move |_, _| menu.clone()).into()
}
