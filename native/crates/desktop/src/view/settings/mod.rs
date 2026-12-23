//! The Settings screen: the section menu, the heading and one section at a time.

mod about;
mod accounts;
mod agent_status;
mod agents;
mod app_style;
mod appearance;
mod behaviour;
mod features;
mod general;
mod highlights;
mod http;
mod import;
mod instructions;
mod menu;
mod notifications;
mod project_setup;
mod remote;
mod search;
mod shortcuts;
mod updates;

use super::stops::Stops;
use crate::app::{App, Msg, SettingsSection};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, SegStyle};
use iced::widget::{column, container, row, Column};
use iced::{Element, Length};
use search::heading;

pub(super) use behaviour::theme_picker;
pub use highlights::dialog as highlight_dialog;

/// The question Remote access is asking, while its page is open.
pub(super) fn remote_dialog(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    (app.settings_section == SettingsSection::RemoteAccess)
        .then(|| remote::dialog(app, &Look::new(p)))
        .flatten()
}
pub use search::first_match;

/// The widest the page's column runs.
const PAGE_WIDTH: f32 = 640.0;

/// What Enter, Space and the arrows do on a row.
#[derive(Debug, Clone, Default)]
pub struct Keys {
    /// Enter and Space.
    pub activate: Option<Msg>,
    /// The left arrow.
    pub back: Option<Msg>,
    /// The right arrow.
    pub next: Option<Msg>,
}

impl Keys {
    fn press(message: Option<Msg>) -> Self {
        Self {
            activate: message,
            back: None,
            next: None,
        }
    }

    fn any(&self) -> bool {
        self.activate.is_some() || self.back.is_some() || self.next.is_some()
    }
}

/// One row of a panel, with the words "Find in Settings" reads.
pub(super) struct Item<'a> {
    words: String,
    face: Element<'a, Msg>,
    keys: Keys,
}

impl<'a> Item<'a> {
    pub(super) fn new(
        words: impl Into<String>,
        face: impl Into<Element<'a, Msg>>,
        keys: Keys,
    ) -> Self {
        Self {
            words: words.into(),
            face: face.into(),
            keys,
        }
    }
}

/// One part of a section, top to bottom.
pub(super) enum Block<'a> {
    /// Rows in one card.
    Panel(Vec<Item<'a>>),
    /// Anything that stands on its own.
    Free(Element<'a, Msg>),
    /// The keyboard stops of the free parts before it.
    Stops(Vec<Msg>),
}

/// A part that stands on its own, with its keyboard stops.
fn stopped<'a>(build: impl FnOnce(&Stops) -> Element<'a, Msg>, app: &App) -> Vec<Block<'a>> {
    let stops = Stops::new(app.settings_screen.focus);
    let element = build(&stops);
    vec![Block::Free(element), Block::Stops(stops.into_presses())]
}

pub(super) fn words(title: &str, hint: Option<&str>) -> String {
    format!("{title} {}", hint.unwrap_or_default())
}

/// A title, its sentence and a control.
pub(super) fn line<'a>(
    look: &Look,
    title: impl Into<String>,
    hint: Option<String>,
    control: impl Into<Element<'a, Msg>>,
    keys: Keys,
) -> Item<'a> {
    let title = title.into();
    let words = words(&title, hint.as_deref());
    Item::new(words, ui::pref_row(look, title, hint, control), keys)
}

/// A row with a switch; `None` shows it switched off and locked.
pub(super) fn toggle<'a>(
    look: &Look,
    title: impl Into<String>,
    hint: Option<String>,
    on: bool,
    change: Option<Msg>,
) -> Item<'a> {
    let send = change.clone();
    let switch = ui::toggle_maybe(
        look,
        on,
        send.map(|message| Box::new(move |_| message.clone()) as Box<dyn Fn(bool) -> Msg>),
    );
    line(look, title, hint, switch, Keys::press(change))
}

/// A row with a choice between a few modes; `enabled` false locks them.
pub(super) fn choice<'a>(
    look: &Look,
    title: impl Into<String>,
    hint: Option<String>,
    options: Vec<(&'static str, bool, Msg)>,
    enabled: bool,
) -> Item<'a> {
    let at = options
        .iter()
        .position(|(_, chosen, _)| *chosen)
        .unwrap_or(0);
    let count = options.len().max(1);
    let pick = |index: usize| {
        options
            .get(index)
            .filter(|_| enabled)
            .map(|(_, _, message)| message.clone())
    };
    let keys = Keys {
        activate: pick((at + 1) % count),
        back: pick(at.saturating_sub(1)),
        next: pick((at + 1).min(count - 1)),
    };
    let segments = options
        .into_iter()
        .map(|(label, chosen, message)| {
            ui::segment_maybe(label, chosen, enabled.then_some(message))
        })
        .collect();
    let control = ui::segmented(look, SegStyle::Quiet, true, segments);
    line(look, title, hint, control, keys)
}

/// A row with one button.
pub(super) fn action<'a>(
    look: &Look,
    title: impl Into<String>,
    hint: Option<String>,
    label: impl Into<String>,
    message: Option<Msg>,
) -> Item<'a> {
    let button = ui::btn(look, Kind::Default, label).on_press_maybe(message.clone());
    line(look, title, hint, button, Keys::press(message))
}

/// A muted heading between rows of one card.
pub(super) fn subhead<'a>(
    look: &Look,
    text: &'static str,
    trailing: Option<Element<'a, Msg>>,
) -> Item<'a> {
    Item::new(
        text,
        ui::subhead(look, text, trailing.into_iter().collect()),
        Keys::default(),
    )
}

/// The parts of the open section.
fn blocks<'a>(app: &'a App, p: Palette) -> Vec<Block<'a>> {
    let look = Look::new(p);
    match app.settings_section {
        SettingsSection::General => general::blocks(app, &look),
        SettingsSection::Shortcuts => shortcuts::blocks(app, &look),
        SettingsSection::Appearance => appearance::blocks(app, &look),
        SettingsSection::Notifications => notifications::blocks(app, &look),
        SettingsSection::Agents => agents::blocks(app, &look),
        SettingsSection::AgentStatus => agent_status::blocks(app, &look),
        SettingsSection::Http => http::blocks(app, &look),
        SettingsSection::Accounts => accounts::blocks(app, &look),
        SettingsSection::ConnectedAccounts => stopped(
            |stops| super::connected_accounts::stopped_section(app, p, stops),
            app,
        ),
        SettingsSection::Mcp => stopped(|stops| super::mcp::mcp_body(app, p, stops), app),
        SettingsSection::ClaudeFeatures => features::blocks(app, &look),
        SettingsSection::ProjectSetup => {
            stopped(|stops| project_setup::card(app, look, stops), app)
        }
        SettingsSection::Instructions => stopped(|stops| instructions::card(app, p, stops), app),
        SettingsSection::Import => import::blocks(&look),
        SettingsSection::Updates => updates::blocks(app, &look),
        SettingsSection::About => about::blocks(&look),
        SettingsSection::RemoteAccess => vec![Block::Free(remote::section(app, &look))],
    }
}

/// Keeps the rows that hold every word of the search, unless the section itself is what matched.
fn found(app: &App, item: &Item<'_>) -> bool {
    let query = &app.settings_screen.query;
    query.trim().is_empty()
        || search::heading_matches(query, app.settings_section)
        || search::matches(query, &item.words)
}

/// What the keyboard can act on in the open section, top to bottom.
pub fn row_keys(app: &App) -> Vec<Keys> {
    let p = crate::theme::palette_of(&app.settings);
    let mut keys = Vec::new();
    for block in blocks(app, p) {
        match block {
            Block::Panel(items) => keys.extend(
                items
                    .into_iter()
                    .filter(|item| found(app, item) && item.keys.any())
                    .map(|item| item.keys),
            ),
            Block::Stops(presses) => {
                keys.extend(presses.into_iter().map(|press| Keys::press(Some(press))))
            }
            Block::Free(_) => {}
        }
    }
    keys
}

fn body<'a>(app: &'a App, p: Palette) -> Column<'a, Msg> {
    let look = Look::new(p);
    let query = app.settings_screen.query.trim();
    let mut column = column![].spacing(ui::tokens::SP3);
    let mut position = 0;
    for block in blocks(app, p) {
        match block {
            Block::Free(element) => column = column.push(element),
            Block::Stops(presses) => position += presses.len(),
            Block::Panel(items) => {
                let mut rows = Vec::new();
                for item in items.into_iter().filter(|item| found(app, item)) {
                    let mut focused = false;
                    if item.keys.any() {
                        focused = app.settings_screen.focus == Some(position);
                        position += 1;
                    }
                    let marked =
                        !query.is_empty() && !search::heading_matches(query, app.settings_section);
                    rows.push(ui::row_mark(&look, item.face, focused, marked));
                }
                if !rows.is_empty() {
                    column = column.push(ui::panel(&look, rows));
                }
            }
        }
    }
    column
}

pub(super) fn settings_page(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let (title, lede) = heading(app.settings_section);
    let mut section = column![column![
        ui::t(&look, Role::SectionTitle, title),
        ui::tc(&look, Role::Secondary, Ink::Text2, lede)
    ]
    .spacing(ui::tokens::SP2)]
    .spacing(ui::tokens::SP3);
    if let Some(error) = &app.settings_screen.error {
        section = section.push(ui::callout(&look, ui::Severity::Error, error.clone(), None));
    }
    section = section.push(body(app, p));
    let header = column![
        container(
            column![
                ui::t(&look, Role::PageTitle, "Settings"),
                ui::tc(
                    &look,
                    Role::Secondary,
                    Ink::Text2,
                    "Preferences for Dawsha."
                )
            ]
            .spacing(ui::tokens::SP1)
        )
        .width(Length::Fill)
        .padding([ui::tokens::SP3, ui::tokens::SP7]),
        ui::seam(&look),
    ];
    let content = column![
        header,
        ui::settings_scroll(&look, scroll_id(), container(section).max_width(PAGE_WIDTH)),
    ]
    .width(Length::Fill)
    .height(Length::Fill);
    let page = row![menu::menu(app, &look), content].height(Length::Fill);
    let page: Element<'_, Msg> = match app.font_menu {
        Some(slot) => iced::widget::stack![page, appearance::font_popup(app, &look, slot)].into(),
        None => page.into(),
    };
    let page = http::questions(app, &look, page);
    ui::region(p.bg, page)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// The Settings page's scroll area.
pub fn scroll_id() -> iced::widget::Id {
    iced::widget::Id::new("settings-page")
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    use crate::settings::Settings;

    #[test]
    fn sections_follow_electron_names_order_and_introductions() {
        let names: Vec<&str> = SettingsSection::ALL
            .into_iter()
            .map(|section| heading(section).0)
            .collect();
        assert_eq!(
            names,
            [
                "General",
                "Keyboard shortcuts",
                "Appearance",
                "Notifications",
                "Agents",
                "Agent status",
                "HTTP",
                "Accounts",
                "Connected accounts",
                "MCP",
                "Claude Code features",
                "Project setup",
                "Instructions",
                "Import",
                "Remote access",
                "Updates",
                "About",
            ]
        );
        assert_eq!(
            heading(SettingsSection::Accounts).1,
            "Claude logins Dawsha can switch between. Stored encrypted on this computer."
        );
        assert_eq!(
            heading(SettingsSection::Appearance).1,
            "How Dawsha looks. Changes apply at once."
        );
    }

    #[test]
    fn settings_rows_neither_overlap_nor_cut_their_words() {
        let mut found = Vec::new();
        for width in [728.0, 1000.0, 1328.0] {
            for section in SettingsSection::ALL {
                let mut app = App::new(None, String::new(), Settings::default());
                app.settings_section = section;
                let element = settings_page(&app, crate::theme::palette_of(&app.settings));
                for problem in crate::view::layout_check::problems(element, width, 780.0) {
                    found.push(format!("{section:?} at {width}: {problem}"));
                }
            }
        }
        assert!(found.is_empty(), "{}", found.join("\n"));
    }
}
