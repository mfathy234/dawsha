//! Settings > Agent status: the detection rules and what agents may do with Dawsha.

use super::{action, line, subhead, toggle, Block, Keys};
use crate::app::layouts::LayoutMsg;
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

fn layout<'a>(app: &App, look: &Look) -> Block<'a> {
    let on = app.settings.agent_status.layout_snapshots;
    let keep = app.settings.agent_status.keep_missing_folders;
    Block::Panel(vec![
        subhead(look, "Your layout", None),
        toggle(
            look,
            "Keep panes whose folder is gone, with a warning",
            Some("A pane stays in your layout with a warning when its project folder was moved or deleted, instead of disappearing.".into()),
            keep,
            Some(Msg::SetKeepMissingFolders(!keep)),
        ),
        toggle(
            look,
            "Keep layout snapshots",
            Some("Dawsha saves your layout as you work, so a crash or a wrong close can be undone. The last 48 are kept, one every 15 minutes at most.".into()),
            on,
            Some(Msg::Layouts(LayoutMsg::Snapshots(!on))),
        ),
        action(
            look,
            "Earlier layouts",
            Some("Opens the sessions of a saved time beside the ones open now.".into()),
            "Restore an earlier layout…",
            Some(Msg::Layouts(LayoutMsg::RestoreEarlier)),
        ),
    ])
}

pub(super) fn blocks<'a>(app: &App, look: &Look) -> Vec<Block<'a>> {
    let mut blocks = rules(app, look);
    blocks.push(layout(app, look));
    blocks.push(Block::Panel(crate::view::agent_control::settings_rows(
        app, look,
    )));
    blocks
}
