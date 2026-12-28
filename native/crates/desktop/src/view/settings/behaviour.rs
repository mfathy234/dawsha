//! The General and Agents rows with their own switches and typed values.

use super::{choice, line, toggle, Item, Keys};
use crate::app::settings_screen::SettingsMsg;
use crate::app::settings_typed::{MoreMsg, Typed};
use crate::app::{App, Msg};
use crate::pane::Kind as Agent;
use crate::settings_more::{Limits, ReduceMotion, DRAWER_MAX, DRAWER_MIN};
use crate::ui::segmented::SegStyle;
use crate::ui::{self, Ink, Kind, Look, Role};
use dawsha_recordings::limits::{DEFAULT_KEEP_DAYS, DEFAULT_MEGABYTES};
use iced::widget::{column, container, row};
use iced::{Element, Length};

const NUMBER: f32 = 96.0;
const PATH: f32 = 200.0;

fn send(message: MoreMsg) -> Msg {
    Msg::SettingsScreen(SettingsMsg::More(message))
}

/// A row with a field holding `value`, or what is half typed in it.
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
    unit: Option<&'static str>,
) -> Item<'a> {
    let rows = &app.settings_screen.typed;
    let shown = rows.drafts.get(&which).cloned().unwrap_or(value);
    let field = ui::field(look, placeholder, shown)
        .id(iced::widget::Id::new(which.id()))
        .on_input(move |text| send(MoreMsg::Input(which, text)))
        .on_submit(send(MoreMsg::Submit(which)));
    let field: Element<'a, Msg> = container(field).width(Length::Fixed(width)).into();
    let mut control = row![field]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center);
    if let Some(unit) = unit {
        control = control.push(ui::tc(look, Role::Secondary, Ink::Text2, unit));
    }
    let hint = rows
        .errors
        .get(&which)
        .map_or_else(|| hint.into(), |why| (*why).to_string());
    line(
        look,
        title,
        Some(hint),
        control,
        Keys::press(Some(send(MoreMsg::Focus(which)))),
    )
}

pub(super) fn plantuml<'a>(app: &App, look: &Look) -> Item<'a> {
    typed(
        app,
        look,
        Typed::JarPath,
        "PlantUML",
        "Optional path to an existing PlantUML jar on this computer. Java is required.",
        "Path to a PlantUML jar",
        app.settings.more.plantuml_jar_path.clone(),
        PATH,
        None,
    )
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
        PATH,
        None,
    )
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
        PATH,
        None,
    )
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
        None,
    )
}

pub(super) fn live_activity<'a>(app: &App, look: &Look) -> Item<'a> {
    let on = app.settings.more.live_activity_motion;
    toggle(
        look,
        "Live activity",
        Some("Animate what the agent touches in In this chat: new files, connectors and skills slide in, rows it reads or edits again glow. Off keeps the tab still; Reduce motion also turns it off.".into()),
        on,
        Some(send(MoreMsg::LiveMotion(!on))),
    )
}

pub(super) fn reduce_motion<'a>(app: &App, look: &Look) -> Item<'a> {
    let now = app.settings.more.reduce_motion;
    let options = [
        ("Follow Windows", ReduceMotion::Windows),
        ("On", ReduceMotion::On),
        ("Off", ReduceMotion::Off),
    ];
    choice(
        look,
        "Reduce motion",
        Some("On stops animations, the companion's too. Off animates even when Windows asks for less.".into()),
        options
            .into_iter()
            .map(|(label, value)| (label, now == value, send(MoreMsg::ReduceMotion(value))))
            .collect(),
        true,
    )
}

pub(super) fn density<'a>(app: &App, look: &Look) -> Item<'a> {
    let on = app.settings.more.compact_inventory;
    toggle(
        look,
        "In this chat density",
        Some("Compact rows in In this chat: shorter rows fit more on small windows. The card menu switches it too.".into()),
        on,
        Some(send(MoreMsg::CompactRows(!on))),
    )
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
                ui::segmented(look, SegStyle::Quiet, true, segments),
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
}

pub(super) fn recap<'a>(app: &App, look: &Look) -> Item<'a> {
    let on = app.settings.more.show_recap;
    toggle(
        look,
        "Recap",
        Some(
            "Show a one-line recap in each session: the latest session summary below its title."
                .into(),
        ),
        on,
        Some(send(MoreMsg::Recap(!on))),
    )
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
}

pub(super) fn keep_awake<'a>(app: &App, look: &Look) -> Item<'a> {
    let on = app.settings.more.keep_awake;
    toggle(
        look,
        "Keep the PC awake while agents work",
        Some("Also while a command they left running goes on, for up to 2 hours. Only on mains power. The screen can still turn off.".into()),
        on,
        Some(send(MoreMsg::KeepAwake(!on))),
    )
}

pub(super) fn relay_in_menu<'a>(app: &App, look: &Look) -> Item<'a> {
    let on = app.settings.more.relay_in_menu;
    toggle(
        look,
        "New chat",
        Some("Show New chat in the New session menu. One chat whose model you can change; Ctrl+Shift+M and the command palette still start one when this is off.".into()),
        on,
        Some(send(MoreMsg::RelayInMenu(!on))),
    )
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
            Some("days"),
        ),
        typed(
            app,
            look,
            Typed::MaxSize,
            "Maximum total size",
            size_hint,
            &DEFAULT_MEGABYTES.to_string(),
            max_megabytes.map_or_else(String::new, |v| v.to_string()),
            NUMBER,
            Some("MB"),
        ),
    ]
}

/// The last line of the theme group: it opens the picker over the page.
pub(super) fn theme_button<'a>(look: &Look) -> Item<'a> {
    let open = send(MoreMsg::ThemePicker(true));
    let face = row![
        ui::tc(
            look,
            Role::Secondary,
            Ink::Text2,
            "Or pick one in a window over the page."
        )
        .width(Length::Fill),
        ui::btn(look, Kind::Ghost, "Choose theme")
            .size(ui::Size::Sm)
            .on_press(open.clone()),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center)
    .padding([ui::tokens::SP2, ui::tokens::SP4]);
    Item::new("Theme Choose theme", face, Keys::press(Some(open)))
}

/// The theme picker over the page.
pub(in crate::view) fn theme_picker<'a>(app: &'a App, look: &Look) -> Option<Element<'a, Msg>> {
    if !app.show_theme_picker {
        return None;
    }
    let width = (app.window.width - 2.0 * ui::tokens::SP8).min(640.0);
    let head = row![
        container(ui::t(look, Role::CardTitle, "Choose a theme")).width(Length::Fill),
        ui::btn(look, Kind::Default, "Done").on_press(send(MoreMsg::ThemePicker(false))),
    ]
    .align_y(iced::Alignment::Center);
    let inner = width - 2.0 * ui::tokens::SP6;
    let family = super::family::block(app, look, inner);
    let grid = super::appearance::theme_grid(app, look, inner);
    let body = column![head, family, grid].spacing(ui::tokens::SP4);
    let card = ui::dialog_card(
        look,
        width,
        ui::scroll_fit(look, body, app.window.height - 2.0 * ui::tokens::SP8),
    );
    Some(ui::dialog_layer(look, card))
}
