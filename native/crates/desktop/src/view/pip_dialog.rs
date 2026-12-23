//! "Customize Pip": coat, accessory, behaviour, quiet hours and size, applied as they are picked. The question
//! Home asks before Reset stands here too.

use crate::app::{App, HomeBoardMsg, Msg};
use crate::companion_prefs::{Accessory, Coat, PipChange, PipSize};
use crate::home_data::HomeAsk;
use crate::home_layout::{preset, widget_info};
use crate::theme::Palette;
use crate::ui::pip_wear::colors;
use crate::ui::{self, tokens::*, Ink, Kind, Look, Role};
use crate::view::companion::{pip, pip_for};
use iced::widget::{button, column, container, row, Row, Space};
use iced::{Alignment, Background, Border, Color, Element, Length};

const WIDTH: f32 = 640.0;
const STAGE: f32 = 140.0;
const SWATCH: f32 = 26.0;

fn send(message: HomeBoardMsg) -> Msg {
    Msg::HomeBoard(message)
}

fn pick(change: PipChange) -> Msg {
    send(HomeBoardMsg::Pip(change))
}

/// The dialog Home has open, if any.
pub(super) fn home_dialog(app: &App, p: Palette) -> Option<Element<'static, Msg>> {
    let look = Look::new(p);
    if let Some(ask) = app.home.board.ask {
        return Some(ui::dialog_layer(&look, question(&look, ask)));
    }
    let (from, to) = app.home.board.pip_dialog.as_ref()?;
    let done = ui::btn(&look, Kind::Primary, "Done").on_press(send(HomeBoardMsg::ClosePip));
    let stage = container(pip(pip_for(app, std::time::Instant::now()), STAGE - 28.0))
        .center(Length::Fixed(STAGE))
        .style(move |_| container::Style {
            background: Some(Background::Color(look.accent_soft)),
            border: Border {
                radius: R_CARD.into(),
                ..Border::default()
            },
            ..container::Style::default()
        });
    let body = column![
        ui::t(&look, Role::DialogTitle, "Customize Pip"),
        row![stage, options(app, &look, from, to)].spacing(18),
        row![Space::new().width(Length::Fill), done],
    ]
    .spacing(SP4);
    Some(ui::dialog_layer(&look, ui::dialog_card(&look, WIDTH, body)))
}

/// The question before Home's cards are removed or replaced.
fn question(look: &Look, ask: HomeAsk) -> Element<'static, Msg> {
    let (verb, kind, item, consequence) = match ask {
        HomeAsk::Reset => (
            ui::Verb::Overwrite,
            "arrangement",
            "Your Home cards",
            "go back to the Board layout. You can undo it straight after.",
        ),
        HomeAsk::Remove(id) => (
            ui::Verb::Remove,
            "card",
            widget_info(id).map_or(id, |info| info.title),
            "leaves Home. Customize can add it again.",
        ),
        HomeAsk::Preset(id) => (
            ui::Verb::Overwrite,
            "arrangement",
            preset(id).map_or(id, |preset| preset.title),
            "replaces your cards, their order and their sizes. You can undo it straight after.",
        ),
    };
    ui::confirm(
        look,
        verb,
        kind,
        item,
        consequence,
        send(HomeBoardMsg::ConfirmAsk),
        send(HomeBoardMsg::CancelAsk),
    )
}

fn head(look: &Look, text: &'static str) -> Element<'static, Msg> {
    ui::t(look, Role::CardTitle, text).into()
}

fn swatch(look: &Look, coat: Coat, on: bool) -> Element<'static, Msg> {
    let ring = if on {
        look.p.accent
    } else {
        Color::TRANSPARENT
    };
    let fill = colors(coat).body;
    let dot = button(Space::new())
        .width(Length::Fixed(SWATCH))
        .height(Length::Fixed(SWATCH))
        .on_press(pick(PipChange::Coat(coat)))
        .style(move |_, _| button::Style {
            background: Some(Background::Color(fill)),
            border: Border {
                color: ring,
                width: 2.0,
                radius: (SWATCH / 2.0).into(),
            },
            ..button::Style::default()
        });
    ui::tip_on(look, dot, coat.label())
}

fn chips<T: Copy + PartialEq + 'static>(
    look: &Look,
    all: &[T],
    current: T,
    label: fn(T) -> &'static str,
    change: fn(T) -> PipChange,
) -> Element<'static, Msg> {
    all.iter()
        .fold(Row::new().spacing(SP1), |list, &value| {
            let kind = if value == current {
                Kind::Primary
            } else {
                Kind::Default
            };
            list.push(
                ui::btn(look, kind, label(value))
                    .size(ui::Size::Sm)
                    .on_press(pick(change(value))),
            )
        })
        .wrap()
        .into()
}

fn options(app: &App, look: &Look, from: &str, to: &str) -> Element<'static, Msg> {
    let pip = &app.settings.pip;
    let ember = app.settings.accent == crate::settings::Accent::Ember;
    let worn = pip.worn(ember);
    let coats = Coat::ALL
        .iter()
        .fold(Row::new().spacing(SP2), |list, &coat| {
            list.push(swatch(look, coat, coat == worn))
        });
    let time = |from_side: bool, label: &'static str, value: &str| {
        let mut field = ui::field(look, "HH:MM", value)
            .compact()
            .width(Length::Fixed(72.0));
        if pip.quiet_hours {
            field = field.on_input(move |typed| send(HomeBoardMsg::QuietTime(from_side, typed)));
        }
        row![
            ui::tc(look, Role::Secondary, Ink::Text2, label),
            Element::from(field)
        ]
        .spacing(SP2)
        .align_y(Alignment::Center)
    };
    column![
        head(look, "Coat"),
        coats,
        ui::check(look, "Match accent", pip.match_accent, |on| pick(
            PipChange::MatchAccent(on)
        )),
        head(look, "Accessory"),
        chips(
            look,
            Accessory::ALL,
            pip.accessory,
            Accessory::label,
            PipChange::Accessory
        ),
        head(look, "Behaviour"),
        row![
            column![
                ui::check(look, "Walks to what needs you", pip.walks, |on| pick(
                    PipChange::Walks(on)
                )),
                ui::check(look, "Away recap", pip.recap, |on| pick(PipChange::Recap(
                    on
                ))),
                ui::check(
                    look,
                    "Celebrates merges and finished missions",
                    pip.celebrates,
                    |on| pick(PipChange::Celebrates(on))
                ),
            ]
            .spacing(SP2)
            .width(Length::Fill),
            column![
                ui::check(look, "Gentle nudges", pip.nudges, |on| pick(
                    PipChange::Nudges(on)
                )),
                ui::check(look, "Sounds", pip.sound, |on| pick(PipChange::Sound(on))),
                ui::check(look, "Reacts to sessions", pip.reacts, |on| pick(
                    PipChange::Reacts(on)
                )),
            ]
            .spacing(SP2),
        ]
        .spacing(SP4),
        head(look, "Quiet hours"),
        ui::check(
            look,
            "Pip naps and stays quiet",
            pip.quiet_hours,
            |on| pick(PipChange::QuietHours(on))
        ),
        row![time(true, "From", from), time(false, "To", to)].spacing(SP4),
        head(look, "Size"),
        chips(
            look,
            PipSize::ALL,
            pip.size,
            PipSize::label,
            PipChange::Size
        ),
    ]
    .spacing(SP2)
    .width(Length::Fill)
    .into()
}
