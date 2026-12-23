//! Draws compact QR codes with the iced canvas.

use iced::mouse;
use iced::widget::canvas::{self, Frame, Path};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};

/// Creates a QR code for a link, or returns `None` when the value cannot be encoded.
pub fn qr_code<'a, Message: 'a>(value: &str) -> Option<Element<'a, Message>> {
    if value.len() > 1024 {
        return None;
    }
    let code = qrcode::QrCode::new(value.as_bytes()).ok()?;
    let width = code.width();
    let modules = (0..width)
        .map(|y| {
            (0..width)
                .map(|x| code[(x, y)] == qrcode::Color::Dark)
                .collect()
        })
        .collect();
    Some(
        canvas::Canvas::new(QrCanvas {
            modules,
            // Dark on light in every theme: many phone cameras cannot read the inverse.
            foreground: Color::BLACK,
            background: Color::WHITE,
        })
        .width(Length::Fixed(132.0))
        .height(Length::Fixed(132.0))
        .into(),
    )
}

struct QrCanvas {
    modules: Vec<Vec<bool>>,
    foreground: Color,
    background: Color,
}

impl<Message> canvas::Program<Message> for QrCanvas {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), self.background);
        let Some(count) = u16::try_from(self.modules.len().saturating_add(8))
            .ok()
            .map(f32::from)
        else {
            return vec![frame.into_geometry()];
        };
        let module = bounds.width.min(bounds.height) / count;
        let offset_x = (bounds.width - module * count) / 2.0;
        let offset_y = (bounds.height - module * count) / 2.0;
        for (y, row) in self.modules.iter().enumerate() {
            for (x, dark) in row.iter().enumerate() {
                if *dark {
                    let (Ok(x), Ok(y)) = (u16::try_from(x), u16::try_from(y)) else {
                        continue;
                    };
                    frame.fill(
                        &Path::rectangle(
                            Point::new(
                                offset_x + (f32::from(x) + 4.0) * module,
                                offset_y + (f32::from(y) + 4.0) * module,
                            ),
                            Size::new(module, module),
                        ),
                        self.foreground,
                    );
                }
            }
        }
        vec![frame.into_geometry()]
    }
}
