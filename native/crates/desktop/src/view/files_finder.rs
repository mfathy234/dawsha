//! Quick open and Go to Everything, drawn over whatever page is open.

use crate::app::files::finder::{needle, rows, shown_tab, Row, Target, LIST_ID};
use crate::app::{App, Msg};
use crate::files_shell::{FinderMode, OpenHow, ShellMsg, FINDER_TABS};
use crate::files_ui::FilesMsg;
use crate::theme::Palette;
use crate::ui::{self, IconSize, Ink, Kind, Look, Role};
use iced::widget::{column, container, row, Space};
use iced::{Element, Length};

const QUICK_WIDTH: f32 = 860.0;
const GOTO_WIDTH: f32 = 720.0;
const LIST_MAX: f32 = 440.0;
/// What the field, the tabs and the key hints take beside the list.
const AROUND: f32 = 170.0;
const PREVIEW_FROM: f32 = 900.0;

fn shell(message: ShellMsg) -> Msg {
    Msg::Files(FilesMsg::Shell(message))
}

pub(super) fn layer(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    if !app.files.go_to_open {
        return None;
    }
    let look = Look::new(p);
    let finder = &app.files.shell.finder;
    let quick = finder.mode == FinderMode::Quick;
    let width = if quick { QUICK_WIDTH } else { GOTO_WIDTH }.min(app.window.width - 32.0);
    let top = (app.window.height * 0.1).clamp(24.0, 96.0);
    let list_max = (app.window.height - top - AROUND - 24.0).clamp(90.0, LIST_MAX);
    let placeholder = match finder.mode {
        FinderMode::Quick => "Search project files",
        FinderMode::Goto => "Search files, types, symbols and commands",
        FinderMode::FileSymbols => "Symbols in this file",
    };
    let input = ui::field(&look, placeholder, &app.files.go_to_query)
        .id(crate::app::files::go_to_id())
        .search()
        .on_input(|query| Msg::Files(FilesMsg::GoToQuery(query)))
        .on_submit(shell(ShellMsg::FinderPick(finder.selected, OpenHow::Open)));
    let mut head =
        row![container(ui::on_escape(input, Msg::Files(FilesMsg::GoToClose))).width(Length::Fill)]
            .spacing(ui::tokens::SP2)
            .align_y(iced::Alignment::Center);
    if quick {
        head = head.push(projects(app, &look));
    }
    head = head.push(ui::icon_btn(
        &look,
        ui::icons::CLOSE_SMALL,
        "Close",
        IconSize::Sm,
        false,
        Some(Msg::Files(FilesMsg::GoToClose)),
    ));
    let mut body = column![head].spacing(ui::tokens::SP2);
    if finder.mode == FinderMode::Goto {
        body = body.push(tabs(app, &look));
    }
    let found = rows(app);
    let previews = quick && !found.is_empty() && app.window.width >= PREVIEW_FROM;
    let list = list(app, &look, found);
    let middle: Element<'_, Msg> = if previews {
        row![
            container(list).width(Length::FillPortion(56)),
            preview(app, &look)
        ]
        .spacing(ui::tokens::SP2)
        .height(Length::Fixed(list_max))
        .into()
    } else {
        container(list).max_height(list_max).into()
    };
    body = body.push(middle);
    let hints: &[(&str, &str)] = if quick {
        &[
            ("Enter", "open"),
            ("Ctrl+Enter", "new tab"),
            ("Alt+Enter", "add to prompt"),
            ("Ctrl+Shift+Enter", "VS Code"),
            ("Esc", "close"),
        ]
    } else {
        &[
            ("Enter", "open"),
            ("Ctrl+Enter", "to the side"),
            ("Tab", "next tab"),
            ("Esc", "close"),
        ]
    };
    let mut foot = row![].spacing(ui::tokens::SP3);
    for (key, label) in hints {
        foot = foot.push(
            row![
                ui::palette::keycaps(&look, key),
                ui::tc(&look, Role::Caption, Ink::Text3, *label)
            ]
            .spacing(ui::tokens::SP1)
            .align_y(iced::Alignment::Center),
        );
    }
    body = body.push(column![ui::seam(&look), container(foot).clip(true)].spacing(ui::tokens::SP2));
    let card = ui::dialog_card_dense(&look, width, body);
    Some(ui::modal_top(
        &look,
        Space::new().width(Length::Fill).height(Length::Fill),
        card,
        top,
        Msg::Files(FilesMsg::GoToClose),
    ))
}

fn projects<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let name = |folder: &str| {
        std::path::Path::new(folder).file_name().map_or_else(
            || folder.to_string(),
            |name| name.to_string_lossy().into_owned(),
        )
    };
    let current = app.files.folder.as_deref().map(name).unwrap_or_default();
    let open = app.files.shell.finder.projects_open;
    let button = ui::btn(look, Kind::Ghost, ui::dialog::shorten(&current, 24))
        .icon(ui::icons::FOLDER)
        .on_press(shell(ShellMsg::FinderProjects));
    let menu = open.then(|| {
        let items = crate::app::sidebar_data::projects(app)
            .into_iter()
            .take(10)
            .map(|project| {
                ui::menu_item(
                    look,
                    ui::Lead::None,
                    ui::dialog::shorten(&name(&project.folder), 28),
                    None,
                    app.files.is_folder(&project.folder),
                    Some(shell(ShellMsg::FinderProject(project.folder.clone()))),
                )
            })
            .collect();
        ui::menu(look, 240.0, items)
    });
    ui::anchored(button, menu, shell(ShellMsg::FinderProjects))
}

/// The tabs, each with the prefix that opens it, and the one prefix that has no tab.
fn tabs<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let shown = shown_tab(app);
    let segments = FINDER_TABS
        .iter()
        .map(|(tab, label)| {
            let segment = ui::segment(
                *label,
                *tab == shown,
                shell(ShellMsg::FinderTabSelect(*tab)),
            );
            match *label {
                "Files" => segment.key("/"),
                "Symbols" => segment.key("#"),
                "Commands" => segment.key(">"),
                _ => segment,
            }
        })
        .collect();
    row![
        ui::segmented(look, ui::SegStyle::Quiet, true, segments),
        Space::new().width(Length::Fill),
        ui::line(look, Role::Caption, Ink::Text3, ":  line"),
    ]
    .align_y(iced::Alignment::Center)
    .padding(iced::Padding::ZERO.right(ui::tokens::SP2))
    .into()
}

/// What an empty list says, and what to try.
fn empty(app: &App) -> (String, &'static str) {
    let typed = needle(app);
    if app.files.go_to_query.trim_start().starts_with(':') && app.files.active_path().is_none() {
        (
            "Open a file to go to a line in it.".to_string(),
            "Then type a line number, like :26 or :26:12.",
        )
    } else if app.files.go_to_query.trim() == ":" {
        (
            "Type a line number.".to_string(),
            "For example :26, or :26:12 for a column.",
        )
    } else if app.files.folder.is_none() {
        (
            "Add a project to find its files.".to_string(),
            "Open a folder from the Files screen.",
        )
    } else if app.files.loading && app.files.listing.is_none() {
        (
            "Loading files…".to_string(),
            "The list fills as soon as the project is read.",
        )
    } else if typed.is_empty() {
        (
            "Nothing opened yet.".to_string(),
            "Type a file, type, symbol or command.",
        )
    } else {
        (
            format!("Nothing matches “{}”.", ui::dialog::shorten(typed, 40)),
            "Try fewer letters, or the capitals of each word, like OC for OrdersController.",
        )
    }
}

fn list<'a>(app: &App, look: &Look, found: Vec<Row>) -> Element<'a, Msg> {
    if found.is_empty() {
        let (said, tip) = empty(app);
        return container(
            column![
                ui::tc(look, Role::Body, Ink::Text2, said),
                ui::tc(look, Role::Secondary, Ink::Text3, tip),
            ]
            .spacing(ui::tokens::SP1),
        )
        .width(Length::Fill)
        .padding([ui::tokens::SP4, ui::tokens::SP2])
        .into();
    }
    let selected = app.files.shell.finder.selected;
    let typed = needle(app).to_string();
    let mut list = column![];
    let mut group = "";
    for (index, item) in found.into_iter().enumerate() {
        if item.group != group {
            group = item.group;
            list = list.push(
                container(ui::tc(look, Role::Caption, Ink::Text3, group)).padding(iced::Padding {
                    top: ui::tokens::SP2,
                    bottom: ui::tokens::SP1,
                    left: ui::tokens::SP2,
                    ..iced::Padding::ZERO
                }),
            );
        }
        list = list.push(line(look, item, &typed, index, index == selected));
    }
    ui::named_scroll_fit(look, LIST_ID, list.width(Length::Fill))
}

fn line<'a>(look: &Look, item: Row, typed: &str, index: usize, selected: bool) -> Element<'a, Msg> {
    let lead = match &item.target {
        Target::File(path) => ui::file_mark(look, path),
        Target::Command(_) => ui::icon_ink(look, ui::icons::CHEVRON_RIGHT, 14.0, Ink::Text3),
        Target::Spot(..) => ui::icon_ink(look, ui::icons::CODE, 14.0, Ink::Text3),
    };
    let trailing = (!item.trailing.is_empty())
        .then(|| ui::tc(look, Role::Caption, Ink::Text3, item.trailing.clone()).into());
    ui::found_row(
        look,
        ui::FoundRow {
            lead,
            indexes: crate::file_rank::matched(typed, &item.name),
            name: item.name,
            folder: item.detail,
            trailing,
            selected,
            on_press: shell(ShellMsg::FinderPick(index, OpenHow::Open)),
        },
    )
}

fn preview<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let (path, text) = app
        .files
        .shell
        .finder
        .preview
        .clone()
        .unwrap_or_else(|| (String::new(), "Loading preview\u{2026}".to_string()));
    ui::card::tile(
        look,
        ui::card::Tile::Well,
        column![
            ui::tc(look, Role::Caption, Ink::Text3, format!("\u{200E}{path}"))
                .wrapping(iced::widget::text::Wrapping::None),
            ui::scroll(
                look,
                ui::tc(look, Role::MonoSm, Ink::Text, text)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .width(Length::Fill)
            ),
        ]
        .spacing(ui::tokens::SP2),
    )
    .width(Length::FillPortion(44))
    .height(Length::Fill)
    .padding(ui::tokens::SP3)
    .clip(true)
    .into()
}
