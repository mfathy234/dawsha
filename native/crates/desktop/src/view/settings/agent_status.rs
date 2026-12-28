//! Settings > Agent status: the detection rules and what agents may do with Dawsha.

use super::{line, Block, Keys};
use crate::app::{App, Msg};
use crate::ui::{self, icons, Look};
use iced::widget::row;

fn rules<'a>(app: &App, look: &Look) -> Vec<Block<'a>> {
    let state = &app.agent_settings;
    let group = |item| {
        Block::Group(
            "Detection rules",
            "How Dawsha recognises working, waiting and asking in a terminal.",
            vec![item],
        )
    };
    let Some(info) = &state.rules_info else {
        return vec![group(
            line(
                look,
                "Rules file",
                None,
                ui::loading(look, "Checking agent rules…"),
                Keys::default(),
            )
            .icon(icons::FILE),
        )];
    };
    let count = if info.exists {
        format!(
            "{} built-in rules and {} loaded.",
            info.built_in, info.loaded
        )
    } else {
        format!(
            "{} built-in rules loaded. Your file is created when you press Open file.",
            info.built_in
        )
    };
    let buttons = row![
        ui::btn(look, ui::Kind::Default, "Open file").on_press(Msg::OpenAgentRules),
        ui::btn(look, ui::Kind::Default, "Reload")
            .on_press_maybe((!state.rules_busy).then_some(Msg::ReloadAgentRules)),
    ]
    .spacing(ui::tokens::SP2);
    let mut blocks = vec![group(
        line(
            look,
            "Rules file",
            Some(format!("{}\n{count}", info.path.display())),
            buttons,
            Keys {
                activate: Some(Msg::OpenAgentRules),
                back: None,
                next: (!state.rules_busy).then_some(Msg::ReloadAgentRules),
            },
        )
        .icon(icons::FILE),
    )];
    for error in &info.errors {
        blocks.push(Block::Free(ui::callout(
            look,
            ui::Severity::Error,
            error.clone(),
            None,
        )));
    }
    blocks
}

pub(super) fn blocks<'a>(app: &App, look: &Look) -> Vec<Block<'a>> {
    let mut blocks = rules(app, look);
    blocks.push(Block::Group(
        "Agents controlling Dawsha",
        "Agents in Dawsha panes can open panes, send prompts to other agents and wait for them, through the dawsha agent command. Off unless you turn it on.",
        crate::view::agent_control::settings_rows(app, look),
    ));
    blocks
}
