//! Rows of several sections with their own switches and typed values.

use super::{choice, line, toggle, Item, Keys};
use crate::app::settings_screen::SettingsMsg;
use crate::app::settings_typed::{MoreMsg, Typed};
use crate::app::{App, Msg};
use crate::pane::Kind as Agent;
use crate::settings_more::{Limits, ReduceMotion, DRAWER_MAX, DRAWER_MIN};
use crate::ui::segmented::SegStyle;
use crate::ui::{self, icons, Ink, Kind, Look, Role};
use dawsha_recordings::limits::{DEFAULT_KEEP_DAYS, DEFAULT_MEGABYTES};
use iced::widget::{column, container, row};
use iced::{Element, Length};

const NUMBER: f32 = 96.0;
const PATH: f32 = 200.0;
const PATH_WIDE: f32 = 320.0;
/// The page width from which a path gets the wide field.
const WIDE_FROM: f32 = 900.0;

fn path_width(app: &App) -> f32 {
    if super::page_width(app) < WIDE_FROM {
        PATH
    } else {
        PATH_WIDE
    }
}

fn send(message: MoreMsg) -> Msg {
    Msg::SettingsScreen(SettingsMsg::More(message))
}

/// A row with a field holding `value`, or what is half typed in it, then `after`. What is wrong with it stands under
/// the field.
#[allow(clippy::too_many_arguments)]
fn typed<'a>(
    app: &App,
    look: &Look,
    which: Typed,
    title: &'static str,
    hint: impl Into<String>,
    placeholder: &str,
    value: String,
    width: f32,
    after: Vec<Element<'a, Msg>>,
) -> Item<'a> {
    let rows = &app.settings_screen.typed;
    let shown = rows.drafts.get(&which).cloned().unwrap_or(value);
    let wrong = rows.errors.get(&which).copied();
    let field = ui::field(look, placeholder, shown)
        .error(wrong.map(str::to_string))
        .id(iced::widget::Id::new(which.id()))
        .on_input(move |text| send(MoreMsg::Input(which, text)))
        .on_submit(send(MoreMsg::Submit(which)));
    let field: Element<'a, Msg> = container(field).width(Length::Fixed(width)).into();
    let mut control = row![field]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center);
    for part in after {
        control = control.push(part);
    }
    line(
        look,
        title,
        Some(hint.into()),
        control,
        Keys::press(Some(send(MoreMsg::Focus(which)))),
    )
}

/// What a typed number counts.
fn unit<'a>(look: &Look, words: &'static str) -> Element<'a, Msg> {
    ui::tc(look, Role::Secondary, Ink::Text2, words).into()
}

/// Empties a typed path; nothing while it is empty.
fn clear<'a>(app: &App, look: &Look, which: Typed, saved: &str) -> Option<Element<'a, Msg>> {
    let typed = app.settings_screen.typed.drafts.get(&which);
    let empty = typed.map_or(saved, String::as_str).is_empty();
    (!empty).then(|| {
        ui::btn(look, Kind::Ghost, "Clear")
            .on_press(send(MoreMsg::Clear(which)))
            .into()
    })
}

pub(super) fn plantuml<'a>(app: &App, look: &Look) -> Item<'a> {
    let saved = &app.settings.more.plantuml_jar_path;
    let browse = ui::btn(look, Kind::Default, "Browse")
        .size(ui::Size::Lg)
        .icon(icons::FOLDER)
        .on_press(send(MoreMsg::BrowseJar));
    let mut after = vec![browse.into()];
    after.extend(clear(app, look, Typed::JarPath, saved));
    let mut item = typed(
        app,
        look,
        Typed::JarPath,
        "PlantUML path",
        "Select a local .jar file. Java is required.",
        "Path to PlantUML.jar",
        saved.clone(),
        path_width(app),
        after,
    )
    .icon(icons::DATABASE);
    item.keys.next = Some(send(MoreMsg::BrowseJar));
    item
}

pub(super) fn agy<'a>(app: &App, look: &Look) -> Item<'a> {
    typed(
        app,
        look,
        Typed::AgyPath,
        "Path to agy",
        "Only needed when agy is somewhere unusual. DAWSHA_AGY_COMMAND also works.",
        "Path to agy (optional)",
        app.settings.more.agy_path.clone(),
        path_width(app),
        clear(app, look, Typed::AgyPath, &app.settings.more.agy_path)
            .into_iter()
            .collect(),
    )
    .icon(icons::TERMINAL)
}

pub(super) fn local_server<'a>(app: &App, look: &Look, which: Typed) -> Item<'a> {
    let found = &app.settings_screen.local_models;
    let (title, usual, address, said) = match which {
        Typed::OllamaAddress => (
            "Ollama",
            "Found by itself",
            &app.settings.more.ollama_address,
            &found.ollama,
        ),
        _ => (
            "LM Studio",
            "Found by itself",
            &app.settings.more.lm_studio_address,
            &found.lm_studio,
        ),
    };
    let said = match said {
        _ if found.checking => "Checking\u{2026}".to_string(),
        Some(said) => said.clone(),
        None => "Not checked yet".to_string(),
    };
    typed(
        app,
        look,
        which,
        title,
        said,
        usual,
        address.clone(),
        path_width(app),
        Vec::new(),
    )
    .icon(icons::SERVER)
}

pub(super) fn drawer_height<'a>(app: &App, look: &Look) -> Item<'a> {
    typed(
        app,
        look,
        Typed::DrawerHeight,
        "Shell drawer height",
        format!("Height in pixels, {DRAWER_MIN} to {DRAWER_MAX}. Ctrl+` opens the shell; drag its top edge to resize it."),
        "",
        app.settings.more.shell_drawer_height.to_string(),
        NUMBER,
        Vec::new(),
    ).icon(icons::SPLIT_STACK)
}

pub(super) fn live_activity<'a>(app: &App, look: &Look) -> Item<'a> {
    let on = app.settings.more.live_activity_motion;
    toggle(
        look,
        "Live activity",
        Some("New files, connectors and skills slide in, and rows the agent reads or edits again glow. Reduce motion also turns it off.".into()),
        on,
        Some(send(MoreMsg::LiveMotion(!on))),
    ).icon(icons::BOLT)
}

pub(super) fn reduce_motion<'a>(app: &App, look: &Look) -> Item<'a> {
    let now = app.settings.more.reduce_motion;
    let options = [
        (
            crate::system_words::on("Follow Windows", "Default"),
            ReduceMotion::Windows,
        ),
        ("On", ReduceMotion::On),
        ("Off", ReduceMotion::Off),
    ];
    choice(
        look,
        "Reduce motion",
        Some(crate::system_words::on("On stops animations, the companion's too. Off animates even when Windows asks for less.", "On stops animations, the companion's too.").into()),
        options
            .into_iter()
            .map(|(label, value)| (label, now == value, send(MoreMsg::ReduceMotion(value))))
            .collect(),
        true,
    ).icon(icons::PAUSE)
}

pub(super) fn density<'a>(app: &App, look: &Look) -> Item<'a> {
    let on = app.settings.more.compact_inventory;
    toggle(
        look,
        "Compact rows",
        Some("Shorter rows fit more on small windows. The card menu switches it too.".into()),
        on,
        Some(send(MoreMsg::CompactRows(!on))),
    )
    .icon(icons::COLLAPSE)
}

pub(super) fn open_as<'a>(app: &App, look: &Look) -> Item<'a> {
    let views = app.settings.more.chat_views;
    let agents = [Agent::Claude, Agent::Codex, Agent::Antigravity];
    let mut switches = column![].spacing(ui::tokens::SP2);
    for agent in agents {
        let chat = views.chat(agent);
        let segments = vec![
            ui::segment_maybe("Terminal", !chat, Some(send(MoreMsg::OpenAs(agent, false)))),
            ui::segment_maybe("Chat", chat, Some(send(MoreMsg::OpenAs(agent, true)))),
        ];
        switches = switches.push(
            row![
                ui::tc(look, Role::Secondary, Ink::Text2, agent.label()),
                ui::segmented(look, SegStyle::Tinted, true, segments),
            ]
            .spacing(ui::tokens::SP2)
            .align_y(iced::Alignment::Center),
        );
    }
    // Enter moves all three on together: all in Terminal, then all in Chat.
    let chat = !views.chat(Agent::Claude);
    let next = send(MoreMsg::OpenAs(Agent::Claude, chat));
    line(
        look,
        "Open sessions as",
        Some("Shells always open as terminals.".into()),
        switches.align_x(iced::Alignment::End),
        Keys::press(Some(next)),
    )
    .icon(icons::TERM)
}

pub(super) fn recap<'a>(app: &App, look: &Look) -> Item<'a> {
    let on = app.settings.more.show_recap;
    toggle(
        look,
        "Recap",
        Some("The latest summary of a session, on one line below its title.".into()),
        on,
        Some(send(MoreMsg::Recap(!on))),
    )
    .icon(icons::NAV_NOTES)
}

pub(super) fn carry_on<'a>(app: &App, look: &Look) -> Item<'a> {
    let on = app.settings.more.carry_on_after_limit;
    toggle(
        look,
        "Carry on after a usage limit",
        Some(
            "When the limit resets, Dawsha types \"continue\" into the sessions it stopped.".into(),
        ),
        on,
        Some(send(MoreMsg::CarryOn(!on))),
    )
    .icon(icons::PLAY)
}

pub(super) fn keep_awake<'a>(app: &App, look: &Look) -> Item<'a> {
    let on = app.settings.more.keep_awake;
    toggle(
        look,
        "Prevent sleep during agent activity",
        Some("Only when plugged in. Background commands count for up to 2 hours. The display can still turn off.".into()),
        on,
        Some(send(MoreMsg::KeepAwake(!on))),
    ).icon(icons::LAPTOP).also(crate::system_words::on("Keep the PC awake while agents work", "Keep the Mac awake while agents work"))
}

pub(super) fn relay_in_menu<'a>(app: &App, look: &Look) -> Item<'a> {
    let on = app.settings.more.relay_in_menu;
    toggle(
        look,
        "New chat in the New session menu",
        Some(crate::shortcuts::shown("One chat whose model you can change. Ctrl+Shift+M and the command palette start one even when this is off.")),
        on,
        Some(send(MoreMsg::RelayInMenu(!on))),
    ).icon(icons::RELAY)
}

/// The two recording limits. Nothing is deleted until a number is set here.
pub(super) fn limits<'a>(app: &App, look: &Look) -> [Item<'a>; 2] {
    let Limits {
        keep_days,
        max_megabytes,
    } = app.settings.more.recording_limits;
    let unset = "Nothing is deleted until you set a number here and press Enter.";
    let days_hint = if keep_days.is_some() {
        "Older recordings are deleted at startup and once a day."
    } else {
        unset
    };
    let size_hint = if max_megabytes.is_some() {
        "When recordings grow past this, the oldest are deleted first."
    } else {
        unset
    };
    [
        typed(
            app,
            look,
            Typed::KeepDays,
            "Keep recordings for",
            days_hint,
            &DEFAULT_KEEP_DAYS.to_string(),
            keep_days.map_or_else(String::new, |v| v.to_string()),
            NUMBER,
            vec![unit(look, "days")],
        )
        .icon(icons::CLOCK),
        typed(
            app,
            look,
            Typed::MaxSize,
            "Maximum total size",
            size_hint,
            &DEFAULT_MEGABYTES.to_string(),
            max_megabytes.map_or_else(String::new, |v| v.to_string()),
            NUMBER,
            vec![unit(look, "MB")],
        )
        .icon(icons::DATABASE),
    ]
}
