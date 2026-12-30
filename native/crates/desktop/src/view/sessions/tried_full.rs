//! One picture of a tried thing over the whole window, to look at it closely.

use super::tried::{copy_button, kind_chip, send};
use crate::app::turns::{TriedMsg, CLOSER as STEP};
use crate::app::{App, Msg};
use crate::tried::Copied;
use crate::ui::zoomed::{zoomed, Lens};
use crate::ui::{self, icons, IconSize, Ink, Look, Role, SegStyle};
use iced::widget::{column, container, opaque, row, Space};
use iced::{Alignment, Element, Length, Size};

/// The title's row, as high as the window's own buttons beside it, and the row of controls.
const HEAD: f32 = 48.0;
const FOOT: f32 = 56.0;
/// The window's own buttons lie over the end of the title's row.
const BUTTONS: f32 = 168.0;
/// As wide as "1200%", so nothing moves while it counts.
const PERCENT: f32 = 48.0;

/// The picture that fills the window.
pub(in crate::view) fn layer<'a>(app: &'a App, look: &Look) -> Option<Element<'a, Msg>> {
    let tries = &app.turns.tries;
    let full = tries.full?;
    let (_, tried) = tries.opened()?;
    let shot = tried
        .before
        .as_ref()
        .filter(|_| full.before)
        .unwrap_or(&tried.after);
    let room = Size::new(app.window.width, app.window.height - HEAD - FOOT);
    let percent = full.lens.percent(room, shot.size);
    let picture = zoomed(shot.full.clone(), shot.size, full.lens, |lens| {
        send(TriedMsg::Lens(lens))
    });
    let whole = column![
        head(app, look),
        container(picture).width(Length::Fill).height(Length::Fill),
        foot(app, look, percent),
    ];
    let ground = ui::start_kit::cover(look, whole);
    Some(opaque(ui::focus::layer(ground)))
}

fn head<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let tries = &app.turns.tries;
    let mut head = row![]
        .spacing(ui::tokens::SP3)
        .align_y(Alignment::Center)
        .height(Length::Fixed(HEAD))
        .padding([0.0, ui::tokens::SP4]);
    if let Some((_, tried)) = tries.opened() {
        let title = ui::fit_line(look, Role::DialogTitle, Ink::Text, tried.title.clone());
        head = head.push(container(title).max_width((app.window.width - 360.0).max(120.0)));
        head = head.push(kind_chip(look, tried));
    }
    if let Some((at, count)) = tries.place().filter(|(_, count)| *count > 1) {
        let words = format!("{} of {count}", at + 1);
        head = head.push(ui::line(look, Role::Secondary, Ink::Text3, words));
    }
    head.push(Space::new().width(Length::Fixed(BUTTONS))).into()
}

fn foot<'a>(app: &App, look: &Look, percent: u32) -> Element<'a, Msg> {
    let tries = &app.turns.tries;
    let (Some(full), Some((session, tried))) = (tries.full, tries.opened()) else {
        return Space::new().into();
    };
    let tool = |icon, tip, message: Option<TriedMsg>| {
        ui::icon_btn(look, icon, tip, IconSize::Md, false, message.map(send))
    };
    let mut foot = row![].spacing(ui::tokens::SP2).align_y(Alignment::Center);
    if let Some((at, count)) = tries.place().filter(|(_, count)| *count > 1) {
        let step = |by, can: bool| can.then_some(TriedMsg::Step(by));
        foot = foot
            .push(tool(
                icons::CHEVRON_LEFT,
                "Previous (Left)",
                step(-1, at > 0),
            ))
            .push(tool(
                icons::CHEVRON_RIGHT,
                "Next (Right)",
                step(1, at + 1 < count),
            ));
    }
    let before = full.before && tried.before.is_some();
    if tried.before.is_some() {
        let one = |words: &str, side: bool| {
            ui::segment(words, before == side, send(TriedMsg::Full(Some(side))))
        };
        let items = vec![one("Before", true), one("After", false)];
        foot = foot.push(ui::segmented(look, SegStyle::Quiet, true, items));
    }
    let lens = full.lens;
    let closer = |by| Some(TriedMsg::Lens(lens.closer(by)));
    let whole = lens.zoom <= 1.0;
    let share = container(ui::line(
        look,
        Role::Label,
        Ink::Text2,
        format!("{percent}%"),
    ))
    .center_x(Length::Fixed(PERCENT));
    let which = Copied {
        session,
        title: tried.title.clone(),
        before,
    };
    let foot = foot
        .push(tool(
            icons::MINUS,
            "Smaller (-)",
            closer(1.0 / STEP).filter(|_| !whole),
        ))
        .push(share)
        .push(tool(icons::PLUS, "Larger (+)", closer(STEP)))
        .push(
            ui::btn(look, ui::Kind::Ghost, "Whole picture")
                .size(ui::Size::Sm)
                .on_press_maybe((!whole).then(|| send(TriedMsg::Lens(Lens::default())))),
        )
        .push(copy_button(app, look, which))
        .push(tool(
            icons::RESTORE,
            "Leave full screen (Esc)",
            Some(TriedMsg::Full(None)),
        ));
    container(foot)
        .center_x(Length::Fill)
        .center_y(Length::Fixed(FOOT))
        .into()
}
