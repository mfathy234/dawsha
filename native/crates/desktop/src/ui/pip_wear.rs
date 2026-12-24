//! What Pip wears: the coat's colours and the accessories, from the same shapes as Dawsha 1's.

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
    /// What the accessories are made of: a colour that stands out on this coat.
    pub worn: Color,
    /// The lines drawn on an accessory.
    pub detail: Color,
}

const GOLD: u32 = 0xfbbf24;
const TEAL: u32 = 0x0f766e;
const BERRY: u32 = 0xbe185d;

pub(super) const fn hex(rgb: u32) -> Color {
    Color::from_rgb8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

pub fn colors(coat: Coat) -> Colors {
    let [body, shade, accent, ink, cheek] = match coat {
        Coat::Mint => [0x34d399, 0x22b07f, 0x1f9e74, 0x06281c, 0xff9fb2],
        Coat::Sky => [0x60a5fa, 0x3b82f6, 0x2563eb, 0x0b1f3a, 0xfda4af],
        Coat::Peach => [0xfdba74, 0xfb923c, 0xea7a2b, 0x3b1d0a, 0xfb7185],
        Coat::Lilac => [0xc4b5fd, 0xa78bfa, 0x8b5cf6, 0x221446, 0xf9a8d4],
        Coat::Graphite => [0x9ca3af, 0x6b7280, 0x4b5563, 0x111827, 0xfca5a5],
        Coat::Apricot => [0xfbb26b, 0xee9a4c, 0xd9752b, 0x3a1c0b, 0xf9788e],
        Coat::Cream => [0xf5dfbd, 0xe5c595, 0xc7975f, 0x3b2a18, 0xf4939f],
        Coat::Smoke => [0xb3bdca, 0x919dae, 0x6b788d, 0x171d29, 0xf49aad],
        Coat::Cocoa => [0xbc8d6d, 0xa17153, 0x7b5038, 0x23120a, 0xf58f93],
        Coat::Sage => [0xaad9b9, 0x88c29b, 0x5d9b75, 0x102b1c, 0xf593a6],
        Coat::Berry => [0xf4728f, 0xd65473, 0xe05f7f, 0x2e1420, 0xff8f9f],
        Coat::Ocean => [0x5b8def, 0x3f6fd0, 0x4a7be0, 0x0f1c3a, 0xf98a86],
        Coat::Dusk => [0xa78bfa, 0x8b6ee8, 0x9677f0, 0x1f1020, 0xe86f86],
        Coat::Marigold => [0xf6b63d, 0xde9a22, 0xe59f24, 0x35200a, 0xff8d8d],
        Coat::Pine => [0x3fae8b, 0x2e8d6f, 0x2f9577, 0x0b261d, 0xf78b8b],
        Coat::Plum => [0x9a6fd0, 0x7c54b3, 0x8259ba, 0x1c0f16, 0xe8707e],
        Coat::Clover => [0x5aa876, 0x3f885a, 0x3f885a, 0x12261a, 0xff8f97],
        Coat::Coral => [0x3f6f9e, 0x2f567d, 0x2f567d, 0x2a1210, 0xf4747c],
        Coat::Twilight => [0xe0a33c, 0xbd8426, 0xbd8426, 0x170f24, 0xe46c80],
        // Dot: its body, the light of its screen, its body again, the screen and its cheeks.
        Coat::Azure => [0x2563eb, 0x7dd3fc, 0x2563eb, 0x1e293b, 0xfb7185],
        Coat::Grape => [0x7c3aed, 0xc4b5fd, 0x7c3aed, 0x231a3d, 0xfb7185],
        Coat::Jade => [0x059669, 0x6ee7b7, 0x059669, 0x10261f, 0xfb7185],
        Coat::Clay => [0xd97a56, 0xb95f3f, 0xc86a47, 0x2e1a12, 0xf7867a],
        Coat::Oat => [0xead2ab, 0xcfae7d, 0xc4975f, 0x2c1b10, 0xee7f7a],
        Coat::Umber => [0x9a5a3c, 0x7a432b, 0x8a4e33, 0x1d0f09, 0xe8737a],
        Coat::Onyx => [0x2b303b, 0x1c2029, 0x5eead4, 0x12141b, 0xf58b98],
        Coat::Slate => [0x55657d, 0x435066, 0xfbbf24, 0x111722, 0xf5878f],
        Coat::Paper => [0xe6e9f0, 0xc3c9d6, 0x818cf8, 0x14101c, 0xe4707c],
        Coat::Aurora => [0x4fb0f2, 0x2f8fd6, 0x3a9ee6, 0x14163a, 0xff8f9f],
        Coat::Nebula => [0x8b7cf6, 0x6c5bdc, 0x7a69ea, 0x17102e, 0xf08298],
        Coat::Comet => [0x5563d6, 0x3f4bb4, 0x4956c4, 0x120d24, 0xe8748a],
    };
    let worn = match coat {
        Coat::Peach | Coat::Apricot | Coat::Cream | Coat::Berry | Coat::Twilight => TEAL,
        Coat::Smoke | Coat::Sage => BERRY,
        _ => GOLD,
    };
    Colors {
        worn: hex(worn),
        // Dark lines show on gold, light ones on the deeper colours.
        detail: if worn == GOLD { hex(ink) } else { Color::WHITE },
        body: hex(body),
        shade: hex(shade),
        accent: hex(accent),
        ink: hex(ink),
        cheek: hex(cheek),
    }
}

fn fill(frame: &mut Frame, d: &str, worn: Color) {
    frame.fill(&svg_path(d), worn);
}

fn line(frame: &mut Frame, d: &str, color: Color, width: f32) {
    let stroke = Stroke::default()
        .with_color(color)
        .with_width(width)
        .with_line_cap(LineCap::Round);
    frame.stroke(&svg_path(d), stroke);
}

fn oval(frame: &mut Frame, centre: (f32, f32), radii: (f32, f32), worn: Color) {
    frame.with_save(|f| {
        f.translate(Vector::new(centre.0, centre.1));
        f.scale_nonuniform(Vector::new(radii.0, radii.1));
        f.fill(&Path::circle(Point::ORIGIN, 1.0), worn);
    });
}

/// Draws the accessory in art units, fitted to the head.
pub(super) fn draw(frame: &mut Frame, accessory: Accessory, wear: Colors, scale: f32) {
    let (worn, ink) = (wear.worn, wear.detail);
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
                fill(f, "M32 38Q15 23 17 40Q14 54 32 46Q48 57 47 41Q48 27 32 38Z", worn);
                oval(f, (32.0, 42.0), (4.0, 5.0), worn);
                line(f, "M28 39l-3 -2m11 8l4 2", ink, 1.5 * px);
            }
            Accessory::Cap => {
                fill(f, "M36 36Q37 15 61 15Q84 15 88 36Z", worn);
                fill(f, "M34 34H91Q102 34 105 40Q85 47 68 41H34Z", worn);
                line(f, "M61 19Q68 25 68 34M38 36H91", ink, 1.5 * px);
                oval(f, (61.0, 15.0), (3.0, 2.0), worn);
            }
            Accessory::Glasses => {
                for x in [48.0, 79.0] {
                    let ring = Path::circle(Point::new(x, 64.0), 12.0);
                    f.stroke(&ring, Stroke::default().with_color(worn).with_width(3.0 * px));
                }
                line(f, "M60 62Q64 59 67 62M36 61l-8 -3M91 61l9 -3", worn, 3.0 * px);
            }
            Accessory::Scarf => {
                fill(f, "M34 91Q64 101 94 91L92 101Q66 111 35 102ZM77 103L89 102L95 118L82 119Z", worn);
                line(f, "M39 99Q64 105 83 99M84 115l7 -1", ink, 1.5 * px);
            }
            Accessory::Headphones => {
                line(f, "M23 58V49C23 10 105 10 105 49V58", worn, 3.0 * px);
                fill(f, "M20 51Q16 51 16 57V70Q16 77 23 77H28V51ZM100 51H105Q112 51 112 58V70Q112 77 105 77H100Z", worn);
                line(f, "M22 57v14M106 57v14", ink, 2.0 * px);
            }
            Accessory::PartyHat => {
                fill(f, "M43 36L64 5L85 36Q64 45 43 36Z", worn);
                line(f, "M55 20l18 4M49 29l29 4", ink, 2.0 * px);
                oval(f, (64.0, 7.0), (4.0, 4.0), worn);
            }
            Accessory::Crown => {
                fill(f, "M48 32L45 14L56 22L64 10L72 22L83 14L80 32Q64 37 48 32Z", worn);
                line(f, "M50 27Q64 31 78 27", ink, 1.5 * px);
            }
            Accessory::Flower => {
                for (dx, dy) in [(0.0, -7.5), (7.1, -2.3), (4.4, 6.1), (-4.4, 6.1), (-7.1, -2.3)] {
                    let petal = Path::circle(Point::new(92.0 + dx, 33.0 + dy), 5.4);
                    // White petals round a gold heart, or the other way about on a pale coat.
                    f.fill(&petal, if worn == hex(GOLD) { Color::WHITE } else { worn });
                }
                let middle = if worn == hex(GOLD) { worn } else { Color::WHITE };
                oval(f, (92.0, 33.0), (4.6, 4.6), middle);
            }
            Accessory::BowTie => {
                fill(f, "M64 101L49 93Q45 101 49 110ZM64 101L79 93Q83 101 79 110Z", worn);
                oval(f, (64.0, 101.0), (4.5, 5.0), worn);
                line(f, "M50 101h6M72 101h6", ink, 1.5 * px);
            }
        }
    });
}
