//! Settings > HTTP.

use super::{action, line, Block, Item, Keys};
use crate::app::http::HttpMsg;
use crate::app::settings_screen::{HttpMenu, HttpSetting, SettingsMsg, MEGABYTE};
use crate::app::{App, Msg, SettingsSection};
use crate::ui::{self, icons, Kind, Look};
use dawsha_http::agent::AgentAccess;
use iced::widget::row;
use iced::{Element, Length};

const ACCESS: [(AgentAccess, &str, &str); 4] = [
    (AgentAccess::Off, "Off", "Agents cannot use HTTP, and the dawsha-http MCP server is removed from their config."),
    (AgentAccess::AskWrites, "Ask for writes", "GET, HEAD and OPTIONS to a host your saved requests use go through. Writes, new hosts, secrets and files wait for you in the session panel."),
    (AgentAccess::AskAll, "Ask for every request", "Every request an agent sends waits for your approval."),
    (AgentAccess::NeverAsk, "Never ask", "Agents send their requests straight away. They still never see secret values."),
];
const NUMBER_WIDTH: f32 = 96.0;

fn send(change: HttpSetting) -> Msg {
    Msg::SettingsScreen(SettingsMsg::Http(change))
}

fn access<'a>(app: &App, look: &Look) -> Item<'a> {
    let current = app.settings.http.access;
    let at = ACCESS
        .iter()
        .position(|(access, ..)| *access == current)
        .unwrap_or(0);
    let (_, label, text) = ACCESS[at];
    let open = app.settings_screen.http.menu == Some(HttpMenu::Access);
    let menu = open.then(|| {
        let items = ACCESS
            .iter()
            .map(|(access, label, _)| {
                ui::menu_item(
                    look,
                    ui::Lead::None,
                    *label,
                    None,
                    *access == current,
                    Some(send(HttpSetting::Access(*access))),
                )
            })
            .collect();
        ui::dropdown_panel(look, 240.0, items)
    });
    let toggle = send(HttpSetting::Menu((!open).then_some(HttpMenu::Access)));
    let trigger = ui::btn(look, Kind::Default, label)
        .trailing(ui::icons::CHEVRON_DOWN)
        .on_press(toggle.clone());
    let pick = |index: usize| Some(send(HttpSetting::Access(ACCESS[index].0)));
    line(
        look,
        "Agent access",
        Some(text.to_owned()),
        ui::dropdown(trigger, menu, send(HttpSetting::Menu(None))),
        Keys {
            activate: Some(toggle),
            back: pick(at.saturating_sub(1)),
            next: pick((at + 1).min(ACCESS.len() - 1)),
        },
    )
    .icon(icons::LOCK)
}

/// The open workspace's environments as id and name.
fn environments(app: &App) -> Vec<(String, String)> {
    app.http
        .workspace
        .as_ref()
        .and_then(|workspace| workspace["environments"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|item| {
            Some((
                item["id"].as_str()?.to_owned(),
                item["name"].as_str().unwrap_or("").to_owned(),
            ))
        })
        .collect()
}

fn trusted<'a>(app: &App, look: &Look) -> Item<'a> {
    let all = environments(app);
    let trusted = &app.settings.http.trusted;
    let mut chips = row![].spacing(ui::tokens::SP2);
    for id in trusted {
        let name = all
            .iter()
            .find(|(known, _)| known == id)
            .map_or(id.as_str(), |(_, name)| name.as_str());
        chips = chips.push(
            ui::btn(look, Kind::Default, ui::dialog::shorten(name, 24))
                .trailing(ui::icons::CLOSE)
                .on_press(send(HttpSetting::Untrust(id.clone()))),
        );
    }
    let left: Vec<&(String, String)> = all.iter().filter(|(id, _)| !trusted.contains(id)).collect();
    let open = app.settings_screen.http.menu == Some(HttpMenu::Trust) && !left.is_empty();
    let menu = open.then(|| {
        let items = left
            .iter()
            .map(|(id, name)| {
                ui::menu_item(
                    look,
                    ui::Lead::None,
                    ui::dialog::shorten(name, 28),
                    None,
                    false,
                    Some(send(HttpSetting::Trust(id.clone()))),
                )
            })
            .collect();
        ui::dropdown_panel(look, 220.0, items)
    });
    let press =
        (!left.is_empty()).then(|| send(HttpSetting::Menu((!open).then_some(HttpMenu::Trust))));
    let add = ui::btn(look, Kind::Default, "Trust an environment").on_press_maybe(press.clone());
    chips = chips.push(ui::dropdown(add, menu, send(HttpSetting::Menu(None))));
    let hint = "Agents never ask before writing in these environments.";
    Item::new(
        super::words("Trusted environments", Some(hint)),
        ui::pref_stack(
            look,
            "Trusted environments",
            Some(hint.to_owned()),
            chips.wrap(),
        ),
        Keys {
            activate: press,
            back: None,
            next: None,
        },
    )
    .icon(icons::SERVER)
}

fn number<'a>(
    look: &Look,
    title: &str,
    hint: &str,
    value: String,
    change: fn(String) -> HttpSetting,
) -> Item<'a> {
    let field: Element<'a, Msg> = iced::widget::container(
        ui::field(look, title, value)
            .on_input(move |text| send(change(text)))
            .on_submit(send(HttpSetting::Commit)),
    )
    .width(Length::Fixed(NUMBER_WIDTH))
    .into();
    line(look, title, Some(hint.to_owned()), field, Keys::default())
}

pub(super) fn blocks<'a>(app: &App, look: &Look) -> Vec<Block<'a>> {
    let typed = &app.settings_screen.http;
    let loaded = app.http.workspace.is_some();
    let storage = vec![
        number(
            look,
            "History size",
            "How many sent requests are kept on this computer.",
            typed
                .history
                .clone()
                .unwrap_or_else(|| app.settings.http.history_limit.to_string()),
            HttpSetting::History,
        )
        .icon(icons::HISTORY),
        number(
            look,
            "Body cap",
            "Megabytes. Larger responses are saved to a file instead of shown.",
            typed
                .cap
                .clone()
                .unwrap_or_else(|| (app.settings.http.body_cap / MEGABYTE).max(1).to_string()),
            HttpSetting::Cap,
        )
        .icon(icons::DOWNLOAD),
        action(
            look,
            "History",
            Some("Removes every sent request from the list. Collections stay.".into()),
            "Clear history…",
            loaded.then_some(Msg::Http(HttpMsg::AskClearHistory)),
        )
        .icon(icons::ERASER),
        action(
            look,
            "Cookies",
            Some("Empties the cookie jar for this workspace.".into()),
            "Clear cookies…",
            loaded.then_some(Msg::Http(HttpMsg::AskClearCookies)),
        )
        .icon(icons::ERASER),
    ];
    vec![
        Block::Group(
            "Agent access",
            "What agents may send without asking you.",
            vec![access(app, look), trusted(app, look)],
        ),
        Block::Group("Storage", "", storage),
    ]
}

/// The two clear questions, asked over the Settings page.
pub(super) fn questions<'a>(app: &App, look: &Look, page: Element<'a, Msg>) -> Element<'a, Msg> {
    if app.settings_section != SettingsSection::Http {
        return page;
    }
    let ask = |kind: &str, item: &str, text: &str, confirm: HttpMsg, cancel: HttpMsg| {
        ui::confirm(
            look,
            ui::Verb::Clear,
            kind,
            item,
            text,
            Msg::Http(confirm),
            Msg::Http(cancel),
        )
    };
    if app.http.confirm_clear_history {
        let count = format!("{} calls", app.http.history.len());
        let dialog = ask(
            "history",
            &count,
            "This removes every past call and its kept response.",
            HttpMsg::ConfirmClearHistory,
            HttpMsg::CancelClearHistory,
        );
        return ui::modal(look, page, dialog, Msg::Http(HttpMsg::CancelClearHistory));
    }
    if app.http.confirm_clear_cookies {
        let dialog = ask(
            "cookie jar",
            "all cookies",
            "This removes all saved cookies.",
            HttpMsg::ConfirmClearCookies,
            HttpMsg::CancelClearCookies,
        );
        return ui::modal(look, page, dialog, Msg::Http(HttpMsg::CancelClearCookies));
    }
    page
}
