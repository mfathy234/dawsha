//! Quick open and Go to Everything, drawn over whatever page is open.

use crate::app::files::finder::{rows, Row, LIST_ID};
use crate::app::{App, Msg};
use crate::files_shell::{FinderMode, OpenHow, ShellMsg, FINDER_TABS};
use crate::files_ui::FilesMsg;
use crate::theme::Palette;
use crate::ui::{self, IconSize, Ink, Kind, Look, Role};
use iced::widget::{column, container, row, Space};
use iced::{Element, Length};

const QUICK_WIDTH: f32 = 860.0;
const GOTO_WIDTH: f32 = 720.0;
const HEIGHT: f32 = 520.0;
const PREVIEW_FROM: f32 = 900.0;
const DETAILS_FROM: f32 = 700.0;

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
    let height = HEIGHT.min(app.window.height - 120.0);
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
        body = body.push(chips(&look)).push(tabs(app, &look));
    }
    let list = list(app, &look, width);
    let previews = !app.files.go_to_results.is_empty();
    let middle: Element<'_, Msg> = if quick && previews && app.window.width >= PREVIEW_FROM {
        row![
            container(list).width(Length::FillPortion(46)),
            preview(app, &look)
        ]
        .spacing(ui::tokens::SP2)
        .into()
    } else {
        list
    };
    body = body.push(container(middle).height(Length::Fill));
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
    let mut foot = row![].spacing(ui::tokens::SP4);
    for (key, label) in hints {
        foot = foot.push(
            row![
                ui::palette::keycaps(&look, key),
                ui::tc(&look, Role::Secondary, Ink::Text3, *label)
            ]
            .spacing(ui::tokens::SP1)
            .align_y(iced::Alignment::Center),
        );
    }
    body = body.push(container(foot).clip(true));
    let card = ui::dialog_card(&look, width, body.height(height));
    Some(ui::modal(
        &look,
        Space::new().width(Length::Fill).height(Length::Fill),
        card,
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

fn chips<'a>(look: &Look) -> Element<'a, Msg> {
    let mut line = row![ui::tc(look, Role::Secondary, Ink::Text3, "Filter with")]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center);
    for (prefix, label) in [
        ("/", "files"),
        ("#", "symbols"),
        (":", "line"),
        (">", "commands"),
    ] {
        line = line.push(
            ui::btn(look, Kind::Ghost, format!("{prefix} {label}"))
                .on_press(Msg::Files(FilesMsg::GoToQuery(prefix.to_string()))),
        );
    }
    line.into()
}

fn tabs<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let shown = app.files.shell.finder.tab;
    let segments = FINDER_TABS
        .iter()
        .map(|(tab, label)| {
            ui::segment(
                *label,
                *tab == shown,
                shell(ShellMsg::FinderTabSelect(*tab)),
            )
        })
        .collect();
    ui::segmented(look, ui::SegStyle::Quiet, true, segments)
}

fn list<'a>(app: &App, look: &Look, width: f32) -> Element<'a, Msg> {
    let found = rows(app);
    if found.is_empty() {
        let said = if app.files.folder.is_none() {
            "Add a project to find its files."
        } else if app.files.loading {
            "Loading files…"
        } else if app.files.go_to_query.is_empty() {
            "Nothing to list yet."
        } else {
            "No file matches that."
        };
        return ui::empty_line(look, said);
    }
    let selected = app.files.shell.finder.selected;
    let details = width >= DETAILS_FROM;
    let mut list = column![];
    let mut group = "";
    for (index, item) in found.into_iter().enumerate() {
        if item.group != group {
            group = item.group;
            list = list.push(
                container(ui::tc(look, Role::Caption, Ink::Text3, group)).padding(iced::Padding {
                    top: ui::tokens::SP3,
                    left: ui::tokens::SP2,
                    ..iced::Padding::ZERO
                }),
            );
        }
        list = list.push(line(look, item, index, index == selected, details));
    }
    ui::named_scroll(look, LIST_ID, list.width(Length::Fill))
}

fn line<'a>(
    look: &Look,
    item: Row,
    index: usize,
    selected: bool,
    details: bool,
) -> Element<'a, Msg> {
    let lead = match &item.target {
        crate::app::files::finder::Target::File(path) => ui::file_mark(look, path),
        _ => ui::icon_ink(look, ui::icons::CHEVRON_RIGHT, 14.0, Ink::Text3),
    };
    let folder = match (details, item.trailing.is_empty()) {
        (false, _) => String::new(),
        _ => item.detail,
    };
    let trailing = (!item.trailing.is_empty())
        .then(|| ui::tc(look, Role::Caption, Ink::Text3, item.trailing.clone()).into());
    ui::file_row(
        look,
        ui::FileRow {
            lead,
            name: item.name,
            folder,
            trailing,
            selected,
            on_press: shell(ShellMsg::FinderPick(index, OpenHow::Open)),
            on_right_press: None,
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
    .width(Length::FillPortion(54))
    .height(Length::Fill)
    .padding(ui::tokens::SP3)
    .clip(true)
    .into()
}
