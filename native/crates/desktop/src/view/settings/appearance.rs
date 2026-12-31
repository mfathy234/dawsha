//! Settings > Appearance: theme, frame, fonts, the background picture, motion, the companion and the pages in the bar.

use super::{action, choice, line, toggle, Block, Item, Keys};
use super::{app_style, behaviour, family, pages};
use crate::app::news::NewsMsg;
use crate::app::settings_screen::SettingsMsg;
use crate::app::{App, Msg};
use crate::news::{Place, Show};
use crate::settings::{Accent, Theme};
use crate::theme::lantern::{self, Change, Member, Pen, Tint, Writing};
use crate::ui::{self, icons, Look, Role};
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
/// The narrowest a theme card may be.
const CARD_MIN: f32 = 150.0;
/// About how wide one letter of a theme's name is.
const LETTER: f32 = 6.6;

/// The width inside a card of the page.
fn inner_width(app: &App) -> f32 {
    super::page_width(app) - 2.0 * ui::tokens::SP4
}

/// The themes outside the Lantern family, which has its own cards.
fn others() -> Vec<Theme> {
    Theme::ALL
        .into_iter()
        .filter(|theme| !theme.is_lantern())
        .collect()
}

fn theme_grid(app: &App, look: &Look) -> Element<'static, Msg> {
    let inner = inner_width(app);
    let count = ((inner + GRID_GAP) / (CARD_MIN + GRID_GAP)).clamp(2.0, 4.0) as usize;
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

fn themes<'a>(app: &App, look: &Look) -> Item<'a> {
    let themes = others();
    let count = themes.len();
    let at = themes.iter().position(|theme| *theme == app.settings.theme);
    let step = |to: usize| Some(Msg::SetTheme(themes[to % count]));
    let names: Vec<&str> = themes.iter().map(|theme| theme.name()).collect();
    Item::new(
        super::words("Theme", Some(&names.join(" "))),
        container(theme_grid(app, look)).padding(ui::tokens::SP4),
        Keys {
            activate: step(at.map_or(0, |at| at + 1)),
            back: step(at.map_or(count - 1, |at| at + count - 1)),
            next: step(at.map_or(0, |at| at + 1)),
        },
    )
}

fn reset_theme<'a>(app: &App, look: &Look) -> Item<'a> {
    let changed = app.settings.theme != Theme::GridDark
        || app.settings.accent != Accent::Emerald
        || !app.settings.theme_accent.is_empty();
    action(
        look,
        "Reset theme",
        Some(format!(
            "Goes back to the {} theme and its own accent.",
            Theme::GridDark.name()
        )),
        "Reset",
        changed.then(|| send(SettingsMsg::ResetTheme)),
    )
    .icon(icons::REFRESH)
}

/// The tone and accent of every theme outside the Lantern family, whose members have two colours of their own.
fn colour_items<'a>(app: &App, look: &Look) -> Vec<Item<'a>> {
    let s = &app.settings;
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
        )
        .icon(icons::CIRCLE_HALF),
        choice(
            look,
            "Accent",
            Some("Emerald keeps your theme's colour. Ember paints orange over any theme.".into()),
            vec![
                (
                    "Emerald",
                    s.accent == Accent::Emerald,
                    Msg::SetAccent(Accent::Emerald),
                ),
                (
                    "Ember",
                    s.accent == Accent::Ember,
                    Msg::SetAccent(Accent::Ember),
                ),
            ],
            true,
        )
        .icon(icons::PALETTE),
    ]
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

/// The rows of the family member in use: the glass switch and the two colours.
fn lantern_items<'a>(app: &App, look: &Look) -> Vec<Item<'a>> {
    let prefs = app.settings.lantern;
    let glass_hint = if ui::focus::high_contrast() {
        "Off while Windows high contrast is on."
    } else {
        "Layers let the light through. Off gives plain, solid layers."
    };
    let stuff = Member::of(app.settings.theme).stuff();
    let mut items = match stuff {
        Some(ui::paper::Stuff::Paper) => notebook_items(app, look),
        Some(ui::paper::Stuff::News | ui::paper::Stuff::Pixel) => Vec::new(),
        Some(_) => vec![toggle(
            look,
            "Frame",
            Some("The board's frame around the window.".into()),
            prefs.frame,
            Some(send(SettingsMsg::Lantern(Change::Frame(!prefs.frame)))),
        )
        .icon(icons::DIM)],
        None => vec![toggle(
            look,
            "Glass",
            Some(glass_hint.into()),
            lantern::lit(&app.settings),
            (!ui::focus::high_contrast())
                .then(|| send(SettingsMsg::Lantern(Change::Glass(!prefs.glass)))),
        )
        .icon(icons::DIM)],
    };
    if stuff.is_some() {
        items.push(pen_item(app, look));
    }
    items.extend([
        tint_item(
            app,
            look,
            "Main colour",
            "Buttons, the page you are on and the light.",
            true,
        )
        .icon(icons::PALETTE),
        tint_item(
            app,
            look,
            "Second colour",
            "Sessions that need you and limits that are nearly full.",
            false,
        )
        .icon(icons::CIRCLE_HALF),
    ]);
    items
}

/// The handwriting of Notebook and the boards.
fn pen_item<'a>(app: &App, look: &Look) -> Item<'a> {
    let own = app.settings.lantern.pen;
    let set = |pen: Pen| send(SettingsMsg::Lantern(Change::Pen(pen)));
    // Notebook's own handwriting is the neat one.
    let paper = look.stuff == Some(ui::paper::Stuff::Paper);
    let pens: Vec<Pen> = Pen::ALL
        .into_iter()
        .filter(|pen| match pen {
            Pen::Neat => !paper && !look.sharp(),
            Pen::Round => !look.sharp(),
            _ => true,
        })
        .collect();
    let at = pens.iter().position(|pen| *pen == own).unwrap_or(0);
    let step = |to: usize| Some(set(pens[to % pens.len()]));
    let choices = pens
        .iter()
        .enumerate()
        .map(|(spot, pen)| ui::segment(pen.name(), spot == at, set(*pen)))
        .collect();
    line(
        look,
        if look.sharp() {
            "Lettering"
        } else {
            "Handwriting"
        },
        Some(
            "What names, buttons and labels are written in. Terminals and code stay as they are."
                .into(),
        ),
        ui::segmented(look, ui::segmented::SegStyle::Tinted, false, choices),
        Keys {
            activate: step(at + 1),
            back: step(at + pens.len() - 1),
            next: step(at + 1),
        },
    )
    .icon(icons::TOOL_EDIT)
}

/// Notebook's own two rows: its coil, and what its terminals are written on.
fn notebook_items<'a>(app: &App, look: &Look) -> Vec<Item<'a>> {
    let own = app.settings.lantern.notebook;
    let set = |writing: Writing| send(SettingsMsg::Lantern(Change::Writing(writing)));
    let at = Writing::ALL
        .iter()
        .position(|writing| *writing == own.writing)
        .unwrap_or(0);
    let step = |to: usize| Some(set(Writing::ALL[to % Writing::ALL.len()]));
    let choices = Writing::ALL
        .into_iter()
        .map(|writing| ui::segment(writing.name(), own.writing == writing, set(writing)))
        .collect();
    vec![
        toggle(
            look,
            "Spiral binding",
            Some("The coil down the left edge of the window.".into()),
            own.spiral,
            Some(send(SettingsMsg::Lantern(Change::Spiral(!own.spiral)))),
        )
        .icon(icons::BOOK),
        line(
            look,
            "Terminal paper",
            Some("Lined paper gives each row a little more room. Spacing is in Terminal.".into()),
            ui::segmented(look, ui::segmented::SegStyle::Tinted, false, choices),
            Keys {
                activate: step(at + 1),
                back: step(at + Writing::ALL.len() - 1),
                next: step(at + 1),
            },
        )
        .icon(icons::CODE),
    ]
}

fn font_size<'a>(app: &App, look: &Look) -> Item<'a> {
    let size = app.settings.font_size;
    let smaller = Msg::FontSize(size - 1.0);
    let larger = Msg::FontSize(size + 1.0);
    let control = row![
        ui::icon_btn(
            look,
            icons::MINUS,
            "Smaller",
            ui::IconSize::Md,
            false,
            Some(smaller.clone()),
        ),
        container(ui::t(look, Role::Mono, format!("{size}")))
            .width(Length::Fixed(ui::tokens::H_XL))
            .center_x(Length::Fixed(ui::tokens::H_XL)),
        ui::icon_btn(
            look,
            icons::PLUS,
            "Larger",
            ui::IconSize::Md,
            false,
            Some(larger.clone()),
        ),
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
    .icon(icons::EXPAND)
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
                crate::system_words::on(
                    "PS C:\\demo-project> cargo test -q",
                    "demo-project % cargo test -q"
                )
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

fn window<'a>(app: &App, look: &Look) -> Vec<Item<'a>> {
    let collapsed = app.settings.sidebar.collapsed;
    let mut items = vec![
        app_style::desktop_card(app, look),
        app_style::panes_row(app, look),
        app_style::frame_row(app, look),
        app_style::rail_row(app, look),
    ];
    items.extend(app_style::title_bar_row(app, look));
    items.push(
        toggle(
            look,
            "Sidebar",
            Some("Start with the sidebar collapsed.".into()),
            collapsed,
            Some(send(SettingsMsg::SidebarCollapsed(!collapsed))),
        )
        .icon(icons::PANEL_LEFT),
    );
    items
}

fn fonts<'a>(app: &App, look: &Look) -> Vec<Item<'a>> {
    vec![
        font_size(app, look),
        font_item(
            app,
            look,
            ui::fonts::FontSlot::Interface,
            "Interface font",
            "Menus, buttons, cards and lists",
        )
        .icon(icons::TEXT),
        font_item(
            app,
            look,
            ui::fonts::FontSlot::Code,
            "Code and terminal font",
            "Terminals, the editor and code views",
        )
        .icon(icons::CODE),
        font_item(
            app,
            look,
            ui::fonts::FontSlot::Arabic,
            "Arabic font",
            "Arabic text in the interface and in panes",
        )
        .icon(icons::TOOL_WEB),
        font_preview(app, look),
        action(
            look,
            "Reset fonts",
            Some("Fonts go back to the ones Dawsha ships with.".into()),
            "Reset fonts",
            Some(Msg::ResetFonts),
        )
        .icon(icons::REFRESH),
    ]
}

fn companion<'a>(app: &App, look: &Look) -> Vec<Item<'a>> {
    let s = &app.settings;
    vec![
        toggle(
            look,
            "Companion",
            Some(s.pip.who.settings_line().into()),
            s.companion,
            Some(Msg::SetCompanion(!s.companion)),
        )
        .icon(icons::PERSON),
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
        )
        .icon(icons::BELL),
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
        )
        .icon(icons::WINDOW),
        action(
            look,
            "Customize",
            Some(
                "A second companion, coat, accessory, behaviour and quiet hours in one place."
                    .into(),
            ),
            s.pip.who.customize_entry(),
            Some(Msg::HomeBoard(crate::app::HomeBoardMsg::CustomizePip)),
        )
        .icon(icons::PALETTE),
        action(
            look,
            "Introduction",
            Some(s.pip.who.replay_line().into()),
            "Replay introduction",
            Some(Msg::Pip(crate::app::PipMsg::ReplayIntro)),
        )
        .icon(icons::PLAY),
    ]
}

pub(super) fn blocks<'a>(app: &App, look: &Look) -> Vec<Block<'a>> {
    let mut lantern = family::items(app, look, inner_width(app));
    let mut others = vec![themes(app, look)];
    if app.settings.theme.is_lantern() {
        lantern.extend(lantern_items(app, look));
    } else {
        others.extend(colour_items(app, look));
    }
    others.push(reset_theme(app, look));
    vec![
        Block::Group(
            "Theme",
            "Colours for the whole app and the terminals.",
            lantern,
        ),
        Block::Group("Other themes", "", others),
        Block::Group("Window", "", window(app, look)),
        Block::Group("Fonts", "", fonts(app, look)),
        Block::Group(
            "Background image",
            "",
            crate::view::background::background_rows(app, look),
        ),
        Block::Group("Motion", "", vec![behaviour::reduce_motion(app, look)]),
        Block::Group("Companion", "", companion(app, look)),
        Block::Group(
            "Workshop",
            "The building where your agents work.",
            super::workshop::rows(app, look),
        ),
        Block::Group(
            "Pages in the bar",
            "A hidden page keeps everything it has and keeps working.",
            pages::rows(app, look),
        ),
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
