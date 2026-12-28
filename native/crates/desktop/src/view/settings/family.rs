//! Settings > Appearance: the Lantern family, its Dark | Light switch and four picture cards.

use super::{Item, Keys};
use crate::app::settings_screen::SettingsMsg;
use crate::app::{App, Msg};
use crate::theme::lantern::{self, Member};
use crate::ui::segmented::SegStyle;
use crate::ui::{self, Ink, Look, Role};
use iced::widget::{column, container, row, Column, Row};
use iced::{Element, Length};

/// The narrowest inside that takes two cards a row.
const TWO_CARDS: f32 = 440.0;

fn send(message: SettingsMsg) -> Msg {
    Msg::SettingsScreen(message)
}

/// Which side the cards show: the theme's own on a family theme, else the one the switch was last put on.
fn shows_light(app: &App) -> bool {
    let theme = app.settings.theme;
    app.settings_screen
        .family_light
        .filter(|_| !theme.is_lantern())
        .unwrap_or(theme.is_light())
}

fn head<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let light = shows_light(app);
    let side =
        |label, on: bool| ui::segment(label, light == on, send(SettingsMsg::FamilyLight(on)));
    let switch = ui::segmented(
        look,
        SegStyle::Soft,
        false,
        vec![side("Dark", false), side("Light", true)],
    );
    row![
        container(ui::tc(look, Role::DialogTitle, Ink::Text, "Lantern family")).width(Length::Fill),
        switch
    ]
    .align_y(iced::Alignment::Center)
    .into()
}

fn cards<'a>(app: &App, look: &Look, inner: f32) -> Element<'a, Msg> {
    let count = if inner >= TWO_CARDS { 2 } else { 1 };
    let width = (inner - ui::tokens::SP4 * (count as f32 - 1.0)) / count as f32;
    let light = shows_light(app);
    let prefs = app.settings.lantern;
    let glass = prefs.glass && !ui::focus::high_contrast();
    let mut grid = Column::new().spacing(ui::tokens::SP4);
    for members in Member::ALL.chunks(count) {
        let mut line = Row::new().spacing(ui::tokens::SP4);
        for member in members.iter().copied() {
            let theme = member.theme(light);
            line = line.push(ui::family_card::family_card(
                look,
                lantern::palette(theme, prefs, glass),
                (member.name(), member.tagline()),
                app.settings.theme == theme,
                width,
                Msg::SetTheme(theme),
            ));
        }
        for _ in members.len()..count {
            line = line.push(iced::widget::Space::new().width(Length::Fill));
        }
        grid = grid.push(line);
    }
    grid.into()
}

/// The group for the theme window over the page.
pub(super) fn block<'a>(app: &App, look: &Look, inner: f32) -> Element<'a, Msg> {
    column![head(app, look), cards(app, look, inner)]
        .spacing(ui::tokens::SP4)
        .into()
}

/// The group as two rows of the Appearance page: the switch and the cards.
pub(super) fn items<'a>(app: &App, look: &Look, inner: f32) -> Vec<Item<'a>> {
    let light = shows_light(app);
    let flip = Some(send(SettingsMsg::FamilyLight(!light)));
    let at = Member::ALL
        .iter()
        .position(|member| member.theme(light) == app.settings.theme);
    let count = Member::ALL.len();
    let step = |to: usize| Some(Msg::SetTheme(Member::ALL[to % count].theme(light)));
    let names: Vec<&str> = Member::ALL.iter().map(|member| member.name()).collect();
    let padded =
        |face: Element<'a, Msg>| container(face).padding([ui::tokens::SP2, ui::tokens::SP4]);
    vec![
        Item::new(
            "Lantern family Dark Light",
            padded(head(app, look)),
            Keys {
                activate: flip.clone(),
                back: flip.clone(),
                next: flip,
            },
        ),
        Item::new(
            format!("Theme Lantern family {}", names.join(" ")),
            padded(cards(app, look, inner)),
            Keys {
                activate: step(at.map_or(0, |at| at + 1)),
                back: step(at.map_or(count - 1, |at| at + count - 1)),
                next: step(at.map_or(0, |at| at + 1)),
            },
        ),
    ]
}
