//! Settings > Accounts: what Dawsha does near a limit and with open tabs on a switch.

use crate::app::Msg;
use crate::ui::{self, Look, SegStyle};
use dawsha_accounts::AccountSettings;
use iced::widget::column;
use iced::Element;

pub(super) fn account_preferences(
    preferences: &AccountSettings,
    look: Look,
) -> Element<'static, Msg> {
    let near = near_limit_choice(preferences, look);
    let window = window_choice(preferences, look);
    let pick = pick_choice(preferences, look);
    let open_tabs = open_tabs_choice(preferences, look);
    let threshold = threshold_choice(preferences, look);
    let content = column![
        ui::setting_row(&look, "Near limit", None, near),
        ui::setting_row(&look, "Threshold", None, threshold),
        ui::setting_row(&look, "Watch window", None, window),
        ui::setting_row(&look, "Choose account by", None, pick),
        ui::setting_row(&look, "Open Claude tabs on a switch", None, open_tabs),
        ui::check(
            &look,
            "Show the account switcher on the main screen",
            preferences.show_in_topbar,
            {
                let next = preferences.clone();
                move |on| {
                    let mut next = next.clone();
                    next.show_in_topbar = on;
                    Msg::AccountSettingsChanged(next)
                }
            }
        ),
        ui::check(
            &look,
            "Fetch saved account limits",
            preferences.fetch_limits,
            {
                let next = preferences.clone();
                move |on| {
                    let mut next = next.clone();
                    next.fetch_limits = on;
                    Msg::AccountSettingsChanged(next)
                }
            }
        ),
    ]
    .spacing(ui::tokens::SP2);
    ui::card_headed(&look, "Account switching", vec![], content).into()
}

fn near_limit_choice(preferences: &AccountSettings, look: Look) -> Element<'static, Msg> {
    use dawsha_accounts::NearLimit;
    ui::segmented(
        &look,
        SegStyle::Quiet,
        true,
        vec![
            ui::segment(
                "Off",
                preferences.near_limit == NearLimit::Off,
                preference_message(preferences, |s| s.near_limit = NearLimit::Off),
            ),
            ui::segment(
                "Suggest",
                preferences.near_limit == NearLimit::Suggest,
                preference_message(preferences, |s| s.near_limit = NearLimit::Suggest),
            ),
            ui::segment(
                "Auto",
                preferences.near_limit == NearLimit::Auto,
                preference_message(preferences, |s| s.near_limit = NearLimit::Auto),
            ),
        ],
    )
}

fn window_choice(preferences: &AccountSettings, look: Look) -> Element<'static, Msg> {
    use dawsha_accounts::WindowChoice;
    ui::segmented(
        &look,
        SegStyle::Quiet,
        true,
        vec![
            ui::segment(
                "5-hour",
                preferences.window == WindowChoice::FiveHour,
                preference_message(preferences, |s| s.window = WindowChoice::FiveHour),
            ),
            ui::segment(
                "Weekly",
                preferences.window == WindowChoice::SevenDay,
                preference_message(preferences, |s| s.window = WindowChoice::SevenDay),
            ),
            ui::segment(
                "Either",
                preferences.window == WindowChoice::Either,
                preference_message(preferences, |s| s.window = WindowChoice::Either),
            ),
        ],
    )
}

fn pick_choice(preferences: &AccountSettings, look: Look) -> Element<'static, Msg> {
    use dawsha_accounts::PickBy;
    ui::segmented(
        &look,
        SegStyle::Quiet,
        true,
        vec![
            ui::segment(
                "Most room",
                preferences.pick_by == PickBy::Headroom,
                preference_message(preferences, |s| s.pick_by = PickBy::Headroom),
            ),
            ui::segment(
                "List order",
                preferences.pick_by == PickBy::Order,
                preference_message(preferences, |s| s.pick_by = PickBy::Order),
            ),
        ],
    )
}

fn open_tabs_choice(preferences: &AccountSettings, look: Look) -> Element<'static, Msg> {
    use dawsha_accounts::OpenTabs;
    ui::segmented(
        &look,
        SegStyle::Quiet,
        true,
        vec![
            ui::segment(
                "Ask",
                preferences.open_tabs == OpenTabs::Ask,
                preference_message(preferences, |s| s.open_tabs = OpenTabs::Ask),
            ),
            ui::segment(
                "Resume them",
                preferences.open_tabs == OpenTabs::Restart,
                preference_message(preferences, |s| s.open_tabs = OpenTabs::Restart),
            ),
            ui::segment(
                "Leave running",
                preferences.open_tabs == OpenTabs::Leave,
                preference_message(preferences, |s| s.open_tabs = OpenTabs::Leave),
            ),
        ],
    )
}

fn threshold_choice(preferences: &AccountSettings, look: Look) -> Element<'static, Msg> {
    ui::segmented(
        &look,
        SegStyle::Quiet,
        true,
        [70.0, 80.0, 90.0, 95.0]
            .into_iter()
            .map(|value| {
                ui::segment(
                    format!("{value:.0}%"),
                    preferences.threshold == value,
                    preference_message(preferences, |s| s.threshold = value),
                )
            })
            .collect(),
    )
}

fn preference_message(
    preferences: &AccountSettings,
    change: impl FnOnce(&mut AccountSettings),
) -> Msg {
    let mut next = preferences.clone();
    change(&mut next);
    Msg::AccountSettingsChanged(next)
}
