//! Settings > Appearance: theme, accent, layout, companion, sessions, fonts and the background picture.

use super::{action, choice, line, subhead, toggle, Block, Item, Keys};
use super::{app_style, behaviour, family, pages};
use crate::app::news::NewsMsg;
use crate::app::settings_screen::SettingsMsg;
use crate::app::{App, Msg};
use crate::news::{Place, Show};
use crate::sessions_prefs::GridStyle;
use crate::settings::{Accent, Theme};
use crate::theme::lantern::{self, Change, Member, Tint};
use crate::ui::{self, Kind, Look, Role};
use iced::widget::{column, container, row, Column};
use iced::{Element, Length};

fn send(message: SettingsMsg) -> Msg {
    Msg::SettingsScreen(message)
}

fn font_values(app: &App, slot: ui::fonts::FontSlot) -> (String, Option<String>) {
    let (saved, default) = match slot {
        ui::fonts::FontSlot::Interface => (app.settings.ui_font.as_deref(), "Geist"),
        ui::fonts::FontSlot::Code => (app.settings.code_font.as_deref(), "JetBrains Mono"),
        ui::fonts::FontSlot::Arabic => (app.settings.arabic_font.as_deref(), "Dawsha Arabic"),
    };
    match app.font_families.as_deref() {
        Some(families) => {
            let resolved = crate::font_list::resolve_choice(saved, families, default);
            (resolved.family, resolved.warning)
        }
        None => (saved.unwrap_or(default).to_string(), None),
    }
}

const GRID_GAP: f32 = ui::tokens::SP3;
/// The narrowest the card's inside may be and still take three theme cards a row.
const THREE_CARDS: f32 = 474.0;
/// About how wide one letter of a theme's name is.
const LETTER: f32 = 6.6;

/// The width inside the page's card, from the window's.
pub(super) fn inner_width(app: &App) -> f32 {
    let sidebar = if app.settings.sidebar.collapsed {
        ui::tokens::SP8
    } else {
        ui::tokens::SIDEBAR
    };
    let page = app.window.width - sidebar - 220.0 - 2.0 * ui::tokens::SP7;
    page.min(640.0) - 2.0 * ui::tokens::SP4
}

/// The themes outside the Lantern family, which has its own cards.
fn others() -> Vec<Theme> {
    Theme::ALL
        .into_iter()
        .filter(|theme| !theme.is_lantern())
        .collect()
}

pub(super) fn theme_grid(app: &App, look: &Look, inner: f32) -> Element<'static, Msg> {
    let count = if inner >= THREE_CARDS { 3 } else { 2 };
    let card = (inner - GRID_GAP * (count as f32 - 1.0)) / count as f32;
    let mut grid = Column::new().spacing(GRID_GAP);
    for themes in others().chunks(count) {
        let long = themes
            .iter()
            .any(|theme| theme.name().len() as f32 * LETTER > card - ui::tokens::SP6);
        let mut cards = iced::widget::Row::new().spacing(GRID_GAP);
        for theme in themes.iter().copied() {
            cards = cards.push(ui::theme_card::theme_card(
                look,
                crate::theme::palette(theme, app.settings.accent),
                theme.name(),
                app.settings.theme == theme,
                if long { 2 } else { 1 },
                Msg::SetTheme(theme),
            ));
        }
        for _ in themes.len()..count {
            cards = cards.push(iced::widget::Space::new().width(Length::Fill));
        }
        grid = grid.push(cards);
    }
    grid.into()
}

fn theme_block<'a>(app: &App, look: &Look) -> Item<'a> {
    let changed = app.settings.theme != Theme::GridDark
        || app.settings.accent != Accent::Emerald
        || !app.settings.theme_accent.is_empty();
    let reset = ui::btn(look, Kind::Ghost, "Reset")
        .size(ui::Size::Sm)
        .on_press_maybe(changed.then(|| send(SettingsMsg::ResetTheme)));
    let themes = others();
    let count = themes.len();
    let at = themes.iter().position(|theme| *theme == app.settings.theme);
    let step = |to: usize| Some(Msg::SetTheme(themes[to % count]));
    let face = column![
        ui::subhead(look, "Theme", vec![reset.into()]),
        container(theme_grid(app, look, inner_width(app))).padding([0.0, ui::tokens::SP4])
    ]
    .spacing(ui::tokens::SP2)
    .padding(iced::Padding {
        bottom: ui::tokens::SP4,
        ..iced::Padding::ZERO
    });
    let names: Vec<&str> = themes.iter().map(|theme| theme.name()).collect();
    Item::new(
        format!("Theme {}", names.join(" ")),
        face,
        Keys {
            activate: step(at.map_or(0, |at| at + 1)),
            back: step(at.map_or(count - 1, |at| at + count - 1)),
            next: step(at.map_or(0, |at| at + 1)),
        },
    )
}

/// The round colours of one row: a sister's own first, then the eight. The colour the other row holds cannot be chosen.
fn tint_dots(
    member: Member,
    light: bool,
    own: iced::Color,
    (chosen, taken): (Option<Tint>, Option<Tint>),
    message: impl Fn(Option<Tint>) -> Msg,
) -> Vec<ui::theme_card::TintDot<Msg>> {
    let own = (member != Member::Lantern).then(|| ui::theme_card::TintDot {
        color: own,
        name: member.name(),
        chosen: chosen.is_none(),
        on_press: Some(message(None)),
    });
    own.into_iter()
        .chain(Tint::ALL.into_iter().map(|tint| ui::theme_card::TintDot {
            color: tint.shades(light).fill,
            name: tint.name(),
            chosen: chosen == Some(tint),
            on_press: (taken != Some(tint)).then(|| message(Some(tint))),
        }))
        .collect()
}

/// A row of colours for the main or second colour of the member in use.
fn tint_item<'a>(
    app: &App,
    look: &Look,
    title: &'static str,
    hint: &'static str,
    main: bool,
) -> Item<'a> {
    let member = Member::of(app.settings.theme);
    let light = app.settings.theme.is_light();
    let pick = app.settings.lantern.pick(member);
    let (chosen, taken) = if main {
        (pick.main, pick.second)
    } else {
        (pick.second, pick.main)
    };
    let (own_main, own_second) = member.own(light);
    let own = if main { own_main } else { own_second };
    let message = move |tint: Option<Tint>| {
        send(SettingsMsg::Lantern(match (tint, main) {
            (Some(tint), true) => Change::Main(tint),
            (Some(tint), false) => Change::Second(tint),
            (None, true) => Change::OwnMain,
            (None, false) => Change::OwnSecond,
        }))
    };
    let free: Vec<Option<Tint>> = (member != Member::Lantern)
        .then_some(None)
        .into_iter()
        .chain(Tint::ALL.into_iter().map(Some))
        .filter(|tint| tint.is_none() || *tint != taken)
        .collect();
    let at = free.iter().position(|tint| *tint == chosen).unwrap_or(0);
    let step = |to: usize| Some(message(free[to % free.len()]));
    let dots = tint_dots(member, light, own.fill, (chosen, taken), message);
    line(
        look,
        title,
        Some(hint.into()),
        ui::theme_card::tint_row(look, dots, ui::theme_card::DOT),
        Keys {
            activate: step(at + 1),
            back: step(at + free.len() - 1),
            next: step(at + 1),
        },
    )
}

/// The family's own rows: the glass switch and the two colours of the member in use.
fn lantern_items<'a>(app: &App, look: &Look) -> Vec<Item<'a>> {
    let prefs = app.settings.lantern;
    let glass_hint = if ui::focus::high_contrast() {
        "Off while Windows high contrast is on."
    } else {
        "Layers let the light through. Off gives plain, solid layers."
    };
    vec![
        toggle(
            look,
            "Glass",
            Some(glass_hint.into()),
            lantern::lit(&app.settings),
            (!ui::focus::high_contrast())
                .then(|| send(SettingsMsg::Lantern(Change::Glass(!prefs.glass)))),
        ),
        tint_item(
            app,
            look,
            "Main colour",
            "Buttons, the page you are on and the light.",
            true,
        ),
        tint_item(
            app,
            look,
            "Second colour",
            "Sessions that need you and limits that are nearly full.",
            false,
        ),
    ]
}

fn font_size<'a>(app: &App, look: &Look) -> Item<'a> {
    let size = app.settings.font_size;
    let smaller = Msg::FontSize(size - 1.0);
    let larger = Msg::FontSize(size + 1.0);
    let control = row![
        ui::btn(look, Kind::Default, "\u{2212}").on_press(smaller.clone()),
        container(ui::t(look, Role::Mono, format!("{size}")))
            .width(Length::Fixed(ui::tokens::H_XL))
            .center_x(Length::Fixed(ui::tokens::H_XL)),
        ui::btn(look, Kind::Default, "+").on_press(larger.clone()),
    ]
    .spacing(ui::tokens::SP1)
    .align_y(iced::Alignment::Center);
    line(
        look,
        "Font size",
        Some("Terminals and code".into()),
        control,
        Keys {
            activate: Some(larger.clone()),
            back: Some(smaller),
            next: Some(larger),
        },
    )
}

fn font_item<'a>(
    app: &App,
    look: &Look,
    slot: ui::fonts::FontSlot,
    title: &'static str,
    hint: &'static str,
) -> Item<'a> {
    let (family, warning) = font_values(app, slot);
    let open = app.font_menu == Some(slot);
    let button = ui::select_button(look, &family, open, Msg::FontMenu(slot));
    let menu = open.then(|| font_menu(app, look, slot));
    let selected = ui::anchored(button, menu, Msg::FontMenu(slot));
    let hint = warning.unwrap_or_else(|| hint.to_string());
    line(
        look,
        title,
        Some(hint),
        selected,
        Keys::press(Some(Msg::FontMenu(slot))),
    )
}

fn font_preview<'a>(app: &App, look: &Look) -> Item<'a> {
    let (interface, _) = font_values(app, ui::fonts::FontSlot::Interface);
    let (code, _) = font_values(app, ui::fonts::FontSlot::Code);
    let (arabic, _) = font_values(app, ui::fonts::FontSlot::Arabic);
    let size = app.settings.font_size;
    let interface_font = ui::fonts::named_font(ui::select::actual_family(&interface));
    let code_font = ui::fonts::named_font(ui::select::actual_family(&code));
    let arabic_font = ui::fonts::named_font(ui::select::actual_family(&arabic));
    let terminal = ui::tile(
        look,
        ui::Tile::Well,
        column![
            ui::sample(
                look,
                Role::Mono,
                code_font,
                size,
                "PS C:\\demo-project> cargo test -q"
            ),
            ui::sample(look, Role::Mono, code_font, size, "running 412 tests"),
            ui::sample(
                look,
                Role::Mono,
                code_font,
                size,
                "test result: ok. 412 passed; 0 failed"
            )
        ]
        .spacing(ui::tokens::SP1)
        .width(Length::Fill),
    );
    let arabic_text = ui::sample(
        look,
        Role::Body,
        arabic_font,
        size,
        "مرحبا، هذه الجلسة تنتظر ردك على سؤال الصلاحيات",
    );
    let face = column![
        ui::sample(
            look,
            Role::CardTitle,
            interface_font,
            size,
            "Good afternoon"
        ),
        ui::sample(
            look,
            Role::Secondary,
            interface_font,
            size,
            "3 sessions need you · 2 pull requests ready"
        ),
        terminal,
        container(arabic_text)
            .width(Length::Fill)
            .align_x(iced::alignment::Horizontal::Right)
    ]
    .spacing(ui::tokens::SP2)
    .padding([ui::tokens::SP3, ui::tokens::SP4]);
    Item::new("Preview fonts", face, Keys::default())
}

pub(super) fn blocks<'a>(app: &App, look: &Look) -> Vec<Block<'a>> {
    use crate::app::Layout;
    let s = &app.settings;
    let prefs = &s.sessions;
    let on_lantern = s.theme.is_lantern();
    let mut top = vec![app_style::desktop_card(app, look)];
    top.extend(family::items(app, look, inner_width(app)));
    if on_lantern {
        top.extend(lantern_items(app, look));
    }
    top.push(theme_block(app, look));
    top.push(behaviour::theme_button(look));
    top.push(app_style::panes_row(app, look));
    top.push(app_style::frame_row(app, look));
    top.push(app_style::rail_row(app, look));
    top.extend(app_style::title_bar_row(app, look));
    // The Lantern family has its own two colours, so the tone and the accent do not apply to it.
    let mut items = if on_lantern {
        Vec::new()
    } else {
        vec![
            choice(
                look,
                "Tone",
                Some("Warm: neutral greys instead of blue greys. Your theme's accent stays.".into()),
                vec![
                    ("Cool", !s.warm_tone, send(SettingsMsg::WarmTone(false))),
                    ("Warm", s.warm_tone, send(SettingsMsg::WarmTone(true))),
                ],
                true,
            ),
            choice(
                look,
                "Accent",
                Some("Emerald keeps your theme's colour. Ember paints orange over any theme, in light and dark.".into()),
                vec![
                    ("Emerald", s.accent == Accent::Emerald, Msg::SetAccent(Accent::Emerald)),
                    ("Ember", s.accent == Accent::Ember, Msg::SetAccent(Accent::Ember)),
                ],
                true,
            ),
        ]
    };
    items.extend([
        choice(
            look,
            "Layout when Dawsha opens",
            Some("You can switch at any time from the View menu.".into()),
            [
                ("Grid", Layout::Grid),
                ("Board", Layout::Board),
                ("Side panel", Layout::Panel),
            ]
            .into_iter()
            .map(|(label, layout)| {
                (
                    label,
                    prefs.layout == layout,
                    send(SettingsMsg::OpenLayout(layout)),
                )
            })
            .collect(),
            true,
        ),
        behaviour::reduce_motion(app, look),
        toggle(
            look,
            "Companion",
            Some(s.pip.who.settings_line().into()),
            s.companion,
            Some(Msg::SetCompanion(!s.companion)),
        ),
        choice(
            look,
            "Tell me when something finishes",
            None,
            [
                ("Everything", Show::All),
                ("Needs me or all done", Show::Key),
                ("Off", Show::Off),
            ]
            .into_iter()
            .map(|(label, show)| {
                let message = Msg::News(NewsMsg::Show(show));
                (label, s.news.show == show, message)
            })
            .collect(),
            true,
        ),
        choice(
            look,
            "Where",
            None,
            [("Companion", Place::Companion), ("Top bar", Place::TopBar)]
                .into_iter()
                .map(|(label, place)| {
                    let message = Msg::News(NewsMsg::Place(place));
                    (label, s.news.place == place, message)
                })
                .collect(),
            true,
        ),
        action(
            look,
            "Customize",
            Some("Coat, accessory, behaviour and quiet hours in one place.".into()),
            s.pip.who.customize_entry(),
            Some(Msg::HomeBoard(crate::app::HomeBoardMsg::CustomizePip)),
        ),
        action(
            look,
            "Introduction",
            Some(s.pip.who.replay_line().into()),
            "Replay introduction",
            Some(Msg::Pip(crate::app::PipMsg::ReplayIntro)),
        ),
        choice(
            look,
            "Sessions grid",
            None,
            [
                ("Calm focus", GridStyle::Focus),
                ("Mission control", GridStyle::Tiles),
            ]
            .into_iter()
            .map(|(label, style)| {
                (
                    label,
                    prefs.grid_style == style,
                    send(SettingsMsg::GridStyle(style)),
                )
            })
            .collect(),
            true,
        ),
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
        ),
        subhead(look, "Fonts", None),
        font_size(app, look),
        font_item(
            app,
            look,
            ui::fonts::FontSlot::Interface,
            "Interface font",
            "Menus, buttons, cards and lists",
        ),
        font_item(
            app,
            look,
            ui::fonts::FontSlot::Code,
            "Code and terminal font",
            "Terminals, the editor and code views",
        ),
        font_item(
            app,
            look,
            ui::fonts::FontSlot::Arabic,
            "Arabic font",
            "Arabic text in the interface and in panes",
        ),
        font_preview(app, look),
        action(
            look,
            "Reset fonts",
            Some("Fonts go back to the ones Dawsha ships with.".into()),
            "Reset fonts",
            Some(Msg::ResetFonts),
        ),
        subhead(look, "Background image", None),
    ]);
    items.extend(crate::view::background::background_rows(app, look));
    vec![
        Block::Panel(top),
        Block::Panel(pages::card(app, look)),
        Block::Panel(items),
    ]
}

fn font_menu(app: &App, look: &Look, slot: ui::fonts::FontSlot) -> Element<'static, Msg> {
    let (selected, _) = font_values(app, slot);
    ui::select_menu(
        look,
        ui::select::MenuData {
            slot,
            families: app.font_families.as_deref(),
            loading: app.font_families_loading,
            query: &app.font_search,
            selected: &selected,
            show_all: app.show_all_fonts,
        },
        ui::select::MenuActions {
            on_search: Box::new(Msg::FontSearch),
            on_select: Box::new(move |name| Msg::PickFont(slot, name)),
            on_show_all: Box::new(Msg::ShowAllFonts),
            on_clear: Msg::FontSearch(String::new()),
        },
    )
}
