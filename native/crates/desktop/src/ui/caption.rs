//! The window's own buttons, minimize, maximize and close, for a window without Windows' title bar.

use super::{icons, Look};
use iced::widget::button::Status;
use iced::widget::{button, row, svg};
use iced::{Background, ContentFit, Element, Length};

fn face<'a, M: Clone + 'a>(
    look: &Look,
    icon: icons::Icon,
    (width, height): (f32, f32),
    (close, active): (bool, bool),
    on_press: M,
) -> Element<'a, M> {
    let look = *look;
    let ink = if active { look.p.text2 } else { look.p.text3 };
    // Not a stop for the Tab key, as Windows' own are not: an open dialog keeps the keyboard.
    button(
        // As large as the button, so it is lit wherever the button is; the glyph keeps its own size.
        svg(icon.handle())
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(ContentFit::ScaleDown)
            .style(move |_, status| svg::Style {
                color: Some(match status {
                    svg::Status::Idle => ink,
                    svg::Status::Hovered if close => look.on_danger_fill,
                    svg::Status::Hovered => look.p.text,
                }),
            }),
    )
    .width(Length::Fixed(width))
    .height(Length::Fixed(height))
    .padding(0)
    .on_press(on_press)
    .style(move |_, status| {
        let fill = match status {
            Status::Hovered if close => Some(look.danger_fill),
            Status::Pressed if close => Some(look.danger_fill.scale_alpha(0.8)),
            Status::Hovered => Some(look.hover),
            Status::Pressed => Some(look.press),
            Status::Active | Status::Disabled => None,
        };
        button::Style {
            background: fill.map(Background::Color),
            text_color: ink,
            ..button::Style::default()
        }
    })
    .into()
}

/// What the three buttons show.
#[derive(Debug, Clone, Copy)]
pub struct Caption {
    /// The width of one button and the height of all.
    pub size: (f32, f32),
    /// Whether the window has the focus; without it the glyphs step back.
    pub active: bool,
    pub maximized: bool,
}

/// Minimize, maximize or restore, and close.
pub fn caption<'a, M: Clone + 'a>(
    look: &Look,
    shown: Caption,
    [minimize, maximize, close]: [M; 3],
) -> Element<'a, M> {
    let one = |icon, closes, message| face(look, icon, shown.size, (closes, shown.active), message);
    let icon = if shown.maximized {
        icons::WINDOW_RESTORE
    } else {
        icons::WINDOW_MAXIMIZE
    };
    row![
        super::tip_on(
            look,
            one(icons::WINDOW_MINIMIZE, false, minimize),
            "Minimize"
        ),
        // No tip here: Windows shows its snap layouts at the same place.
        one(icon, false, maximize),
        super::tip_on(look, one(icons::WINDOW_CLOSE, true, close), "Close"),
    ]
    .into()
}
