//! Settings > Sessions: how sessions open, look and close, the layout's safety net and the saved prompts.

use super::behaviour;
use super::{action, choice, line, toggle, Block, Item, Keys};
use crate::app::day::DayMsg;
use crate::app::layouts::LayoutMsg;
use crate::app::saved_prompts::SavedMsg;
use crate::app::settings_screen::SettingsMsg;
use crate::app::{App, Layout, Msg};
use crate::saved_prompts::one_line;
use crate::sessions_prefs::GridStyle;
use crate::ui::{self, icons, Ink, Kind, Look, Role};
use iced::widget::{container, row};

fn send(message: SettingsMsg) -> Msg {
    Msg::SettingsScreen(message)
}

fn opening<'a>(app: &App, look: &Look) -> Vec<Item<'a>> {
    let prefs = &app.settings.sessions;
    let layouts = [
        ("Grid", Layout::Grid),
        ("Board", Layout::Board),
        ("Side panel", Layout::Panel),
    ];
    let styles = [
        ("Calm focus", GridStyle::Focus),
        ("Mission control", GridStyle::Tiles),
    ];
    vec![
        behaviour::open_as(app, look),
        behaviour::relay_in_menu(app, look),
        choice(
            look,
            "Layout when Dawsha opens",
            Some("You can switch at any time from the View menu.".into()),
            layouts
                .into_iter()
                .map(|(label, layout)| {
                    let pick = send(SettingsMsg::OpenLayout(layout));
                    (label, prefs.layout == layout, pick)
                })
                .collect(),
            true,
        )
        .icon(icons::LAYOUT),
        choice(
            look,
            "Sessions grid",
            Some("One large session with the rest beside it, or equal tiles.".into()),
            styles
                .into_iter()
                .map(|(label, style)| {
                    let pick = send(SettingsMsg::GridStyle(style));
                    (label, prefs.grid_style == style, pick)
                })
                .collect(),
            true,
        )
        .icon(icons::NAV_VIEWS),
        toggle(
            look,
            "Large session",
            Some(if prefs.focus_moves_selected {
                "On: the session you select becomes the large one.".into()
            } else {
                "Off: the large session stays put. Applies to Calm focus.".into()
            }),
            prefs.focus_moves_selected,
            Some(send(SettingsMsg::FocusMoves(!prefs.focus_moves_selected))),
        )
        .icon(icons::MAXIMIZE),
    ]
}

fn looks<'a>(app: &App, look: &Look) -> Vec<Item<'a>> {
    let s = &app.settings;
    vec![
        toggle(
            look,
            "Dim other sessions",
            Some("The session you work in stays clear.".into()),
            s.sessions.dim_others,
            Some(send(SettingsMsg::DimOthers(!s.sessions.dim_others))),
        )
        .icon(icons::DIM),
        toggle(
            look,
            "Tag colours",
            Some("Colour sessions by their tag (bug, feature, ...).".into()),
            s.color_sessions_by_tag,
            Some(send(SettingsMsg::TagColours(!s.color_sessions_by_tag))),
        )
        .icon(icons::TAG),
        toggle(
            look,
            "Tidy finished sessions",
            Some("When the pull request is merged or closed and nothing happened for an hour, the session moves to Finished in the sidebar. Nothing is deleted.".into()),
            s.tidy_finished_sessions,
            Some(send(SettingsMsg::TidyFinished(!s.tidy_finished_sessions))),
        )
        .icon(icons::HISTORY),
        behaviour::recap(app, look),
    ]
}

fn safety<'a>(app: &App, look: &Look) -> Vec<Item<'a>> {
    let on = app.settings.confirm_close;
    let shared = app.settings.warn_shared_file;
    vec![
        toggle(
            look,
            "Ask before closing",
            Some("Ask before closing a session that is still running.".into()),
            on,
            Some(Msg::SetConfirmClose(!on)),
        )
        .icon(icons::CIRCLE_ALERT),
        behaviour::carry_on(app, look),
        toggle(
            look,
            "Two agents, one file",
            Some("A note on two sessions that change the same file in the same folder.".into()),
            shared,
            Some(send(SettingsMsg::SharedFile(!shared))),
        )
        .icon(icons::CIRCLE_ALERT),
    ]
}

fn recovery<'a>(app: &App, look: &Look) -> Vec<Item<'a>> {
    let on = app.settings.agent_status.layout_snapshots;
    let keep = app.settings.agent_status.keep_missing_folders;
    vec![
        toggle(
            look,
            "Keep panes whose folder is gone",
            Some("A pane stays with a warning when its project folder was moved or deleted, instead of disappearing.".into()),
            keep,
            Some(Msg::SetKeepMissingFolders(!keep)),
        ).icon(icons::FOLDER),
        toggle(
            look,
            "Keep layout snapshots",
            Some("Saves your layout as you work, so a crash or a wrong close can be undone. The last 48 are kept, one every 15 minutes at most.".into()),
            on,
            Some(Msg::Layouts(LayoutMsg::Snapshots(!on))),
        ).icon(icons::SAVE),
        action(
            look,
            "Earlier layouts",
            Some("Opens the sessions of a saved time beside the ones open now.".into()),
            "Restore an earlier layout…",
            Some(Msg::Layouts(LayoutMsg::RestoreEarlier)),
        ).icon(icons::HISTORY),
    ]
}

fn day<'a>(app: &App, look: &Look) -> Vec<Item<'a>> {
    let on = app.settings.record_day;
    vec![
        toggle(
            look,
            "Record your day",
            Some(
                crate::system_words::on(
                    "Names, times, states and what was merged, kept on this PC for 30 days.",
                    "Names, times, states and what was merged, kept on this Mac for 30 days.",
                )
                .into(),
            ),
            on,
            Some(Msg::Day(DayMsg::Record(!on))),
        )
        .icon(icons::HISTORY),
        action(
            look,
            "Delete the record",
            Some(
                crate::system_words::on(
                    "Removes every saved day from this PC.",
                    "Removes every saved day from this Mac.",
                )
                .into(),
            ),
            "Delete the record",
            Some(Msg::Day(DayMsg::AskDelete)),
        )
        .icon(icons::HISTORY),
    ]
}

fn prompts<'a>(app: &App, look: &Look) -> Vec<Item<'a>> {
    let prompts = &app.settings.saved_prompts;
    if prompts.is_empty() {
        let none = "None yet. In a chat, type your prompt, put /save in front of it and pick Save.";
        let face = container(ui::tc(look, Role::Secondary, Ink::Text2, none))
            .padding([ui::tokens::SP3, ui::tokens::SP4]);
        return vec![Item::new("Saved prompts", face, Keys::default())];
    }
    prompts
        .iter()
        .map(|prompt| {
            let rename = Msg::Saved(SavedMsg::AskRename(prompt.id.clone()));
            let delete = Msg::Saved(SavedMsg::AskDelete(prompt.id.clone()));
            let buttons = row![
                ui::btn(look, Kind::Ghost, "Rename").on_press(rename.clone()),
                ui::btn(look, Kind::Ghost, "Delete").on_press(delete.clone()),
            ]
            .spacing(ui::tokens::SP2);
            line(
                look,
                ui::fit_text(&prompt.name, 52),
                Some(ui::fit_text(&one_line(&prompt.text), 64)),
                buttons,
                Keys {
                    activate: Some(rename),
                    back: None,
                    next: Some(delete),
                },
            )
        })
        .collect()
}

pub(super) fn blocks<'a>(app: &App, look: &Look) -> Vec<Block<'a>> {
    vec![
        Block::Group("Opening", "", opening(app, look)),
        Block::Group("Look", "", looks(app, look)),
        Block::Group(
            "In this chat",
            "The panel that lists what a chat used.",
            vec![
                behaviour::live_activity(app, look),
                behaviour::density(app, look),
            ],
        ),
        Block::Group("Safety", "", safety(app, look)),
        Block::Group("Your day", "For Play the day on Home.", day(app, look)),
        Block::Group("Layout recovery", "", recovery(app, look)),
        Block::Group(
            "Saved prompts",
            "Pick one from the / list in a chat to insert it.",
            prompts(app, look),
        ),
    ]
}
