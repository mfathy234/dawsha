//! Breakpoints: their list in Run and Debug, the gutter menu, a breakpoint's condition, hit count or logpoint, and
//! removing all of them.

use crate::app::files::breakpoints::{of_file, prompt_field, BreakpointMsg, Detail, Prompt};
use crate::app::{App, Msg};
use crate::files_ui::{FilesDebugState, FilesMsg};
use crate::ui::{self, Anchor, IconSize, Ink, Kind, Lead, Look, Role, Size};
use dawsha_debug::model::AppStatus;
use iced::widget::{column, row};
use iced::{Element, Length};

const MENU_WIDTH: f32 = 240.0;

fn msg(message: BreakpointMsg) -> Msg {
    Msg::Files(FilesMsg::Breakpoint(message))
}

/// The breakpoints section of the Run and Debug panel.
pub(super) fn section<'a>(state: &'a FilesDebugState, look: &Look) -> Element<'a, Msg> {
    let mut rows = column![].spacing(ui::tokens::SP1);
    if state.breakpoints.is_empty() {
        rows = rows.push(ui::empty_line(
            look,
            "No breakpoints. Click left of a line number, or press F9.",
        ));
    }
    for (file, points) in &state.breakpoints {
        for point in points {
            let (path, line) = (file.clone(), point.line);
            let name = file.rsplit('/').next().unwrap_or(file);
            let detail = point
                .condition
                .as_ref()
                .map(|held| format!("if {held}"))
                .or_else(|| {
                    point
                        .hit_condition
                        .as_ref()
                        .map(|held| format!("hit {held}"))
                })
                .or_else(|| point.log_message.as_ref().map(|held| format!("log {held}")));
            let check = ui::check(look, "", point.enabled, move |enabled| {
                msg(BreakpointMsg::Enable(path.clone(), line, enabled))
            });
            let mut entry = ui::list_row(look, format!("{name}:{line}"))
                .plain(Ink::Text)
                .compact()
                .on_press(Msg::Files(FilesMsg::OpenAt(file.clone(), Some(line), None)));
            if let Some(detail) = detail {
                entry = entry.secondary(detail);
            }
            rows = rows.push(
                row![
                    check,
                    iced::widget::container(entry).width(Length::Fill),
                    ui::icon_btn(
                        look,
                        ui::icons::CLOSE,
                        "Remove breakpoint",
                        IconSize::Sm,
                        false,
                        Some(Msg::Files(FilesMsg::DebugRemoveBreakpoint(
                            file.clone(),
                            line
                        ))),
                    ),
                ]
                .spacing(ui::tokens::SP2)
                .align_y(iced::Alignment::Center),
            );
        }
    }
    if !state.breakpoints.is_empty() {
        rows = rows.push(
            ui::btn(look, Kind::Ghost, "Remove all")
                .size(Size::Sm)
                .on_press(msg(BreakpointMsg::AskRemoveAll)),
        );
    }
    ui::section(look, "Breakpoints", None, rows)
}

fn menu<'a>(app: &App, look: &Look, file: &str, line: usize, at: iced::Point) -> Element<'a, Msg> {
    let held = of_file(&app.files.debug, file)
        .iter()
        .find(|item| item.line == line);
    let item = |label: &str, message: Msg| {
        ui::menu_item(
            look,
            Lead::None,
            label.to_string(),
            None,
            false,
            Some(message),
        )
    };
    let ask = |label: &str, detail| {
        item(
            label,
            msg(BreakpointMsg::Ask(file.to_string(), line, detail)),
        )
    };
    let mut items = vec![ui::menu_group(look, format!("Breakpoint on line {line}"))];
    if let Some(held) = held {
        let label = if held.enabled {
            "Disable breakpoint"
        } else {
            "Enable breakpoint"
        };
        items.push(item(
            label,
            msg(BreakpointMsg::Enable(file.to_string(), line, !held.enabled)),
        ));
    }
    items.push(ask("Add condition\u{2026}", Detail::Condition));
    items.push(ask("Add hit count\u{2026}", Detail::HitCount));
    items.push(ask("Add logpoint\u{2026}", Detail::Log));
    if held.is_some() {
        items.push(ui::menu_separator(look));
        items.push(item(
            "Remove breakpoint",
            Msg::Files(FilesMsg::DebugRemoveBreakpoint(file.to_string(), line)),
        ));
    }
    let height = items.len() as f32 * 32.0;
    let x = at.x.min(app.window.width - MENU_WIDTH - 8.0).max(8.0);
    let y = at.y.min(app.window.height - height - 8.0).max(8.0);
    ui::popup_layer(
        ui::menu(look, MENU_WIDTH, items),
        Anchor::At(x, y),
        msg(BreakpointMsg::MenuClose),
    )
}

fn prompt_dialog<'a>(look: &Look, prompt: &Prompt) -> Element<'a, Msg> {
    let (title, label) = match prompt.detail {
        Detail::Condition => ("Condition", "Stop only when this is true"),
        Detail::HitCount => (
            "Hit count",
            "Stop when the hit count is, for example, 3 or >= 5",
        ),
        Detail::Log => (
            "Logpoint",
            "Message to write to the debug console, with {expressions}",
        ),
    };
    let field = ui::field(look, "", prompt.value.clone())
        .label(label)
        .mono()
        .id(prompt_field())
        .on_input(|value| msg(BreakpointMsg::Typed(value)))
        .on_submit(msg(BreakpointMsg::Submit));
    ui::dialog_frame(
        look,
        format!("{title} for line {}", prompt.line),
        field.into(),
        vec![
            ui::btn(look, Kind::Ghost, "Cancel")
                .on_press(msg(BreakpointMsg::Cancel))
                .into(),
            ui::btn(look, Kind::Primary, "Save")
                .on_press(msg(BreakpointMsg::Submit))
                .into(),
        ],
    )
}

fn remove_all<'a>(look: &Look, count: usize) -> Element<'a, Msg> {
    let many = if count == 1 {
        "breakpoint"
    } else {
        "breakpoints"
    };
    ui::dialog_frame(
        look,
        format!("Remove {count} {many}?"),
        ui::tc(
            look,
            Role::Body,
            Ink::Text2,
            "Every breakpoint in this checkout is cleared, in all files.",
        )
        .into(),
        vec![
            ui::btn(look, Kind::Ghost, "Cancel")
                .on_press(msg(BreakpointMsg::RemoveAll(false)))
                .into(),
            ui::btn(look, Kind::Danger, format!("Remove {count} {many}"))
                .on_press(msg(BreakpointMsg::RemoveAll(true)))
                .into(),
        ],
    )
}

/// Draws the debugging menus and dialogs that are open over the Files screen.
pub(super) fn with_dialogs<'a>(
    app: &'a App,
    look: &Look,
    mut screen: Element<'a, Msg>,
) -> Element<'a, Msg> {
    let state = &app.files.debug;
    if state.running_open {
        screen = iced::widget::stack![screen, super::files_run_bar::running(app, look)].into();
    }
    if let Some((file, line, at)) = &state.line_menu {
        screen = iced::widget::stack![screen, menu(app, look, file, *line, *at)].into();
    }
    if let Some(prompt) = &state.prompt {
        screen = ui::modal(
            look,
            screen,
            prompt_dialog(look, prompt),
            msg(BreakpointMsg::Cancel),
        );
    }
    if state.confirm_remove_all {
        let count = state.breakpoints.iter().map(|(_, items)| items.len()).sum();
        screen = ui::modal(
            look,
            screen,
            remove_all(look, count),
            msg(BreakpointMsg::RemoveAll(false)),
        );
    }
    if state.confirm_stop_all {
        let names: Vec<String> = state
            .apps
            .iter()
            .filter(|app| {
                matches!(
                    app.status,
                    AppStatus::Building
                        | AppStatus::Starting
                        | AppStatus::Running
                        | AppStatus::Stopping
                )
            })
            .map(|app| app.name.clone())
            .collect();
        let stop = |confirmed| Msg::Files(FilesMsg::DebugConfirmStopAll(confirmed));
        screen = ui::modal(
            look,
            screen,
            stop_apps(look, &names, stop(true), stop(false)),
            stop(false),
        );
    }
    screen
}

/// "Stop all": one app is named in the question itself, several are counted and listed.
fn stop_apps<'a>(look: &Look, names: &[String], stop: Msg, cancel: Msg) -> Element<'a, Msg> {
    let [name] = names else {
        return ui::confirm_many(look, ui::Verb::Stop, "running apps", names, stop, cancel);
    };
    let words = ui::t(look, Role::Body, "It is still running.");
    let confirm = ui::btn(
        look,
        Kind::Danger,
        format!("Stop {}", ui::shorten(name, 28)),
    )
    .on_press(stop);
    let back = ui::btn(look, Kind::Default, "Cancel").on_press(cancel);
    ui::dialog_frame(
        look,
        format!("Stop {}?", ui::shorten(name, 40)),
        words.into(),
        vec![back.into(), confirm.into()],
    )
}
