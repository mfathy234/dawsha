//! Settings > Updates.

use super::{action, choice, line, toggle, Block, Keys};
use crate::app::settings_screen::SettingsMsg;
use crate::app::{App, Msg};
use crate::services::now_millis;
use crate::ui::{self, icons, Kind, Look, Role};
use crate::update_check::Channel;
use crate::updates::{status_line, UpdateMode, UpdateStatus};
use iced::widget::row;

pub(super) fn blocks<'a>(app: &App, look: &Look) -> Vec<Block<'a>> {
    let state = &app.update;
    let version = crate::app_info::app_info().version;
    let busy = matches!(
        state.status,
        UpdateStatus::Checking | UpdateStatus::Downloading
    );
    let check = (state.mode != UpdateMode::Dev && !busy).then_some(Msg::CheckUpdates);
    let offer = match state.status {
        UpdateStatus::Available if state.mode == UpdateMode::Portable => {
            Some(("Download the new zip", Msg::ShowUpdateOffer))
        }
        UpdateStatus::Available => Some(("Download and install", Msg::ShowUpdateOffer)),
        UpdateStatus::Ready => Some(("Install and restart", Msg::UpdatePressed)),
        UpdateStatus::Error => Some(("Try again", Msg::UpdatePressed)),
        _ => None,
    };
    let mut buttons = row![].spacing(ui::tokens::SP2);
    if let Some((label, message)) = &offer {
        buttons = buttons.push(ui::btn(look, Kind::Primary, *label).on_press(message.clone()));
    }
    buttons = buttons.push(
        ui::btn(
            look,
            Kind::Default,
            if state.status == UpdateStatus::Checking {
                "Checking…"
            } else {
                "Check now"
            },
        )
        .on_press_maybe(check.clone()),
    );
    let now = u64::try_from(now_millis()).unwrap_or(0);
    let automatic = app.settings.auto_update_check;
    let channel = app.settings.update_channel;
    let pick = |label, value| {
        (
            label,
            channel == value,
            Msg::SettingsScreen(SettingsMsg::UpdateChannel(value)),
        )
    };
    let channel_hint = match channel {
        Channel::Stable => "Finished releases only.",
        Channel::Preview => "Early builds too, whichever is newest. They may have more faults.",
    };
    let checking = vec![
        toggle(
            look,
            "Automatic checks",
            Some("Check for new Dawsha versions in the background.".into()),
            automatic,
            Some(Msg::SettingsScreen(SettingsMsg::AutoUpdateCheck(
                !automatic,
            ))),
        )
        .icon(icons::CLOCK),
        choice(
            look,
            "Update channel",
            Some(channel_hint.into()),
            vec![
                pick("Stable", Channel::Stable),
                pick("Preview", Channel::Preview),
            ],
            true,
        )
        .icon(icons::BRANCH),
    ];
    let mut rows = vec![
        line(
            look,
            "Current version",
            None,
            ui::t(look, Role::Mono, version),
            Keys::default(),
        )
        .icon(icons::INFO),
        line(
            look,
            "Status",
            Some(status_line(state, now)),
            buttons,
            Keys::press(offer.map(|(_, message)| message).or(check)),
        )
        .icon(icons::REFRESH),
        action(
            look,
            "What's new",
            Some("The notes for this version, with the older ones on request.".into()),
            "Show what's new",
            Some(Msg::WhatsNew(Some(false))),
        )
        .icon(icons::NAV_BRIEF),
    ];
    if let Some(back) = app
        .update_back
        .as_ref()
        .filter(|_| state.mode == UpdateMode::Installed && !busy)
    {
        rows.push(
            action(
                look,
                "Go back to stable",
                Some(format!(
                    "You have {}, a preview. The newest stable version is {}.",
                    state.current_version, back.version
                )),
                format!("Go back to {}", back.version),
                Some(Msg::AskGoBack),
            )
            .icon(icons::HISTORY),
        );
    }
    vec![
        Block::Group("Version", "", rows),
        Block::Group("Checking", "", checking),
    ]
}
