//! Pip, drawn with the canvas from the same shapes as Electron's companion art (`companionArt.ts`):
//! the sitting puppy and the curled-up one, with the eyes and mouth each mood wears. Colours are
//! the mint palette's. Clicking Pip opens the session that waits for the user.

use super::svg_path::svg_path;
use crate::app::{App, Msg};
use crate::companion::Mood;
use iced::mouse;
use iced::widget::canvas::{self, Frame, LineCap, Path, Stroke};
use iced::widget::{canvas as canvas_widget, mouse_area};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme, Vector};

/// The art's square size, in its own units.
const ART: f32 = 128.0;

const BODY: u32 = 0x34d399;
const ACCENT: u32 = 0x1f9e74;
const INK: u32 = 0x06281c;
const CHEEK: u32 = 0xff9fb2;

const fn hex(rgb: u32) -> Color {
    Color::from_rgb8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

const EAR_LEFT: &str = "M28 36C10 30 2 56 9 78C13 92 30 88 36 62Q38 46 28 36Z";
const EAR_RIGHT: &str = "M100 36C118 30 126 56 119 78C115 92 98 88 92 62Q90 46 100 36Z";
const TUFT: &str = "M56 21Q58 11 66 14Q72 17 69 23Q64 18 56 21Z";
const NOSE: &str = "M58 78.5Q58 75.5 64 75.5Q70 75.5 70 78.5Q70 83.5 64 84.5Q58 83.5 58 78.5Z";
const TAIL_SIT: &str = "M79 108C100 110 112 99 106 90C102 86 100 99 80 99Z";
const TAIL_SLEEP: &str =
    "M88 112C112 112 120 94 108 88C100 85 100 94 106 97C108 102 98 106 88 104Z";
const BODY_SIT: &str = "M47 102Q47 91 64 91Q81 91 81 102V112Q81 122 64 122Q47 122 47 112Z";
const EYES_CLOSED: &str = "M36 66q10 9 20 0M72 66q10 9 20 0";
const MOUTH_SMILE: &str = "M64 83.5v3M57.5 88q3.2 4 6.5 -1.5q3.3 5.5 6.5 1.5";
const MOUTH_PANT: &str = "M58 87Q64 90.5 70 87Z";
const MOUTH_PANT_TONGUE: &str = "M60.5 88.5h7V95Q64 100.5 60.5 95Z";
const MOUTH_FLAT: &str = "M59 90.5h10";

/// The eyes Pip wears: open, wide-eyed, looking down, or closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Eyes {
    Open,
    Wide,
    Down,
    Closed,
}

/// The mouth Pip wears.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mouth {
    Smile,
    Flat,
    Pant,
}

/// The pictures for each mood, as the art does: asleep, or sitting with a face.
fn face(mood: Mood) -> (bool, Eyes, Mouth) {
    match mood {
        Mood::Sleeping => (true, Eyes::Closed, Mouth::Flat),
        Mood::Waiting => (false, Eyes::Wide, Mouth::Smile),
        Mood::Working => (false, Eyes::Down, Mouth::Pant),
        Mood::Idle => (false, Eyes::Open, Mouth::Smile),
    }
}

/// Pip's picture at one moment: the mood, the breath and the hop, in art units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pip {
    pub mood: Mood,
    pub breath: f32,
    pub lift: f32,
}

/// Pip as a widget of `size` pixels square. A click on Pip is `Msg::PetPressed`.
pub fn pip(pip: Pip, size: f32) -> Element<'static, Msg> {
    let drawing = canvas_widget(PipCanvas(pip))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size));
    mouse_area(drawing).on_press(Msg::PetPressed).into()
}

/// Pip's picture for the window's companion, drawn at the moment it is asked for.
pub fn pip_for(app: &App, now: std::time::Instant) -> Pip {
    Pip {
        mood: app.companion.mood(now),
        breath: app.companion.breath(),
        lift: app.companion.lift(),
    }
}

struct PipCanvas(Pip);

impl<Message> canvas::Program<Message> for PipCanvas {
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
        draw_pip(&mut frame, self.0, bounds.size());
        vec![frame.into_geometry()]
    }
}

fn draw_pip(frame: &mut Frame, pip: Pip, size: Size) {
    let scale = size.width.min(size.height) / ART;
    let (asleep, eyes, mouth) = face(pip.mood);
    frame.scale(scale);
    frame.translate(Vector::new(0.0, -(pip.breath + pip.lift)));
    if asleep {
        draw_sleeping(frame, eyes, mouth);
    } else {
        draw_sitting(frame, eyes, mouth);
    }
}

fn draw_sitting(frame: &mut Frame, eyes: Eyes, mouth: Mouth) {
    fill_path(frame, TAIL_SIT, hex(ACCENT));
    fill_path(frame, BODY_SIT, hex(BODY));
    ellipse(frame, (64.0, 108.0), (11.0, 10.0), white(0.32));
    head(frame, eyes, mouth);
    ellipse(frame, (52.0, 119.0), (9.0, 6.0), hex(ACCENT));
    ellipse(frame, (76.0, 119.0), (9.0, 6.0), hex(ACCENT));
}

fn draw_sleeping(frame: &mut Frame, eyes: Eyes, mouth: Mouth) {
    fill_path(frame, TAIL_SLEEP, hex(ACCENT));
    ellipse(frame, (64.0, 112.0), (34.0, 10.0), hex(BODY));
    frame.with_save(|f| {
        f.translate(Vector::new(0.0, 26.0));
        f.scale_nonuniform(Vector::new(1.0, 0.8));
        head(f, eyes, mouth);
    });
    ellipse(frame, (46.0, 118.0), (12.0, 6.0), hex(ACCENT));
    ellipse(frame, (70.0, 119.0), (10.0, 5.0), hex(ACCENT));
}

fn head(frame: &mut Frame, eyes: Eyes, mouth: Mouth) {
    ellipse(frame, (64.0, 64.0), (50.0, 44.0), hex(BODY));
    ellipse(frame, (64.0, 85.0), (21.0, 14.0), white(0.2));
    fill_path(frame, EAR_LEFT, hex(ACCENT));
    fill_path(frame, EAR_RIGHT, hex(ACCENT));
    fill_path(frame, TUFT, hex(ACCENT));
    eyes_of(frame, eyes);
    ellipse(frame, (25.0, 82.0), (9.0, 5.2), hex(CHEEK));
    ellipse(frame, (103.0, 82.0), (9.0, 5.2), hex(CHEEK));
    fill_path(frame, NOSE, hex(INK));
    mouth_of(frame, mouth);
}

fn eyes_of(frame: &mut Frame, eyes: Eyes) {
    match eyes {
        Eyes::Open => {
            eye(frame, 46.0, 12.0);
            eye(frame, 82.0, 12.0);
        }
        Eyes::Wide => {
            eye(frame, 46.0, 13.0);
            eye(frame, 82.0, 13.0);
        }
        Eyes::Down => {
            eye(frame, 46.0, 11.5);
            eye(frame, 82.0, 11.5);
        }
        Eyes::Closed => stroke_path(frame, EYES_CLOSED, 3.2),
    }
}

/// One eye: the dark lens, its glints and the light spot.
fn eye(frame: &mut Frame, cx: f32, ry: f32) {
    ellipse(frame, (cx, 66.0), (10.5, ry), hex(INK));
    ellipse(frame, (cx, 71.0), (6.5, 4.5), white(0.13));
    ellipse(frame, (cx - 3.8, 60.6), (4.6, 4.6), white(1.0));
    ellipse(frame, (cx + 4.2, 71.6), (2.2, 2.2), white(1.0));
}

fn mouth_of(frame: &mut Frame, mouth: Mouth) {
    match mouth {
        Mouth::Smile => stroke_path(frame, MOUTH_SMILE, 2.2),
        Mouth::Flat => stroke_path(frame, MOUTH_FLAT, 2.2),
        Mouth::Pant => {
            fill_path(frame, MOUTH_PANT, hex(INK));
            fill_path(frame, MOUTH_PANT_TONGUE, hex(CHEEK));
        }
    }
}

fn white(alpha: f32) -> Color {
    Color {
        a: alpha,
        ..Color::WHITE
    }
}

fn ellipse(frame: &mut Frame, centre: (f32, f32), radii: (f32, f32), color: Color) {
    frame.with_save(|f| {
        f.translate(Vector::new(centre.0, centre.1));
        f.scale_nonuniform(Vector::new(radii.0, radii.1));
        f.fill(&Path::circle(Point::ORIGIN, 1.0), color);
    });
}

fn fill_path(frame: &mut Frame, d: &str, color: Color) {
    frame.fill(&svg_path(d), color);
}

fn stroke_path(frame: &mut Frame, d: &str, width: f32) {
    let stroke = Stroke::default()
        .with_color(hex(INK))
        .with_width(width)
        .with_line_cap(LineCap::Round);
    frame.stroke(&svg_path(d), stroke);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_mood_wears_its_own_face() {
        assert_eq!(face(Mood::Sleeping), (true, Eyes::Closed, Mouth::Flat));
        assert_eq!(face(Mood::Waiting), (false, Eyes::Wide, Mouth::Smile));
        assert_eq!(face(Mood::Working), (false, Eyes::Down, Mouth::Pant));
        assert_eq!(face(Mood::Idle), (false, Eyes::Open, Mouth::Smile));
    }
}
