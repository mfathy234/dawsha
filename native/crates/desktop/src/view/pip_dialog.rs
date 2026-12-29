//! The Customize dialog: which companion, its coat, accessory, behaviour, quiet hours and size, applied as they are picked. The question
//! Home asks before Reset stands here too.

use crate::app::{App, HomeBoardMsg, Msg};
use crate::companion_prefs::{Accessory, Bond, Coat, PipChange, PipSize, Who};
use crate::home_data::HomeAsk;
use crate::home_layout::{preset, widget_title};
use crate::theme::Palette;
use crate::ui::pip_wear::colors;
use crate::ui::{self, tokens::*, Ink, Kind, Look, Role};
use crate::view::companion::{alive, motion, pip_as, together};
use iced::widget::{column, container, mouse_area, row, Row, Space};
use iced::{Alignment, Element, Length};

const WIDTH: f32 = 640.0;
/// The size each companion is drawn at where one is chosen.
const CHOICE_ART: f32 = 48.0;
/// The companions in one row of the choice.
const PER_ROW: usize = 3;
/// What the dialog takes besides its options: title, the four rows of companions, the button and the padding.
const AROUND_OPTIONS: f32 = 432.0;
/// The options never get less than this, however short the window.
const LEAST_OPTIONS: f32 = 160.0;
const SWATCH: f32 = 26.0;
/// The two as the choice of the second one shows them, and its drop-downs.
const PAIR_ART: f32 = 72.0;
const PICKER: f32 = 200.0;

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
        return Some(ui::dialog_layer(
            &look,
            question(&look, ask, app.settings.pip.who),
        ));
    }
    let (from, to) = app.home.board.pip_dialog.as_ref()?;
    let done = ui::btn(&look, Kind::Primary, "Done").on_press(send(HomeBoardMsg::ClosePip));
    let now = std::time::Instant::now();
    let choices = Who::ALL
        .chunks(PER_ROW)
        .fold(column![].spacing(SP1), |rows, line| {
            let list = line.iter().fold(row![].spacing(SP2), |list, &who| {
                list.push(choice(app, &look, who, now))
            });
            // A short last row keeps the width of the ones above.
            rows.push(
                (line.len()..PER_ROW)
                    .fold(list, |list, _| list.push(Space::new().width(Length::Fill))),
            )
        });
    let height = (app.window.height - AROUND_OPTIONS).max(LEAST_OPTIONS);
    let body = column![
        ui::t(
            &look,
            Role::DialogTitle,
            app.settings.pip.who.customize_label()
        ),
        choices,
        ui::scroll_fit(&look, options(app, &look, from, to), height),
        row![Space::new().width(Length::Fill), done],
    ]
    .spacing(SP4);
    Some(ui::dialog_layer(&look, ui::dialog_card(&look, WIDTH, body)))
}

/// One companion to pick, drawn as it looks now, with its name. The chosen one stands on the accent's wash.
fn choice(app: &App, look: &Look, who: Who, now: std::time::Instant) -> Element<'static, Msg> {
    let on = app.settings.pip.who == who;
    let face = row![
        alive(pip_as(app, who, now), motion(app), CHOICE_ART, false),
        column![
            ui::t(look, Role::SectionTitle, who.name()),
            ui::tc(look, Role::Secondary, Ink::Text2, who.kind()),
        ]
        .spacing(SP1),
    ]
    .spacing(SP3)
    .align_y(Alignment::Center);
    let face = container(face).padding(SP1).width(Length::Fill);
    let tile: Element<'static, Msg> = if on {
        ui::filled(look.accent_soft, face, true, true)
    } else {
        face.into()
    };
    let change = pick(PipChange::Who(who));
    let area = mouse_area(tile)
        .on_press(change.clone())
        .interaction(iced::mouse::Interaction::Pointer);
    container(ui::focus::stop(area).press(move || vec![change.clone()]))
        .width(Length::Fill)
        .into()
}

/// The question before Home's cards are removed or replaced.
fn question(look: &Look, ask: HomeAsk, who: Who) -> Element<'static, Msg> {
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
            widget_title(id, who),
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
    let dot = ui::color_dot(
        look,
        colors(coat).body,
        SWATCH,
        on,
        pick(PipChange::Coat(coat)),
    );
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

/// The second companion and how the two get on, with the two as they are now.
fn pair(app: &App, look: &Look) -> Element<'static, Msg> {
    let pip = &app.settings.pip;
    let nobody = ui::picker::Choice::new("", "Nobody");
    let others = Who::ALL
        .iter()
        .filter(|who| **who != pip.who)
        .map(|who| ui::picker::Choice::new(who.id(), who.name()));
    let with = ui::select_field(
        look,
        std::iter::once(nobody).chain(others).collect(),
        pip.with.map_or("", Who::id),
        PICKER,
        |id| pick(PipChange::With(Who::from_id(&id))),
    );
    let field = |label: &'static str, field: Element<'static, Msg>| {
        row![
            container(ui::tc(look, Role::Secondary, Ink::Text2, label)).width(Length::Fixed(48.0)),
            field
        ]
        .spacing(SP2)
        .align_y(Alignment::Center)
    };
    let mut fields = column![field("With", with)].spacing(SP2);
    if pip.with.is_none() {
        return fields.into();
    }
    let bonds = Bond::ALL
        .iter()
        .map(|bond| ui::picker::Choice::new(bond.id(), bond.label()))
        .collect();
    let mood = ui::select_field(look, bonds, pip.bond.id(), PICKER, |id| {
        pick(PipChange::Bond(Bond::from_id(&id).unwrap_or_default()))
    });
    fields = fields.push(field("Mood", mood)).push(ui::tc(
        look,
        Role::Secondary,
        Ink::Text2,
        pip.bond.told(),
    ));
    let art = container(together(app, PAIR_ART, std::time::Instant::now()))
        .padding(iced::Padding::ZERO.top(SP5));
    row![fields.width(Length::Fill), art]
        .spacing(SP4)
        .align_y(Alignment::End)
        .into()
}

fn options(app: &App, look: &Look, from: &str, to: &str) -> Element<'static, Msg> {
    let pip = &app.settings.pip;
    let ember = app.settings.accent == crate::settings::Accent::Ember;
    let worn = pip.worn(ember);
    let coats = Coat::of(pip.who)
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
    // Mar3y has the one he was born with, so there is nothing to choose.
    let coat = (Coat::of(pip.who).len() > 1).then(|| {
        column![
            head(look, "Coat"),
            coats,
            ui::check(look, "Match accent", pip.match_accent, |on| pick(
                PipChange::MatchAccent(on)
            )),
        ]
        .spacing(SP2)
    });
    column![
        head(look, "Together"),
        pair(app, look),
        coat,
        head(look, "Accessory"),
        chips(
            look,
            &Accessory::ALL
                .iter()
                .copied()
                .filter(|accessory| accessory.fits(pip.who))
                .collect::<Vec<_>>(),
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
        ui::check(look, pip.who.quiet_label(), pip.quiet_hours, |on| pick(
            PipChange::QuietHours(on)
        )),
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
