//! Settings > Agent status: the detection rules and what agents may do with Dawsha.

use super::{line, subhead, Block, Keys};
use crate::app::{App, Msg};
use crate::ui::{self, Look};
use iced::widget::row;

fn rules<'a>(app: &App, look: &Look) -> Vec<Block<'a>> {
    let state = &app.agent_settings;
    let mut items = vec![subhead(look, "Detection rules", None)];
    let Some(info) = &state.rules_info else {
        items.push(line(
            look,
            "Rules file",
            None,
            ui::loading(look, "Checking agent rules…"),
            Keys::default(),
        ));
        return vec![Block::Panel(items)];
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
    items.push(line(
        look,
        "Rules file",
        Some(format!("{}\n{count}", info.path.display())),
        buttons,
        Keys {
            activate: Some(Msg::OpenAgentRules),
            back: None,
            next: (!state.rules_busy).then_some(Msg::ReloadAgentRules),
        },
    ));
    let mut blocks = vec![Block::Panel(items)];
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
    blocks.push(Block::Panel(crate::view::agent_control::settings_rows(
        app, look,
    )));
    blocks
}
