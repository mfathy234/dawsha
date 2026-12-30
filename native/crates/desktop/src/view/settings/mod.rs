//! The Settings screen: the section menu, the heading and one section at a time.

mod about;
mod accounts;
mod agent_status;
mod agents;
mod app_style;
mod appearance;
mod behaviour;
mod family;
mod features;
mod general;
mod highlights;
mod history;
mod http;
mod import;
mod instructions;
mod menu;
mod notifications;
mod pages;
mod project_setup;
mod remote;
mod reset;
mod search;
mod sessions;
mod shortcuts;
mod terminal;
mod updates;
mod workshop;

use super::stops::Stops;
use crate::app::settings_screen::SettingsMsg;
use crate::app::{App, Msg, SettingsSection};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, SegStyle};
use iced::widget::{column, container, row, Column};
use iced::{Element, Length};
use search::heading;

pub use highlights::dialog as highlight_dialog;

/// The question Remote access is asking, while its page is open.
pub(super) fn remote_dialog(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    (app.settings_section == SettingsSection::RemoteAccess)
        .then(|| remote::dialog(app, &Look::new(p)))
        .flatten()
}
pub use menu::{menu_id, open_tab_id};
pub use reset::layer as reset_layer;
pub use search::first_match;

/// The widest the page's column runs.
const PAGE_WIDTH: f32 = 1100.0;

/// How wide the page's column, and so each card, is in this window.
fn page_width(app: &App) -> f32 {
    (app.window.width - menu::WIDTH - 2.0 * ui::tokens::SP7).min(PAGE_WIDTH)
}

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
    pub(super) fn press(message: Option<Msg>) -> Self {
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
    icon: Option<ui::icons::Icon>,
    /// Whether the words of the row line up with those of the rows that have an icon.
    led: bool,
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
            icon: None,
            led: false,
        }
    }

    /// Leads the row with `icon`.
    pub(super) fn icon(mut self, icon: ui::icons::Icon) -> Self {
        self.icon = Some(icon);
        self.led = true;
        self
    }

    /// More words a search finds the row by: what it was called before.
    pub(super) fn also(mut self, words: &str) -> Self {
        self.words.push('\n');
        self.words.push_str(words);
        self
    }
}

/// One part of a section, top to bottom.
pub(super) enum Block<'a> {
    /// Rows in one card with their title and sentence; all go when a search finds none of them.
    Group(&'static str, &'static str, Vec<Item<'a>>),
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

/// What a search reads of a row: its title on the first line, then its sentence.
pub(super) fn words(title: &str, hint: Option<&str>) -> String {
    format!("{title}\n{}", hint.unwrap_or_default())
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
    Item {
        led: true,
        ..Item::new(words, ui::pref_row(look, title, hint, control), keys)
    }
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
    let control = ui::segmented(look, SegStyle::Tinted, false, segments);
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

/// The parts of the open section.
fn blocks<'a>(app: &'a App, p: Palette) -> Vec<Block<'a>> {
    let look = Look::new(p);
    match app.settings_section {
        SettingsSection::General => general::blocks(app, &look),
        SettingsSection::Appearance => appearance::blocks(app, &look),
        SettingsSection::Shortcuts => shortcuts::blocks(app, &look),
        SettingsSection::Notifications => notifications::blocks(app, &look),
        SettingsSection::Sessions => sessions::blocks(app, &look),
        SettingsSection::Terminal => terminal::blocks(app, &look),
        SettingsSection::History => history::blocks(app, &look),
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
        SettingsSection::Import => import::blocks(app, &look),
        SettingsSection::Updates => updates::blocks(app, &look),
        SettingsSection::About => about::blocks(&look),
        SettingsSection::RemoteAccess => vec![Block::Free(remote::section(app, &look))],
    }
}

/// Keeps the rows that hold every word of the search, unless the section itself is what matched.
fn found(app: &App, group: &str, item: &Item<'_>) -> bool {
    let query = &app.settings_screen.query;
    query.trim().is_empty()
        || search::heading_matches(query, app.settings_section)
        || search::matches(query, &format!("{group} {}", item.words))
}

/// What the keyboard can act on in the open section, top to bottom.
pub fn row_keys(app: &App) -> Vec<Keys> {
    let p = crate::theme::palette_of(&app.settings);
    let mut keys = Vec::new();
    for block in blocks(app, p) {
        match block {
            Block::Group(title, _, items) => keys.extend(
                items
                    .into_iter()
                    .filter(|item| found(app, title, item) && item.keys.any())
                    .map(|item| item.keys),
            ),
            Block::Stops(presses) => {
                keys.extend(presses.into_iter().map(|press| Keys::press(Some(press))))
            }
            Block::Free(_) => {}
        }
    }
    // Last, because it comes and goes with the settings, and the rows must keep their places.
    keys.extend(
        reset::press(app)
            .flatten()
            .map(|press| Keys::press(Some(press))),
    );
    keys
}

/// The place in [`row_keys`] of the first setting the search found.
pub fn first_found(app: &App) -> Option<usize> {
    if app.settings_screen.query.trim().is_empty() {
        return None;
    }
    let mut at = 0;
    for block in blocks(app, crate::theme::palette_of(&app.settings)) {
        match block {
            Block::Group(title, _, items) => {
                let hit = |item: &Item<'_>| found(app, title, item) && item.keys.any();
                if items.iter().any(hit) {
                    return Some(at);
                }
            }
            Block::Stops(presses) => at += presses.len(),
            Block::Free(_) => {}
        }
    }
    (at > 0).then_some(0)
}

/// What the page shows when no section holds the words typed.
fn nothing_found<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let clear = Msg::SettingsScreen(SettingsMsg::Search(String::new()));
    let query = ui::fit_text(app.settings_screen.query.trim(), 40);
    ui::empty(
        look,
        format!("Nothing found for \u{201c}{query}\u{201d}"),
        "Try another word, or clear the search to see every setting.",
        vec![ui::btn(look, Kind::Default, "Clear search")
            .on_press(clear)
            .into()],
    )
}

fn body<'a>(app: &'a App, p: Palette) -> Column<'a, Msg> {
    let look = Look::new(p);
    let query = app.settings_screen.query.trim();
    let marked = !query.is_empty() && !search::heading_matches(query, app.settings_section);
    let mut column = column![].spacing(ui::tokens::SP7);
    let mut position = 0;
    for (place, block) in blocks(app, p).into_iter().enumerate() {
        match block {
            Block::Free(element) => column = column.push(element),
            Block::Stops(presses) => position += presses.len(),
            Block::Group(title, hint, items) => {
                let shown: Vec<_> = items
                    .into_iter()
                    .filter(|item| found(app, title, item))
                    .collect();
                let last = shown.len().saturating_sub(1);
                let led = shown.iter().any(|item| item.icon.is_some());
                let mut rows = Vec::new();
                for (row, item) in shown.into_iter().enumerate() {
                    let mut focused = false;
                    if item.keys.any() {
                        focused = app.settings_screen.focus == Some(position);
                        position += 1;
                    }
                    let ends = (row == 0, row == last);
                    let face = if led && item.led {
                        ui::led_row(&look, item.icon, item.face)
                    } else {
                        item.face
                    };
                    let row = ui::row_mark(&look, face, focused, marked, ends);
                    rows.push(if focused {
                        container(row).id(focus_id()).into()
                    } else {
                        row
                    });
                }
                if !rows.is_empty() {
                    let card = ui::panel(&look, rows);
                    let group = container(ui::pref_group(&look, title, hint, card));
                    // Named, so the page can stay where it is when a group over this one grows.
                    let name = format!("group:{:?}:{place}:{title}", app.settings_section);
                    column = column.push(group.id(iced::widget::Id::from(name)));
                }
            }
        }
    }
    column
}

/// The page's reset button, with the ring while the keyboard is on it.
fn reset_button<'a>(app: &App, look: &Look) -> Option<Element<'a, Msg>> {
    let press = reset::press(app)?;
    let last = |at| at + 1 == row_keys(app).len();
    let focused = press.is_some() && app.settings_screen.focus.is_some_and(last);
    let button = reset::control(look, press);
    let button = ui::focus_ring(look, focused, ui::tokens::R_PILL, button);
    Some(if focused {
        container(button).id(focus_id()).into()
    } else {
        button
    })
}

/// The page's title and sentence, with its reset at their end.
fn head<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let (title, lede) = heading(app.settings_section);
    let words = column![
        ui::t(look, Role::Display, title),
        container(ui::tc(look, Role::Body, Ink::Text2, lede)).max_width(ui::tokens::MEASURE)
    ]
    .spacing(ui::tokens::SP2);
    row![container(words).width(Length::Fill)]
        .push(reset_button(app, look))
        .spacing(ui::tokens::SP5)
        .align_y(iced::Alignment::Center)
        .into()
}

/// `part` in the middle of the page, no wider than it reads well.
fn centred<'a>(part: Element<'a, Msg>) -> Element<'a, Msg> {
    container(container(part).max_width(PAGE_WIDTH))
        .center_x(Length::Fill)
        .into()
}

pub(super) fn settings_page(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let section: Element<'_, Msg> = if search::sections(&app.settings_screen.query).is_empty() {
        nothing_found(app, &look)
    } else {
        column![head(app, &look), body(app, p)]
            .spacing(ui::tokens::SP7)
            .width(Length::Fill)
            .into()
    };
    let scroll = ui::settings_scroll(&look, scroll_id(), centred(section));
    let scroll = ui::steady(scroll_id(), scroll);
    // Over the scroll area, so it is seen wherever the page stands.
    let failed = app.settings_screen.error.as_ref().map(|error| {
        let callout = ui::callout(&look, ui::Severity::Error, error.clone(), None);
        container(centred(callout)).padding(iced::Padding {
            top: ui::tokens::SP4,
            right: ui::tokens::SP7,
            bottom: 0.0,
            left: ui::tokens::SP7,
        })
    });
    let page = row![
        menu::menu(app, &look),
        column![failed, scroll].width(Length::Fill)
    ]
    .height(Length::Fill);
    let page = http::questions(app, &look, page.into());
    ui::region(look.page_fill(), page)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// The Pages card, as "Choose pages…" scrolls to it.
pub const PAGES_CARD: &str = "settings-pages";

/// The Settings page's scroll area.
pub fn scroll_id() -> iced::widget::Id {
    iced::widget::Id::new("settings-page")
}

/// The row or control the keyboard is on.
pub fn focus_id() -> iced::widget::Id {
    iced::widget::Id::new(FOCUS)
}

pub(super) const FOCUS: &str = "settings-focus";

#[cfg(test)]
mod layout_tests {
    use super::*;
    use crate::settings::Settings;

    #[test]
    fn settings_rows_neither_overlap_nor_cut_their_words() {
        let mut found = Vec::new();
        for width in [960.0, 1024.0, 1280.0, 1366.0, 1440.0, 1920.0, 2560.0] {
            for section in SettingsSection::ALL {
                let mut app = App::new(None, String::new(), Settings::default());
                app.window.width = width;
                app.settings_section = section;
                let element = settings_page(&app, crate::theme::palette_of(&app.settings));
                for problem in crate::view::layout_check::problems(element, width, 780.0) {
                    found.push(format!("{section:?} at {width}: {problem}"));
                }
            }
        }
        assert!(found.is_empty(), "{}", found.join("\n"));
    }

    fn send(app: &mut App, message: SettingsMsg) {
        let _ = crate::app::update(app, Msg::SettingsScreen(message));
    }

    #[test]
    fn words_read_well_in_every_theme() {
        use crate::theme::{contrast, over};
        let mut weak = Vec::new();
        for theme in crate::settings::Theme::ALL {
            let settings = Settings {
                theme,
                ..Settings::default()
            };
            let look = Look::new(crate::theme::palette_of(&settings));
            let ground = look.p.bg;
            let card = over(look.card_fill(), ground);
            let menu = over(look.p.chrome, ground);
            let open = over(look.accent_soft, menu);
            let chosen = over(look.accent_soft, over(look.hover, card));
            for (name, ink, under) in [
                ("title on the page", look.p.text, ground),
                ("sentence on the page", look.p.text2, ground),
                ("title in a card", look.p.text, card),
                ("hint in a card", look.p.text2, card),
                ("error in a card", look.ink(ui::Ink::Danger), card),
                ("menu entry", look.p.text2, menu),
                ("menu group", look.ink(ui::Ink::Text3), menu),
                ("open menu entry", look.accent_ink, open),
                ("chosen segment", look.accent_ink, chosen),
            ] {
                let ratio = contrast(over(ink, under), under);
                if ratio < 4.5 {
                    weak.push(format!("{}: {name} {ratio:.2}", theme.id()));
                }
            }
        }
        assert!(weak.is_empty(), "{}", weak.join("\n"));
    }

    #[test]
    fn a_folded_group_opens_when_the_arrows_reach_it() {
        let mut app = App::new(None, String::new(), Settings::default());
        app.show_settings = true;
        send(&mut app, SettingsMsg::Fold("Sessions"));
        assert_eq!(app.settings_screen.folded, ["Sessions"]);
        let _ = crate::app::update(
            &mut app,
            Msg::SettingsSectionChanged(SettingsSection::Terminal),
        );
        assert!(app.settings_screen.folded.is_empty());
        send(&mut app, SettingsMsg::Fold("App"));
        send(&mut app, SettingsMsg::Fold("App"));
        assert!(app.settings_screen.folded.is_empty());
    }

    #[test]
    fn enter_in_the_search_goes_to_the_first_setting_found() {
        let mut app = App::new(None, String::new(), Settings::default());
        app.show_settings = true;
        // "Dev ports" is what the row was called before.
        for words in ["system ports", "dev ports"] {
            send(&mut app, SettingsMsg::Search(words.into()));
            send(&mut app, SettingsMsg::FindFirst);
            assert_eq!(app.settings_section, SettingsSection::General);
            let at = app.settings_screen.focus.expect("a row was found");
            let press = row_keys(&app)
                .remove(at)
                .activate
                .expect("it can be pressed");
            let before = app.settings.show_all_ports;
            let _ = crate::app::update(&mut app, press);
            assert_ne!(app.settings.show_all_ports, before);
        }
        send(&mut app, SettingsMsg::Search("no such words".into()));
        assert_eq!(first_found(&app), None);
    }

    #[test]
    fn the_keyboard_stays_on_its_row_when_the_reset_wakes_up() {
        let mut app = App::new(None, String::new(), Settings::default());
        app.show_settings = true;
        send(&mut app, SettingsMsg::Search("system ports".into()));
        send(&mut app, SettingsMsg::FindFirst);
        let at = app.settings_screen.focus.expect("a row was found");
        let count = row_keys(&app).len();
        for on in [true, false] {
            let press = row_keys(&app)
                .remove(at)
                .activate
                .expect("it can be pressed");
            let _ = crate::app::update(&mut app, press);
            assert_eq!(app.settings.show_all_ports, on);
            assert_eq!(row_keys(&app).len(), count + usize::from(on));
        }
    }

    #[test]
    fn a_picked_jar_is_checked_like_a_typed_one_and_can_be_cleared() {
        use crate::app::settings_typed::{MoreMsg, Typed};
        let mut app = App::new(None, String::new(), Settings::default());
        app.show_settings = true;
        let pick = |path: &str| SettingsMsg::More(MoreMsg::JarPicked(Some(path.into())));
        send(&mut app, pick("\\\\server\\share\\plantuml.jar"));
        assert_eq!(app.settings.more.plantuml_jar_path, "");
        assert!(app
            .settings_screen
            .typed
            .errors
            .contains_key(&Typed::JarPath));
        send(&mut app, pick("C:\\tools\\plantuml.jar"));
        assert_eq!(
            app.settings.more.plantuml_jar_path,
            "C:\\tools\\plantuml.jar"
        );
        assert!(app.settings_screen.typed.errors.is_empty());
        send(&mut app, SettingsMsg::More(MoreMsg::JarPicked(None)));
        assert_eq!(
            app.settings.more.plantuml_jar_path,
            "C:\\tools\\plantuml.jar"
        );
        send(&mut app, SettingsMsg::More(MoreMsg::Clear(Typed::JarPath)));
        assert_eq!(app.settings.more.plantuml_jar_path, "");
    }

    #[test]
    fn a_page_goes_back_to_its_defaults_only_after_the_question() {
        let mut app = App::new(None, String::new(), Settings::default());
        app.show_settings = true;
        app.settings.show_all_ports = true;
        app.settings.confirm_close = false;
        send(&mut app, SettingsMsg::AskReset);
        assert!(reset_layer(&app, crate::theme::palette_of(&app.settings)).is_some());
        send(&mut app, SettingsMsg::CancelReset);
        assert!(app.settings.show_all_ports);
        send(&mut app, SettingsMsg::AskReset);
        send(&mut app, SettingsMsg::ConfirmReset);
        assert!(!app.settings.show_all_ports && !app.settings_screen.reset_ask);
        assert!(
            !app.settings.confirm_close,
            "another page's setting changed"
        );
    }

    #[test]
    fn the_menu_lists_every_section_once_in_the_order_the_arrows_take() {
        let listed: Vec<_> = SettingsSection::GROUPS
            .iter()
            .flat_map(|(_, sections)| sections.iter().copied())
            .collect();
        assert_eq!(listed, SettingsSection::ALL);
    }

    /// A row moved to another section takes its search words along.
    #[test]
    fn a_row_is_found_by_its_own_title() {
        // A rule's pattern and an empty list's words are what the row holds, not its name.
        let rules = crate::highlights::default_rules();
        let data = |title: &str| {
            title.starts_with("No ") || rules.iter().any(|rule| rule.pattern == title)
        };
        let mut missing = Vec::new();
        for section in SettingsSection::ALL {
            let mut app = App::new(None, String::new(), Settings::default());
            app.settings_section = section;
            for block in blocks(&app, crate::theme::palette_of(&app.settings)) {
                let Block::Group(group, _, items) = block else {
                    continue;
                };
                assert!(!items.is_empty(), "{section:?} > {group} is empty");
                // The commands have a search of their own.
                if section == SettingsSection::Shortcuts {
                    continue;
                }
                let titles = items.iter().filter_map(|item| item.words.lines().next());
                for title in titles.chain([group]).filter(|title| !data(title)) {
                    if !search::sections(title).contains(&section) {
                        missing.push(format!("{section:?}: {title}"));
                    }
                }
            }
        }
        assert!(missing.is_empty(), "{}", missing.join("\n"));
    }
}
