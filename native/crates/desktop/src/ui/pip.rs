//! Pip, drawn with the canvas from the same shapes as Dawsha 1's companion art:
//! the sitting puppy and the curled-up one, with the eyes and mouth each mood wears. The coat and the
//! accessory are Pip's own art, the same in every theme.

use super::pip_wear::{self, colors, Colors};
use super::svg_path::svg_path;
use super::{
    pip_cat, pip_dot, pip_fen, pip_mar3y, pip_mien, pip_nilo, pip_person, pip_pim, pip_pixel,
    pip_toy,
};
use crate::companion::Mood;
use crate::companion_prefs::{Accessory, Coat, Who};
use crate::gesture::{Gaze, Pose};
use iced::mouse;
use iced::widget::canvas as canvas_widget;
use iced::widget::canvas::{self, Frame, LineCap, Path, Stroke};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme, Vector};

/// The art's square size, in its own units.
const ART: f32 = 128.0;
/// The point on the ground that the body stretches, turns and grows about.
const GROUND: (f32, f32) = (64.0, 122.0);
/// The point it hangs from in the hand and leans about.
const HELD: (f32, f32) = (64.0, 26.0);
/// The point the tail turns on.
const TAIL_ROOT: (f32, f32) = (82.0, 104.0);
/// How far the middle of a lowered eyelid hangs below its ends.
const LID_SAG: f32 = 5.0;
/// How much farther down its outer end hangs, and the inner one less, against half the eye.
const TILT: f32 = 0.3;
/// The eyelids past this are simply shut.
const SHUT: f32 = 0.82;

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
pub(super) enum Eyes {
    Open,
    Wide,
    Down,
    Closed,
}

/// The mouth Pip wears.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mouth {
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
    pub who: Who,
    pub mood: Mood,
    pub breath: f32,
    pub lift: f32,
    pub coat: Coat,
    pub accessory: Accessory,
    /// How far the eyes are turned, across and down.
    pub look: (f32, f32),
    /// The gesture it is in the middle of.
    pub pose: Pose,
}

/// Pip's picture as a widget of `size` pixels square.
pub fn art<'a, M: 'a>(pip: Pip, size: f32) -> Element<'a, M> {
    canvas_widget(PipCanvas(pip))
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .into()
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

pub fn draw_pip(frame: &mut Frame, pip: Pip, size: Size) {
    let scale = size.width.min(size.height) / ART;
    let (mut asleep, mut eyes, mut mouth) = face(pip.mood);
    let pose = pip.pose;
    if asleep && pose.awake {
        (asleep, eyes, mouth) = (false, Eyes::Closed, Mouth::Smile);
    }
    let mut pip = pip;
    // In a scene it leans on its feet; else from the point it hangs from.
    let root = if pose.mien.is_some() { GROUND } else { HELD };
    if pose.lean != 0.0 && !pip_pixel::is_pixel(pip.who) {
        let held = Vector::new(root.0 * scale, root.1 * scale);
        frame.translate(held);
        frame.rotate(pose.lean);
        frame.translate(Vector::new(-held.x, -held.y));
    }
    if pose.look != (0.0, 0.0) {
        pip.look = pose.look;
    }
    if pip_pixel::is_pixel(pip.who) {
        pip_pixel::draw(frame, &pip, asleep, root.1, scale);
        return;
    }
    frame.scale(scale);
    let wear = colors(pip.coat);
    frame.with_save(|f| {
        f.translate(Vector::new(0.0, -(pip.breath + pip.lift + pose.lift)));
        if pose.squash != (1.0, 1.0) {
            f.translate(Vector::new(GROUND.0, GROUND.1));
            f.scale_nonuniform(Vector::new(pose.squash.0, pose.squash.1));
            f.translate(Vector::new(-GROUND.0, -GROUND.1));
        }
        match pip.who {
            Who::Pip => draw_puppy(f, pip, (asleep, eyes, mouth), wear, scale),
            Who::Mishmish => pip_cat::draw(f, pip, (asleep, eyes, mouth), wear, scale),
            Who::Nilo => {
                pip_person::draw(f, &pip_nilo::NILO, pip, (asleep, eyes, mouth), wear, scale)
            }
            Who::Pim => pip_person::draw(f, &pip_pim::PIM, pip, (asleep, eyes, mouth), wear, scale),
            Who::Fen => pip_person::draw(f, &pip_fen::FEN, pip, (asleep, eyes, mouth), wear, scale),
            Who::Mar3y => pip_mar3y::draw(f, pip, (asleep, eyes, mouth), wear, scale),
            Who::Dot => pip_dot::draw(f, pip, asleep, wear, scale),
            Who::Claude | Who::Codex | Who::Antigravity => {}
        }
    });
    if let Some(toy) = pose.toy {
        pip_toy::draw(frame, pip.who, toy, scale);
    }
}

fn draw_puppy(
    frame: &mut Frame,
    pip: Pip,
    (asleep, eyes, mouth): (bool, Eyes, Mouth),
    wear: Colors,
    scale: f32,
) {
    if asleep {
        draw_sleeping(frame, eyes, mouth, wear, pip, scale);
        frame.translate(Vector::new(0.0, 26.0));
        frame.scale_nonuniform(Vector::new(1.0, 0.8));
    } else {
        draw_sitting(frame, eyes, mouth, wear, pip, scale);
        frame.translate(Vector::new(pip.pose.nod.0, pip.pose.nod.1));
    }
    pip_wear::draw(frame, pip.accessory, wear, scale);
}

fn draw_sitting(frame: &mut Frame, eyes: Eyes, mouth: Mouth, wear: Colors, pip: Pip, px: f32) {
    let pose = pip.pose;
    turned(frame, TAIL_ROOT, pose.tail, |f| {
        fill_path(f, TAIL_SIT, wear.accent)
    });
    fill_path(frame, BODY_SIT, wear.body);
    ellipse(frame, (64.0, 108.0), (11.0, 10.0), white(0.32));
    frame.with_save(|f| {
        f.translate(Vector::new(pose.nod.0, pose.nod.1));
        head(f, eyes, mouth, wear, pip, px);
    });
    ellipse(frame, (52.0, 119.0 - pose.paws.0), (9.0, 6.0), wear.accent);
    ellipse(frame, (76.0, 119.0 - pose.paws.1), (9.0, 6.0), wear.accent);
}

/// Draws with the frame turned by `angle` about `root`.
pub(super) fn turned(
    frame: &mut Frame,
    root: (f32, f32),
    angle: f32,
    draw: impl FnOnce(&mut Frame),
) {
    if angle == 0.0 {
        draw(frame);
        return;
    }
    frame.with_save(|f| {
        f.translate(Vector::new(root.0, root.1));
        f.rotate(angle);
        f.translate(Vector::new(-root.0, -root.1));
        draw(f);
    });
}

fn draw_sleeping(frame: &mut Frame, eyes: Eyes, mouth: Mouth, wear: Colors, pip: Pip, px: f32) {
    fill_path(frame, TAIL_SLEEP, wear.accent);
    ellipse(frame, (64.0, 112.0), (34.0, 10.0), wear.body);
    frame.with_save(|f| {
        f.translate(Vector::new(0.0, 26.0));
        f.scale_nonuniform(Vector::new(1.0, 0.8));
        head(f, eyes, mouth, wear, pip, px);
    });
    ellipse(frame, (46.0, 118.0), (12.0, 6.0), wear.accent);
    ellipse(frame, (70.0, 119.0), (10.0, 5.0), wear.accent);
}

fn head(frame: &mut Frame, eyes: Eyes, mouth: Mouth, wear: Colors, pip: Pip, px: f32) {
    ellipse(frame, (64.0, 64.0), (50.0, 44.0), wear.body);
    ellipse(frame, (64.0, 85.0), (21.0, 14.0), white(0.2));
    fill_path(frame, EAR_LEFT, wear.accent);
    fill_path(frame, EAR_RIGHT, wear.accent);
    fill_path(frame, TUFT, wear.accent);
    gaze(frame, eyes, wear, pip.look, &pip, px);
    let warm = pip_mien::blush(pip.pose.mien);
    let cheek = (9.0 + warm.0, 5.2 + warm.1);
    ellipse(frame, (25.0, 82.0), cheek, wear.cheek);
    ellipse(frame, (103.0, 82.0), cheek, wear.cheek);
    fill_path(frame, NOSE, wear.ink);
    if pip.pose.yawn > 0.2 {
        yawn(frame, pip.pose.yawn, wear);
    } else if !lips(frame, wear, &pip, px, 84.0) {
        mouth_of(frame, mouth, wear);
    }
    pip_mien::worn_flower(frame, pip.pose.mien, (92.0, 28.0));
}

pub(super) fn yawn(frame: &mut Frame, open: f32, wear: Colors) {
    let tall = 2.0 + 7.0 * open;
    let middle = 87.0 + tall * 0.6;
    ellipse(frame, (64.0, middle), (4.0 + 4.0 * open, tall), wear.ink);
    ellipse(
        frame,
        (64.0, middle + tall * 0.45),
        (2.5 + 2.5 * open, tall * 0.42),
        wear.cheek,
    );
}

fn pen(wear: Colors, px: f32) -> pip_mien::Pen {
    pip_mien::Pen {
        ink: wear.ink,
        px,
        size: 1.0,
    }
}

/// The eyes of a companion with the common face: its own, or the ones of the scene it is in.
pub(super) fn gaze(
    frame: &mut Frame,
    eyes: Eyes,
    wear: Colors,
    look: (f32, f32),
    pip: &Pip,
    px: f32,
) {
    const AT: [(f32, f32); 2] = [(46.0, 66.0), (82.0, 66.0)];
    let Some(mien) = pip.pose.mien else {
        eyes_of(frame, eyes, wear, look, pip.pose.lids);
        return;
    };
    if pip_mien::eyes(frame, pen(wear, px), mien, AT) {
        return;
    }
    let eyes = if mien.gaze == Gaze::Wide {
        Eyes::Wide
    } else {
        Eyes::Open
    };
    eyes_of(frame, eyes, wear, look, pip.pose.lids);
    pip_mien::brows(frame, pen(wear, px), mien, wear.body, look, AT);
}

/// The mouth of the scene it is in, under a nose that ends at `y`; false when it wears its own.
pub(super) fn lips(frame: &mut Frame, wear: Colors, pip: &Pip, px: f32, y: f32) -> bool {
    pip.pose
        .mien
        .is_some_and(|mien| pip_mien::lips(frame, pen(wear, px), mien, wear.cheek, (64.0, y)))
}

pub(super) fn eyes_of(frame: &mut Frame, eyes: Eyes, wear: Colors, look: (f32, f32), lids: f32) {
    let ry = match eyes {
        Eyes::Open => 12.0,
        Eyes::Wide => 13.0,
        Eyes::Down => 11.5,
        Eyes::Closed => 0.0,
    };
    if eyes == Eyes::Closed || lids >= SHUT {
        stroke_path(frame, EYES_CLOSED, 3.2, wear.ink);
        return;
    }
    for (cx, outward) in [(46.0, -1.0), (82.0, 1.0)] {
        eye(frame, cx, ry, wear.ink, look);
        if lids > 0.05 {
            let at = (cx + look.0, 66.0 + look.1);
            lid(frame, at, ry, (lids, outward), wear, 2.0);
        }
    }
}

/// The upper eyelid: the top of the eye covered with the coat, along a dark lash line that sags a
/// little and falls `outward`, to the left (-1) or the right (1), so half-shut eyes look drowsy and not cross.
pub(super) fn lid(
    frame: &mut Frame,
    (cx, cy): (f32, f32),
    ry: f32,
    (down, outward): (f32, f32),
    wear: Colors,
    lash: f32,
) {
    let (rx, ry) = (11.2, ry + 0.7);
    let edge = |tilt: f32| (2.0 * down - 1.0 + tilt * TILT).clamp(-1.0, 1.0).asin();
    let at = |angle: f32| Point::new(cx + rx * angle.cos(), cy + ry * angle.sin());
    let (from, to) = (
        std::f32::consts::PI - edge(-outward),
        std::f32::consts::TAU + edge(outward),
    );
    let sag = Point::new(cx, (at(from).y + at(to).y) / 2.0 + LID_SAG * down);
    let cover = Path::new(|path| {
        path.move_to(at(from));
        for step in 1..=16 {
            path.line_to(at(from + (to - from) * step as f32 / 16.0));
        }
        path.quadratic_curve_to(sag, at(from));
        path.close();
    });
    frame.fill(&cover, wear.body);
    let stroke = Stroke::default()
        .with_color(wear.ink)
        .with_width(lash)
        .with_line_cap(LineCap::Round);
    let line = Path::new(|path| {
        path.move_to(at(from));
        path.quadratic_curve_to(sag, at(to));
    });
    frame.stroke(&line, stroke);
}

/// One eye: the dark lens, its glints and the light spot.
fn eye(frame: &mut Frame, cx: f32, ry: f32, ink: Color, look: (f32, f32)) {
    let (cx, cy) = (cx + look.0, 66.0 + look.1);
    ellipse(frame, (cx, cy), (10.5, ry), ink);
    ellipse(frame, (cx, cy + 5.0), (6.5, 4.5), white(0.13));
    ellipse(frame, (cx - 3.8, cy - 5.4), (4.6, 4.6), white(1.0));
    ellipse(frame, (cx + 4.2, cy + 5.6), (2.2, 2.2), white(1.0));
}

fn mouth_of(frame: &mut Frame, mouth: Mouth, wear: Colors) {
    match mouth {
        Mouth::Smile => stroke_path(frame, MOUTH_SMILE, 2.2, wear.ink),
        Mouth::Flat => stroke_path(frame, MOUTH_FLAT, 2.2, wear.ink),
        Mouth::Pant => {
            fill_path(frame, MOUTH_PANT, wear.ink);
            fill_path(frame, MOUTH_PANT_TONGUE, wear.cheek);
        }
    }
}

pub(super) fn white(alpha: f32) -> Color {
    Color {
        a: alpha,
        ..Color::WHITE
    }
}

pub(super) fn ellipse(frame: &mut Frame, centre: (f32, f32), radii: (f32, f32), color: Color) {
    frame.with_save(|f| {
        f.translate(Vector::new(centre.0, centre.1));
        f.scale_nonuniform(Vector::new(radii.0, radii.1));
        f.fill(&Path::circle(Point::ORIGIN, 1.0), color);
    });
}

pub(super) fn fill_path(frame: &mut Frame, d: &str, color: Color) {
    frame.fill(&svg_path(d), color);
}

pub(super) fn stroke_path(frame: &mut Frame, d: &str, width: f32, ink: Color) {
    let stroke = Stroke::default()
        .with_color(ink)
        .with_width(width)
        .with_line_cap(LineCap::Round);
    frame.stroke(&svg_path(d), stroke);
}
