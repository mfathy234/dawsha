//! The "Try Lantern" popup after an update, and the bar while it is being tried.

use crate::app::lantern_offer::OfferMsg;
use crate::app::{App, Msg};
use crate::settings::Theme;
use crate::theme::lantern::{palette, Change, Tint};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role};
use iced::widget::{column, container, row, Space};
use iced::{Element, Length};

const WIDTH: f32 = 720.0;
const LABEL: f32 = 120.0;
const DOT: f32 = 24.0;

fn send(message: OfferMsg) -> Msg {
    Msg::LanternOffer(message)
}

fn colours<'a>(
    look: &Look,
    title: &'static str,
    light: bool,
    (chosen, taken): (Tint, Tint),
    change: fn(Tint) -> Change,
) -> Element<'a, Msg> {
    let dots = Tint::ALL
        .into_iter()
        .map(|tint| ui::theme_card::TintDot {
            color: tint.shades(light).fill,
            name: tint.name(),
            chosen: tint == chosen,
            on_press: (tint != taken).then(|| send(OfferMsg::Colour(change(tint)))),
        })
        .collect();
    row![
        container(ui::t(look, Role::Body, title)).width(LABEL),
        ui::theme_card::tint_row(look, dots, DOT)
    ]
    .align_y(iced::Alignment::Center)
    .into()
}

pub(super) fn dialog(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    // The release notes opened from here stand alone; closing them comes back.
    let offer = app.lantern_offer.filter(|_| app.whats_new.is_none())?;
    let look = Look::new(p);
    let glass = offer.prefs.glass && !ui::focus::high_contrast();
    let picture = |theme, name, light| {
        let shown = palette(theme, offer.prefs, glass);
        ui::look_offer::look_card(
            &look,
            shown,
            name,
            offer.light == light,
            send(OfferMsg::Light(light)),
        )
    };
    let prefs = offer.prefs;
    let body = column![
        ui::tc(
            &look,
            Role::Body,
            Ink::Text2,
            "Soft light, calmer layers and two colours you choose. Your sessions keep running."
        ),
        row![
            picture(Theme::Lantern, "Dark", false),
            picture(Theme::LanternLight, "Light", true)
        ]
        .spacing(ui::tokens::SP4),
        colours(
            &look,
            "Main colour",
            offer.light,
            (prefs.main, prefs.second),
            Change::Main
        ),
        colours(
            &look,
            "Second colour",
            offer.light,
            (prefs.second, prefs.main),
            Change::Second
        ),
    ]
    .spacing(ui::tokens::SP4);
    let actions = row![
        ui::chat_rows::text_link(
            &look,
            "See what's new in this version".into(),
            send(OfferMsg::Notes)
        ),
        Space::new().width(Length::Fill),
        ui::btn(&look, Kind::Default, "Keep my theme").on_press(send(OfferMsg::Dismiss)),
        ui::btn(&look, Kind::Primary, "Try it now").on_press(send(OfferMsg::Try)),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center)
    .width(Length::Fill)
    .into();
    let width = WIDTH.min(app.window.width - 2.0 * ui::tokens::SP6);
    let frame = ui::look_offer::offer_frame(
        &look,
        "Try Lantern, the new look",
        body.into(),
        actions,
        width,
    );
    Some(ui::dialog_layer(&look, frame))
}

pub(super) fn bar(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    let before = app
        .lantern_before
        .filter(|_| app.settings.theme.is_lantern())?;
    let look = Look::new(p);
    Some(ui::look_offer::trial_bar(
        &look,
        "You're trying Lantern",
        "Change it any time in Settings, Appearance.",
        vec![
            ui::btn(
                &look,
                Kind::Default,
                format!("Go back to {}", before.theme.name()),
            )
            .on_press(send(OfferMsg::GoBack))
            .into(),
            ui::btn(&look, Kind::Primary, "Keep it")
                .on_press(send(OfferMsg::Keep))
                .into(),
        ],
    ))
}
