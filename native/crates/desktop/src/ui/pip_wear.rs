//! What Pip wears: the coat's colours and the accessories, from the same shapes as `companionArt.ts`.

use super::svg_path::svg_path;
use crate::companion_prefs::{Accessory, Coat};
use iced::widget::canvas::{Frame, LineCap, Path, Stroke};
use iced::{Color, Point, Vector};

/// The colours of one coat.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colors {
    pub body: Color,
    pub shade: Color,
    pub accent: Color,
    pub ink: Color,
    pub cheek: Color,
}

const WORN: Color = Color::from_rgb8(0xfb, 0xbf, 0x24);

const fn hex(rgb: u32) -> Color {
    Color::from_rgb8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

pub fn colors(coat: Coat) -> Colors {
    let [body, shade, accent, ink, cheek] = match coat {
        Coat::Mint => [0x34d399, 0x22b07f, 0x1f9e74, 0x06281c, 0xff9fb2],
        Coat::Sky => [0x60a5fa, 0x3b82f6, 0x2563eb, 0x0b1f3a, 0xfda4af],
        Coat::Peach => [0xfdba74, 0xfb923c, 0xea7a2b, 0x3b1d0a, 0xfb7185],
        Coat::Lilac => [0xc4b5fd, 0xa78bfa, 0x8b5cf6, 0x221446, 0xf9a8d4],
        Coat::Graphite => [0x9ca3af, 0x6b7280, 0x4b5563, 0x111827, 0xfca5a5],
    };
    Colors {
        body: hex(body),
        shade: hex(shade),
        accent: hex(accent),
        ink: hex(ink),
        cheek: hex(cheek),
    }
}

fn fill(frame: &mut Frame, d: &str) {
    frame.fill(&svg_path(d), WORN);
}

fn line(frame: &mut Frame, d: &str, color: Color, width: f32) {
    let stroke = Stroke::default()
        .with_color(color)
        .with_width(width)
        .with_line_cap(LineCap::Round);
    frame.stroke(&svg_path(d), stroke);
}

fn oval(frame: &mut Frame, centre: (f32, f32), radii: (f32, f32)) {
    frame.with_save(|f| {
        f.translate(Vector::new(centre.0, centre.1));
        f.scale_nonuniform(Vector::new(radii.0, radii.1));
        f.fill(&Path::circle(Point::ORIGIN, 1.0), WORN);
    });
}

/// Draws the accessory in art units, fitted to the head.
pub(super) fn draw(frame: &mut Frame, accessory: Accessory, ink: Color, scale: f32) {
    if accessory == Accessory::None {
        return;
    }
    frame.with_save(|f| {
        f.translate(Vector::new(64.0, 64.0));
        f.scale(1.1_f32);
        f.translate(Vector::new(-64.0, -65.0));
        // Strokes keep their width under a scaled frame, so they are sized here.
        let px = scale * 1.1;
        match accessory {
            Accessory::None => {}
            Accessory::Bow => {
                fill(f, "M32 38Q15 23 17 40Q14 54 32 46Q48 57 47 41Q48 27 32 38Z");
                oval(f, (32.0, 42.0), (4.0, 5.0));
                line(f, "M28 39l-3 -2m11 8l4 2", ink, 1.5 * px);
            }
            Accessory::Cap => {
                fill(f, "M36 36Q37 15 61 15Q84 15 88 36Z");
                fill(f, "M34 34H91Q102 34 105 40Q85 47 68 41H34Z");
                line(f, "M61 19Q68 25 68 34M38 36H91", ink, 1.5 * px);
                oval(f, (61.0, 15.0), (3.0, 2.0));
            }
            Accessory::Glasses => {
                for x in [48.0, 79.0] {
                    let ring = Path::circle(Point::new(x, 64.0), 12.0);
                    f.stroke(&ring, Stroke::default().with_color(WORN).with_width(3.0 * px));
                }
                line(f, "M60 62Q64 59 67 62M36 61l-8 -3M91 61l9 -3", WORN, 3.0 * px);
            }
            Accessory::Scarf => {
                fill(f, "M34 91Q64 101 94 91L92 101Q66 111 35 102ZM77 103L89 102L95 118L82 119Z");
                line(f, "M39 99Q64 105 83 99M84 115l7 -1", ink, 1.5 * px);
            }
            Accessory::Headphones => {
                line(f, "M23 58V49C23 10 105 10 105 49V58", WORN, 3.0 * px);
                fill(f, "M20 51Q16 51 16 57V70Q16 77 23 77H28V51ZM100 51H105Q112 51 112 58V70Q112 77 105 77H100Z");
                line(f, "M22 57v14M106 57v14", ink, 2.0 * px);
            }
            Accessory::PartyHat => {
                fill(f, "M43 36L64 5L85 36Q64 45 43 36Z");
                line(f, "M55 20l18 4M49 29l29 4", ink, 2.0 * px);
                oval(f, (64.0, 7.0), (4.0, 4.0));
            }
        }
    });
}
