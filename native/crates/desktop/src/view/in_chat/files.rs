//! The Files card: the files the session read or changed, as a tree under its folder.

use super::{card, empty};
use crate::app::Msg;
use crate::panel::{ChatCard, FileFilter, InChatMsg, RowAction, SessionState};
use crate::ui::{self, icons, Lead, Look, Tone};
use dawsha_agents::inventory::FileTouch;
use iced::widget::{container, responsive, Column};
use iced::{Element, Length, Padding};
use std::collections::BTreeMap;

const SCRATCH: &str = "Session scratchpad";
const OUTSIDE: &str = "Outside this project";

#[derive(Default)]
struct Folder<'a> {
    folders: BTreeMap<String, Folder<'a>>,
    files: BTreeMap<String, &'a FileTouch>,
}

impl<'a> Folder<'a> {
    fn add(&mut self, parts: &[&str], file: &'a FileTouch) {
        match parts {
            [] => {}
            [name] => {
                self.files.insert((*name).to_string(), file);
            }
            [folder, rest @ ..] => {
                self.folders
                    .entry((*folder).to_string())
                    .or_default()
                    .add(rest, file);
            }
        }
    }

    fn count(&self) -> usize {
        self.files.len() + self.folders.values().map(Folder::count).sum::<usize>()
    }
}

/// The part of `path` below `root`, ignoring the case of the drive and folders as Windows does.
fn below<'a>(path: &'a str, root: &str) -> Option<&'a str> {
    let root = root.trim_end_matches('/');
    if root.is_empty() {
        return None;
    }
    let head = path.get(..root.len())?;
    head.eq_ignore_ascii_case(root)
        .then(|| path.get(root.len()..)?.strip_prefix('/'))
        .flatten()
}

/// Puts each file under the session folder, the scratchpad, or outside with the home folder written as `~`.
fn tree<'a>(files: &[&'a FileTouch], folder: &str, home: &str) -> Folder<'a> {
    let folder = folder.replace('\\', "/");
    let home = home.replace('\\', "/");
    let mut root = Folder::default();
    for file in files {
        let path = file.path.replace('\\', "/");
        let lower = path.to_ascii_lowercase();
        let scratch = lower
            .find("/scratchpad/")
            .filter(|_| lower.contains("/temp/claude/"));
        let shown = if let Some(rest) = below(&path, &folder) {
            rest.to_string()
        } else if let Some(at) = scratch {
            format!("{SCRATCH}/{}", path.get(at + 12..).unwrap_or_default())
        } else if let Some(rest) = below(&path, &home) {
            format!("{OUTSIDE}/~/{rest}")
        } else if path.starts_with('/') || path.get(1..2) == Some(":") {
            format!("{OUTSIDE}/{path}")
        } else {
            path
        };
        let parts = shown
            .split('/')
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>();
        root.add(&parts, file);
    }
    root
}

pub(super) fn files_card(look: &Look, state: &SessionState, folder: &str) -> Element<'static, Msg> {
    let all = &state.inventory.files;
    let changed = all.iter().filter(|file| file.edits > 0).count();
    let mut content = Column::new().spacing(ui::tokens::SP1);
    if all.is_empty() {
        content = content.push(empty(look, "No files read or changed yet."));
        return card(look, state, ChatCard::Files, String::new(), false, content);
    }
    content = content.push(filters(*look, state.ui.filter, all.len(), changed));
    let shown = all
        .iter()
        .filter(|file| match state.ui.filter {
            FileFilter::All => true,
            FileFilter::Changed => file.edits > 0,
            FileFilter::Read => file.edits == 0,
        })
        .collect::<Vec<_>>();
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    content = rows(
        look,
        state,
        &tree(&shown, folder, &home),
        "",
        0,
        folder,
        content,
    );
    let count = all.len().to_string();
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

/// Folders first, then files; folders with only one folder inside are written `a/b/c`.
fn rows(
    look: &Look,
    state: &SessionState,
    folder: &Folder<'_>,
    path: &str,
    depth: u16,
    root: &str,
    mut content: Column<'static, Msg>,
) -> Column<'static, Msg> {
    for (name, mut inside) in &folder.folders {
        let mut name = name.clone();
        while inside.files.is_empty() && inside.folders.len() == 1 {
            let Some((next, child)) = inside.folders.iter().next() else {
                break;
            };
            name = format!("{name}/{next}");
            inside = child;
        }
        let key = format!("{path}/{name}");
        let closed = state.ui.closed_folders.contains(&key);
        let chevron = if closed {
            icons::CHEVRON_RIGHT
        } else {
            icons::CHEVRON_DOWN
        };
        let row = ui::list_row(look, name)
            .light()
            .dense(state.ui.compact)
            .lead(Lead::Icon(chevron))
            .meta(inside.count().to_string())
            .on_press(Msg::InChat(InChatMsg::Folder(key.clone())));
        content = content.push(indented(depth, row));
        if !closed {
            content = rows(
                look,
                state,
                inside,
                &key,
                depth.saturating_add(1),
                root,
                content,
            );
        }
    }
    for (name, file) in &folder.files {
        content = content.push(indented(depth, file_row(look, state, name, file, root)));
    }
    content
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
    if state.ui.is_fresh(&format!("file:{}", file.path)) {
        row = row.trailing(super::live_dot(look));
    }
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
    ui::context_area(row.on_press(press), move |_, _| menu.clone()).into()
}
