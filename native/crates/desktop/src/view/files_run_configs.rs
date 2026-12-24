//! The list of run configurations hung under the run bar's picker.

use crate::app::{App, Msg};
use crate::files_ui::{FilesDebugState, FilesMsg};
use crate::run_menu;
use crate::ui::{self, Ink, Lead, Look, Role};
use iced::widget::{column, container};
use iced::{Element, Length};

const WIDTH: f32 = 340.0;
const LIST_MAX: f32 = 420.0;
/// Lists longer than this get a search box.
const SEARCH_FROM: usize = 8;

fn act(message: FilesMsg) -> Msg {
    Msg::Files(message)
}

fn action(
    look: &Look,
    icon: ui::icons::Icon,
    label: &str,
    message: FilesMsg,
) -> Element<'static, Msg> {
    ui::menu_item(
        look,
        Lead::Icon(icon),
        label.to_string(),
        None,
        false,
        Some(act(message)),
    )
}

fn said(look: &Look, words: &str) -> Element<'static, Msg> {
    container(ui::tc(look, Role::Secondary, Ink::Text3, words.to_string()))
        .padding([ui::tokens::SP2, 10.0])
        .into()
}

/// The configurations, searchable when there are many, then adding one and detecting again.
pub(super) fn menu(app: &App, look: &Look) -> Element<'static, Msg> {
    let state: &FilesDebugState = &app.files.debug;
    let mut items: Vec<Element<'static, Msg>> = Vec::new();
    if state.configs.len() > SEARCH_FROM {
        let field = ui::field(look, "Search configurations…", state.picker_query.clone())
            .id(iced::widget::Id::new(crate::app::files::PICKER_FIELD))
            .height(32.0)
            .on_input(|query| act(FilesMsg::DebugPickerQuery(query)))
            .on_submit(act(FilesMsg::DebugPickerSubmit));
        items.push(container(field).padding(ui::tokens::SP1).into());
    }
    let selected = state.selected.as_deref();
    let mut list = column![].spacing(ui::tokens::SP_H);
    for group in run_menu::groups(&state.configs, &state.picker_query) {
        list = list.push(ui::menu_group(look, group.heading));
        for item in group.items {
            list = list.push(ui::menu_item(
                look,
                Lead::None,
                item.label,
                item.hint,
                selected == Some(item.id.as_str()),
                Some(act(FilesMsg::DebugSelect(item.id))),
            ));
        }
    }
    if state.configs.is_empty() {
        items.push(said(
            look,
            if state.detecting || state.loading {
                "Looking for run configurations…"
            } else {
                state
                    .error
                    .as_deref()
                    .unwrap_or("No run configuration found in this project.")
            },
        ));
    } else {
        if run_menu::groups(&state.configs, &state.picker_query).is_empty() {
            items.push(said(look, "No configuration matches."));
        }
        let room = (app.window.height - 220.0).clamp(120.0, LIST_MAX);
        items.push(
            container(ui::named_scroll_fit(
                look,
                "files-run-configs",
                list.width(Length::Fill),
            ))
            .max_height(room)
            .into(),
        );
    }
    items.push(ui::menu_separator(look));
    items.push(action(
        look,
        ui::icons::PLUS,
        "Add configuration",
        FilesMsg::DebugPickerAdd,
    ));
    items.push(action(
        look,
        ui::icons::REFRESH,
        "Detect again",
        FilesMsg::DebugRead,
    ));
    ui::menu(look, WIDTH, items)
}
