//! The code editor on the Files screen: the surface with its find widget and settings gear, and the menus it opens.

use crate::app::files::editor::EditorDocument;
use crate::app::files::editor_actions::{find_field, hunk_at, EditorMsg, FindSwitch, MenuAction};
use crate::app::files::editor_marks;
use crate::app::{App, Msg};
use crate::files_ui::{FilesMsg, FilesState};
use crate::theme::Palette;
use crate::ui::code_editor::{code_editor, code_plate, Event, MATCH_LIMIT};
use crate::ui::{self, Anchor, IconSize, Ink, Kind, Lead, Look, Role};
use iced::widget::{column, container, row, stack, Space};
use iced::{Element, Length};

const FIND_WIDTH: f32 = 460.0;
const FIND_ROOM: f32 = 52.0;
const FIND_REPLACE_ROOM: f32 = 92.0;
const SETTINGS_WIDTH: f32 = 220.0;
const MENU_WIDTH: f32 = 260.0;

/// How the person set the editor.
#[derive(Debug, Clone, Copy)]
pub(super) struct Options {
    pub dark: bool,
    pub font_size: f32,
    pub wrap: bool,
}

#[path = "files_assist.rs"]
mod assist;

fn editor_msg(message: EditorMsg) -> Msg {
    Msg::Files(FilesMsg::Editor(message))
}

pub(super) fn surface<'a>(
    state: &'a FilesState,
    path: &str,
    document: &'a EditorDocument,
    p: Palette,
    options: Options,
) -> Element<'a, Msg> {
    let look = Look::new(p);
    let editor = code_editor(
        document.editor.buffer(),
        document.editor.selections(),
        &document.view,
        document.language,
        p,
        options.dark,
        options.font_size,
        |event: Event| editor_msg(EditorMsg::Pointer(event)),
    )
    .wrap(options.wrap)
    .tab(document.indent_rules.tab_size)
    .focused(state.editor_focus)
    .marks(editor_marks::collect(state, path, document))
    .room(match (state.find_open, state.editor_ui.replace_shown) {
        (false, _) => 0.0,
        (true, false) => FIND_ROOM,
        (true, true) => FIND_REPLACE_ROOM,
    })
    .find(
        state
            .find_open
            .then_some((state.find_query.as_str(), state.editor_ui.find)),
    );
    let edge = document.view.bar_width();
    let corner: Element<'a, Msg> = if state.find_open {
        find_widget(state, document, &look)
    } else {
        // The plate reaches the edge, so no letters of the line show beside the gear.
        let gear = container(gear(state, &look, options)).padding(iced::Padding {
            left: ui::tokens::SP2,
            right: 18.0 - edge,
            ..iced::Padding::ZERO
        });
        code_plate(gear.into(), options.dark)
    };
    let corner = container(corner)
        .width(Length::Fill)
        .align_x(iced::alignment::Horizontal::Right)
        .padding(iced::Padding {
            top: ui::tokens::SP2,
            right: if state.find_open { 18.0 } else { edge },
            ..iced::Padding::ZERO
        });
    let mut layers = stack![Element::from(editor), corner];
    if let Some(assist) = assist::layer(state, path, document, &look) {
        layers = layers.push(assist);
    }
    layers.into()
}

fn gear<'a>(state: &FilesState, look: &Look, options: Options) -> Element<'a, Msg> {
    let open = state.editor_ui.settings_open;
    let button = ui::icon_btn(
        look,
        ui::icons::SETTINGS,
        "Editor settings",
        IconSize::Sm,
        open,
        Some(editor_msg(EditorMsg::SettingsToggle)),
    );
    let popover = open.then(|| {
        let size = options.font_size as u8;
        let range = crate::app::files::editor_actions::FONT_RANGE;
        let step = |icon, tip, by: i8, able: bool| {
            ui::icon_btn(
                look,
                icon,
                tip,
                IconSize::Sm,
                false,
                able.then(|| editor_msg(EditorMsg::FontStep(by))),
            )
        };
        let font = row![
            ui::t(look, Role::Body, "Font size"),
            Space::new().width(Length::Fill),
            step(ui::icons::MINUS, "Smaller text", -1, size > *range.start()),
            ui::t(look, Role::Body, size.to_string()),
            step(ui::icons::PLUS, "Larger text", 1, size < *range.end()),
        ]
        .spacing(ui::tokens::SP1)
        .height(36.0)
        .align_y(iced::Alignment::Center);
        let wrap = row![
            ui::t(look, Role::Body, "Word wrap"),
            Space::new().width(Length::Fill),
            ui::switch::switch(look, options.wrap, |_| editor_msg(EditorMsg::WrapToggle)),
        ]
        .height(36.0)
        .align_y(iced::Alignment::Center);
        ui::menu(
            look,
            SETTINGS_WIDTH,
            vec![container(column![font, wrap])
                .padding([0.0, ui::tokens::SP2])
                .into()],
        )
    });
    ui::anchored(button, popover, editor_msg(EditorMsg::SettingsToggle))
}

fn find_widget<'a>(state: &FilesState, document: &EditorDocument, look: &Look) -> Element<'a, Msg> {
    let ui_state = &state.editor_ui;
    let options = ui_state.find;
    let found = document
        .view
        .matches(document.editor.buffer(), &state.find_query, options);
    let (count, ink) = match found.as_ref() {
        Err(_) => ("Bad pattern".to_string(), Ink::Danger),
        Ok(_) if state.find_query.is_empty() => (String::new(), Ink::Text3),
        Ok(found) if found.is_empty() => ("No results".to_string(), Ink::Danger),
        Ok(found) => {
            let selection = document.editor.selections().primary();
            let at = found
                .binary_search_by_key(&selection.start(), |range| range.start)
                .ok()
                .map_or_else(|| "?".to_string(), |index| (index + 1).to_string());
            let more = if found.len() >= MATCH_LIMIT { "+" } else { "" };
            (format!("{at} of {}{more}", found.len()), Ink::Text3)
        }
    };
    let switch = |label: &'static str, tip: &'static str, on: bool, which: FindSwitch| {
        ui::tip_on(
            look,
            ui::btn(look, Kind::Ghost, label)
                .size(ui::Size::Xs)
                .pressed(on)
                .on_press(editor_msg(EditorMsg::FindSwitch(which))),
            tip,
        )
    };
    let step =
        |icon, tip, message: Msg| ui::icon_btn(look, icon, tip, IconSize::Sm, false, Some(message));
    let shown = ui_state.replace_shown;
    let query = row![
        step(
            if shown {
                ui::icons::CHEVRON_DOWN
            } else {
                ui::icons::CHEVRON_RIGHT
            },
            "Toggle replace",
            editor_msg(EditorMsg::ReplaceShown(!shown)),
        ),
        ui::field(look, "Find", state.find_query.clone())
            .id(find_field())
            .compact()
            .on_input(|value| Msg::Files(FilesMsg::FindQuery(value)))
            .on_submit(Msg::Files(FilesMsg::FindNext)),
        switch("Aa", "Match case", options.case_sensitive, FindSwitch::Case),
        switch("ab", "Whole word", options.whole_word, FindSwitch::Word),
        switch(".*", "Regular expression", options.regex, FindSwitch::Regex),
        container(ui::tc(look, Role::Caption, ink, count)).width(68.0),
        step(
            ui::icons::CHEVRON_UP,
            "Previous match",
            editor_msg(EditorMsg::FindPrevious),
        ),
        step(
            ui::icons::CHEVRON_DOWN,
            "Next match",
            Msg::Files(FilesMsg::FindNext),
        ),
        step(
            ui::icons::CLOSE_SMALL,
            "Close find",
            Msg::Files(FilesMsg::FindClose),
        ),
    ]
    .spacing(ui::tokens::SP1)
    .align_y(iced::Alignment::Center);
    let mut rows = column![query].spacing(ui::tokens::SP1);
    if shown {
        rows = rows.push(
            row![
                Space::new().width(24.0),
                ui::field(look, "Replace", state.find_replacement.clone())
                    .compact()
                    .on_input(|value| Msg::Files(FilesMsg::FindReplacement(value)))
                    .on_submit(Msg::Files(FilesMsg::FindReplace)),
                ui::btn(look, Kind::Ghost, "Replace").on_press(Msg::Files(FilesMsg::FindReplace)),
                ui::btn(look, Kind::Ghost, "Replace all")
                    .on_press(Msg::Files(FilesMsg::FindReplaceAll)),
            ]
            .spacing(ui::tokens::SP1)
            .align_y(iced::Alignment::Center),
        );
    }
    iced::widget::opaque(ui::menu(
        look,
        FIND_WIDTH,
        vec![container(rows).padding(ui::tokens::SP1).into()],
    ))
}

/// The editor's right-click menu or the actions of a pressed change, when one is open.
pub(super) fn popup(app: &App, look: &Look) -> Option<Element<'static, Msg>> {
    let ui_state = &app.files.editor_ui;
    let path = app.files.active_path()?;
    let document = app.files.editors.get(path)?;
    let item = |label: &str, hint: Option<&str>, message: Option<Msg>| {
        ui::menu_item(
            look,
            Lead::None,
            label.to_string(),
            hint.map(str::to_string),
            false,
            message,
        )
    };
    let (at, items, close) = if let Some(at) = ui_state.menu {
        let act = |action| Some(editor_msg(EditorMsg::Menu(action)));
        let selected = !document.editor.selections().primary().is_empty();
        let writable = !document.read_only;
        let items = vec![
            item("Go to Definition", Some("F12"), act(MenuAction::Definition)),
            item(
                "Go to Implementations",
                Some("Ctrl+F12"),
                act(MenuAction::Implementations),
            ),
            item(
                "Find References",
                Some("Shift+F12"),
                act(MenuAction::References),
            ),
            item("Rename Symbol\u{2026}", Some("F2"), act(MenuAction::Rename)),
            item(
                "Quick Fix\u{2026}",
                Some("Ctrl+."),
                act(MenuAction::QuickFix).filter(|_| writable),
            ),
            item(
                "Format Document",
                Some("Shift+Alt+F"),
                act(MenuAction::Format).filter(|_| writable),
            ),
            ui::menu_separator(look),
            item(
                "Ask an agent about this\u{2026}",
                None,
                act(MenuAction::Ask),
            ),
            item(
                "Add to prompt",
                Some("Alt+Enter"),
                act(MenuAction::AddToPrompt),
            ),
            ui::menu_separator(look),
            item(
                "Cut",
                Some("Ctrl+X"),
                act(MenuAction::Cut).filter(|_| selected && writable),
            ),
            item(
                "Copy",
                Some("Ctrl+C"),
                act(MenuAction::Copy).filter(|_| selected),
            ),
            item(
                "Paste",
                Some("Ctrl+V"),
                act(MenuAction::Paste).filter(|_| writable),
            ),
            ui::menu_separator(look),
            item(
                crate::system_words::on("Reveal in File Explorer", "Reveal in Finder"),
                None,
                act(MenuAction::Reveal),
            ),
        ];
        (at, items, EditorMsg::MenuClose)
    } else {
        let (line, at) = ui_state.hunk?;
        let saved = !document.is_dirty()
            && ui_state
                .git
                .get(path)
                .is_some_and(|git| hunk_at(git, line).is_some());
        let act = |stage| saved.then(|| editor_msg(EditorMsg::HunkAct { stage }));
        let mut items = vec![
            item("Stage change", None, act(true)),
            item("Revert change\u{2026}", None, act(false)),
        ];
        if !saved {
            items.push(ui::menu_group(look, "Save the file first".to_string()));
        }
        (at, items, EditorMsg::HunkClose)
    };
    let height = items.len() as f32 * 32.0;
    let x = at.x.min(app.window.width - MENU_WIDTH - 8.0).max(8.0);
    let y = at.y.min(app.window.height - height - 8.0).max(8.0);
    Some(ui::popup_layer(
        ui::menu(look, MENU_WIDTH, items),
        Anchor::At(x, y),
        editor_msg(close),
    ))
}
