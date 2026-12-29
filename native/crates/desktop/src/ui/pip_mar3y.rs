//! Mar3y, the white cat with one green eye and one blue one, who sits on a cushion like a person on a sofa. His
//! five treats (the belly rub, the remote, the cup, the box and the ful sandwich) are in `pip_mar3y_treats`.

use super::pip::{ellipse, fill_path, lid, white, yawn, Eyes, Mouth, Pip};
use super::pip_cat_wear;
use super::pip_mar3y_treats as treats;
use super::pip_mien::{self, Pen};
use super::pip_wear::{hex, Colors};
use super::svg_path::svg_path;
use crate::companion::Mood;
use crate::gesture::{Gaze, Mien};
use iced::widget::canvas::{Frame, LineCap, LineJoin, Path, Stroke};
use iced::{Color, Point, Vector};

const HEAD: &str = "M64 26C83 26 97 34 102 50C105 58 114 64 114 78C114 97 90 106 64 106C38 106 14 97 14 78C14 64 23 58 26 50C31 34 45 26 64 26Z";
const EARS: [&str; 2] = [
    "M25 55C18 42 15 27 16.5 16Q18 10 24 12.5C36 17 47 23 55 31Z",
    "M103 55C110 42 113 27 111.5 16Q110 10 104 12.5C92 17 81 23 73 31Z",
];
const LININGS: [&str; 2] = [
    "M28.5 46C23.5 37 21 28 21.5 20Q23 17 26 18.5C33 21.5 40 26 45 31Q35 36 28.5 46Z",
    "M99.5 46C104.5 37 107 28 106.5 20Q105 17 102 18.5C95 21.5 88 26 83 31Q93 36 99.5 46Z",
];
/// The outer edge of each ear, drawn again in front of a hat's brim.
const TIPS: [&str; 2] = [
    "M25.5 53C18.5 41 15.8 27 17.3 16Q18.6 11 24 13.3C31 16 37 19 42 22L26 18.5Q23 17 21.5 20C21 28 23.5 37 28.5 46Z",
    "M102.5 53C109.5 41 112.2 27 110.7 16Q109.4 11 104 13.3C97 16 91 19 86 22L102 18.5Q105 17 106.5 20C107 28 104.5 37 99.5 46Z",
];
const BROW: &str = "M57 34q1.5 4 1 8M71 34q-1.5 4 -1 8M64 32v8";
const WHISKERS: &str =
    "M34 82Q22 80 10 81M35 88Q24 89 13 93M94 82Q106 80 118 81M93 88Q104 89 115 93";
/// Narrower than this on screen, the whiskers are left out.
const WHISKERS_FROM: f32 = 40.0;
const NOSE: &str = "M58.5 75Q64 72.5 69.5 75Q69 79 64 81Q59 79 58.5 75Z";
const SMUG: &str = "M64 81v3M54 84.5q4 5 10 0.2q6.5 5 11 -1.7";
const PLAIN: &str = "M64 81v3M58 86.5q6 -2.5 12 0";
const CUSHION: &str =
    "M92 58Q108 52 122 56Q126 57 125 62Q121 88 125 114Q126 120 119 120H90Q84 90 92 58Z";
const TORSO: &str = "M48 74C37 88 34 106 44 118Q64 124 86 118C95 104 92 88 80 74Z";
/// Left open where it meets the body, so no line crosses it.
const LEG_LONG: &str = "M54 98C42 97 28 102 18 105C9 108 9 121 19 122.5C34 124 52 123 64 119";
const LEG_BENT: &str = "M76 119C70 106 76 91 90 90C103 90 110 102 108 113C107 120 99 122 90 122Z";
const UPRIGHT: &str = "M48 82C40 94 37 108 43 117Q64 124.5 85 117C91 108 88 94 80 82Z";
const CURLED: &str =
    "M20 112C18 94 40 86 70 87C100 88 114 98 112 111Q110 121 64 121.5Q22 121 20 112Z";

const GREEN: Color = hex(0xa8b24e);
const BLUE: Color = hex(0x62aee4);
const NOSE_PINK: Color = hex(0xee9797);
const CLOTH: Color = hex(0xd9cbb8);
const SEAM: Color = hex(0xc6b59e);
/// How far the lids hang while he rests: unimpressed.
const UNIMPRESSED: f32 = 0.36;
/// How far a pupil can turn before it leaves the iris.
const REACH: (f32, f32) = (3.8, 3.0);

/// Draws in art units: strokes keep their width under a scaled frame, so they are sized with `px`.
#[derive(Clone, Copy)]
pub(super) struct Brush {
    pub(super) wear: Colors,
    pub(super) px: f32,
}

/// Where the head is, how it is turned and its size against the art.
#[derive(Clone, Copy)]
pub(super) struct At {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) turn: f32,
    pub(super) size: f32,
}

/// What the face does.
#[derive(Clone, Copy)]
pub(super) struct Face {
    pub(super) eyes: Eyes,
    pub(super) lids: f32,
    pub(super) look: (f32, f32),
    pub(super) mouth: Snout,
    /// How round the cheeks are, 0 to 1.
    pub(super) full: f32,
    pub(super) whiskers: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Snout {
    Smug,
    Plain,
    Meow,
    Yawn(f32),
    Hidden,
}

impl Brush {
    pub(super) fn line(self, f: &mut Frame, d: &str, color: Color, width: f32) {
        let stroke = Stroke::default()
            .with_color(color)
            .with_width((width * self.px).max(0.6))
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round);
        f.stroke(&svg_path(d), stroke);
    }

    /// A white shape with the soft edge that keeps him visible on a light theme.
    pub(super) fn shape(self, f: &mut Frame, d: &str) {
        fill_path(f, d, self.wear.body);
        self.line(f, d, self.wear.accent, 1.8);
    }

    /// An arm, a leg or the tail along a line.
    pub(super) fn limb(self, f: &mut Frame, d: &str, width: f32) {
        self.line(f, d, self.wear.accent, width + 3.4);
        self.line(f, d, self.wear.body, width);
    }

    pub(super) fn round(self, f: &mut Frame, at: (f32, f32), (rx, ry): (f32, f32)) {
        ellipse(f, at, (rx + 0.9, ry + 0.9), self.wear.accent);
        ellipse(f, at, (rx - 0.9, ry - 0.9), self.wear.body);
    }

    /// A foot seen from below, with its pads.
    pub(super) fn sole(self, f: &mut Frame, at: (f32, f32), turn: f32) {
        placed(f, at, turn, 1.0, |f| {
            self.round(f, (0.0, 0.0), (8.0, 9.6));
            ellipse(f, (0.0, 3.0), (3.8, 3.2), self.wear.cheek);
            for toe in [(-4.4, -2.0), (-1.6, -4.8), (1.6, -4.8), (4.4, -2.0)] {
                ellipse(f, toe, (1.5, 1.8), self.wear.cheek);
            }
        });
    }

    pub(super) fn paw(self, f: &mut Frame, at: (f32, f32), turn: f32) {
        placed(f, at, turn, 1.0, |f| {
            self.round(f, (0.0, 0.0), (7.4, 5.8));
            self.line(f, "M-2.2 1.5v2.6M2.2 1.5v2.6", self.wear.accent, 1.3);
        });
    }

    fn shaded(self, alpha: f32) -> Color {
        Color {
            a: alpha,
            ..self.wear.shade
        }
    }

    pub(super) fn cushion(self, f: &mut Frame) {
        fill_path(f, CUSHION, CLOTH);
        self.line(f, "M118 62Q114.5 88 118 113", SEAM, 1.6);
    }

    /// The tail beside the long leg, turned about its root.
    pub(super) fn side_tail(self, f: &mut Frame, turn: f32) {
        super::pip::turned(f, (46.0, 112.0), turn, |f| {
            self.limb(f, "M46 112Q24 112 13 101Q5 92 10 84", 11.0);
        });
    }

    /// Leaning back with one leg out and one knee up.
    pub(super) fn slouch(self, f: &mut Frame) {
        self.limb(f, "M84 82Q98 88 99 100", 9.5);
        placed(f, (64.0, 118.0), 0.087, 1.0, |f| {
            f.translate(Vector::new(-64.0, -118.0));
            self.shape(f, TORSO);
            fill_path(
                f,
                "M53 88Q65 96 78 88Q80 98 65 101Q51 98 53 88Z",
                self.shaded(0.5),
            );
        });
        self.shape(f, LEG_LONG);
        self.sole(f, (17.0, 113.0), -0.21);
        self.shape(f, LEG_BENT);
        placed(f, (103.0, 118.0), 0.05, 1.0, |f| {
            self.round(f, (0.0, 0.0), (13.0, 5.8));
            let toes = "M7 -1.5q2.5 1.5 2 4M2.5 -0.5q2.5 1.5 2 4";
            self.line(f, toes, self.wear.accent, 1.3);
        });
    }

    /// Sitting up with both front paws down; `down` leaves out the ones that are busy.
    pub(super) fn upright(self, f: &mut Frame, raised: (f32, f32), down: (bool, bool)) {
        self.shape(f, UPRIGHT);
        fill_path(
            f,
            "M53 96Q64 106 75 96Q77 108 64 113Q51 108 53 96Z",
            self.shaded(0.5),
        );
        for (x, up, shown) in [(53.0, raised.0, down.0), (75.0, raised.1, down.1)] {
            if shown {
                self.paw(f, (x, 118.0 - up), 0.0);
            }
        }
    }

    /// The head with what he wears.
    pub(super) fn head(self, f: &mut Frame, at: At, face: Face, pip: Pip) {
        let brush = Self {
            px: self.px * at.size,
            ..self
        };
        placed(f, (at.x, at.y), at.turn, at.size, |f| {
            f.translate(Vector::new(-64.0, -64.0));
            brush.bare_head(f, face, pip.pose.mien);
            pip_cat_wear::draw(f, pip.accessory, self.wear, brush.px);
            if pip_cat_wear::is_hat(pip.accessory) {
                for tip in TIPS {
                    fill_path(f, tip, self.wear.body);
                }
            }
            pip_mien::worn_flower(f, pip.pose.mien, (90.0, 30.0));
        });
    }

    fn bare_head(self, f: &mut Frame, face: Face, mien: Option<Mien>) {
        let wear = self.wear;
        for ear in EARS {
            self.shape(f, ear);
        }
        if face.full > 0.0 {
            for x in [26.0, 102.0] {
                self.round(f, (x, 82.0), (14.0 + 4.0 * face.full, 15.0));
            }
        }
        self.shape(f, HEAD);
        if face.full > 0.0 {
            for x in [26.0, 102.0] {
                ellipse(f, (x, 82.0), (12.0 + 4.0 * face.full, 13.0), wear.body);
            }
        }
        for lining in LININGS {
            fill_path(f, lining, wear.cheek);
        }
        self.line(f, BROW, wear.shade, 2.2);
        self.gaze(f, face, mien);
        let warm = pip_mien::blush(mien);
        let blush = Color {
            a: 0.6 + 0.2 * warm.0,
            ..wear.cheek
        };
        for x in [29.0, 99.0] {
            ellipse(f, (x, 81.0), (7.0 + 1.5 * warm.0, 4.2 + warm.1), blush);
        }
        if face.whiskers && self.px * 128.0 >= WHISKERS_FROM * 0.7 {
            self.line(f, WHISKERS, wear.accent, 1.2);
        }
        fill_path(f, NOSE, NOSE_PINK);
        if mien.is_some_and(|mien| pip_mien::lips(f, self.pen(), mien, NOSE_PINK, (64.0, 81.0))) {
            return;
        }
        match face.mouth {
            Snout::Smug => self.line(f, SMUG, wear.ink, 2.2),
            Snout::Plain => self.line(f, PLAIN, wear.ink, 2.2),
            Snout::Meow => {
                self.line(f, "M64 81v2.5", wear.ink, 2.2);
                ellipse(f, (64.0, 90.0), (5.5, 6.5), wear.ink);
                ellipse(f, (64.0, 93.2), (3.6, 2.8), NOSE_PINK);
            }
            Snout::Yawn(open) => yawn(f, open, wear),
            Snout::Hidden => {}
        }
    }

    fn pen(self) -> Pen {
        Pen {
            ink: self.wear.ink,
            px: self.px,
            size: 1.0,
        }
    }

    /// His own eyes, or the ones of the scene he is in.
    fn gaze(self, f: &mut Frame, face: Face, mien: Option<Mien>) {
        const AT: [(f32, f32); 2] = [(44.0, 63.0), (84.0, 63.0)];
        let Some(mien) = mien else {
            self.eyes(f, face);
            return;
        };
        if pip_mien::eyes(f, self.pen(), mien, AT) {
            return;
        }
        let eyes = if mien.gaze == Gaze::Wide {
            Eyes::Wide
        } else {
            Eyes::Open
        };
        self.eyes(f, Face { eyes, ..face });
        pip_mien::brows(f, self.pen(), mien, self.wear.body, (0.0, 0.0), AT);
    }

    fn eyes(self, f: &mut Frame, face: Face) {
        let ink = self.wear.ink;
        if face.eyes == Eyes::Closed || face.lids >= 0.82 {
            self.line(f, "M35 64q9 7 18 0M75 64q9 7 18 0", ink, 3.0);
            return;
        }
        let wide = face.eyes == Eyes::Wide;
        let ry = if wide { 12.5 } else { 11.3 };
        let pupil = if wide { (6.6, 8.6) } else { (5.2, 7.6) };
        let look = (
            face.look.0.clamp(-REACH.0, REACH.0),
            face.look.1.clamp(-REACH.1, REACH.1),
        );
        for (cx, iris) in [(44.0, GREEN), (84.0, BLUE)] {
            let cy = 63.0;
            ellipse(f, (cx, cy), (11.8, ry + 1.3), ink);
            ellipse(f, (cx, cy), (10.5, ry), iris);
            ellipse(f, (cx, cy + 5.5), (6.5, 4.5), white(0.28));
            let (x, y) = (cx + look.0, cy + look.1);
            ellipse(f, (x, y), pupil, ink);
            ellipse(f, (x - 3.0, y - 4.0), (2.9, 2.9), white(1.0));
            ellipse(f, (x + 2.6, y + 3.8), (1.3, 1.3), white(1.0));
            if face.lids > 0.05 {
                lid(f, (cx, cy), ry, (face.lids, 0.0), self.wear, 2.4 * self.px);
            }
        }
    }
}

/// Draws around `at`, turned and sized, and puts the frame back.
pub(super) fn placed(
    f: &mut Frame,
    at: (f32, f32),
    turn: f32,
    size: f32,
    draw: impl FnOnce(&mut Frame),
) {
    f.with_save(|f| {
        f.translate(Vector::new(at.0, at.1));
        f.rotate(turn);
        f.scale(size);
        draw(f);
    });
}

pub(super) fn draw(
    f: &mut Frame,
    pip: Pip,
    (asleep, eyes, mouth): (bool, Eyes, Mouth),
    wear: Colors,
    scale: f32,
) {
    let brush = Brush { wear, px: scale };
    if let Some((treat, t)) = pip.pose.treat {
        treats::draw(f, brush, pip, treat, t);
    } else if asleep {
        curled(f, brush, pip);
    } else {
        awake(f, brush, pip, eyes, mouth);
    }
}

fn awake(f: &mut Frame, brush: Brush, pip: Pip, eyes: Eyes, mouth: Mouth) {
    let pose = pip.pose;
    // He gets up from his cushion for the other companion.
    let raised = pose.paws != (0.0, 0.0) || pose.wave > 0.0 || pose.mien.is_some();
    let look = (pip.look.0 + pose.look.0, pip.look.1 + pose.look.1);
    let snout = |rest: Snout| {
        if pose.yawn > 0.2 {
            Snout::Yawn(pose.yawn)
        } else {
            rest
        }
    };
    if pip.mood == Mood::Waiting || raised {
        let calls = pip.mood == Mood::Waiting && !raised;
        super::pip::turned(f, (80.0, 114.0), pose.tail, |f| {
            brush.limb(f, "M80 114Q112 119 117 101Q118 90 109 87", 11.5);
        });
        brush.upright(f, pose.paws, (true, true));
        if calls {
            let swing = pip.breath * 1.5;
            brush.limb(f, "M81 98Q94 92 98 80", 9.0);
            hand(f, brush, (101.0 + swing, 76.0));
        }
        let face = Face {
            eyes,
            lids: pose.lids,
            look: if calls { (0.0, -1.0) } else { look },
            mouth: snout(if calls { Snout::Meow } else { Snout::Smug }),
            full: 0.0,
            whiskers: true,
        };
        let at = At {
            x: 62.0 + pose.nod.0,
            y: 54.0 + pose.nod.1,
            turn: -0.05,
            size: 0.84,
        };
        brush.head(f, at, face, pip);
        if calls {
            hand(f, brush, (101.0 + pip.breath * 1.5, 76.0));
        }
        return;
    }
    brush.cushion(f);
    brush.side_tail(f, pose.tail);
    brush.slouch(f);
    let working = pip.mood == Mood::Working;
    if working {
        laptop(f, brush, pip.breath);
    } else {
        brush.limb(f, "M47 84Q42 97 55 104", 9.5);
        brush.paw(f, (59.0, 105.0), 0.24);
        brush.paw(f, (98.0, 97.0), 0.42);
    }
    let face = Face {
        eyes,
        lids: if working {
            pose.lids
        } else {
            pose.lids.max(UNIMPRESSED)
        },
        look: if working { (look.0, 3.0) } else { look },
        mouth: snout(if working || mouth == Mouth::Flat {
            Snout::Plain
        } else {
            Snout::Smug
        }),
        full: 0.0,
        whiskers: true,
    };
    let (x, y, turn) = if working {
        (64.0, 48.0, 0.0)
    } else {
        (66.0, 47.0, 0.1)
    };
    let at = At {
        x: x + pose.nod.0,
        y: y + pose.nod.1,
        turn,
        size: 0.76,
    };
    brush.head(f, at, face, pip);
}

/// The paw held up to call.
fn hand(f: &mut Frame, brush: Brush, at: (f32, f32)) {
    let small = Brush {
        px: brush.px * 0.82,
        ..brush
    };
    placed(f, at, 0.28, 0.82, |f| small.sole(f, (0.0, 0.0), 0.0));
}

/// The laptop on his lap; the paws type in turn with the breath.
fn laptop(f: &mut Frame, brush: Brush, breath: f32) {
    fill_path(f, "M38 94H90L94 117H34Z", hex(0x8d98a8));
    fill_path(f, "M41 97H87L90 114H38Z", hex(0x5e6877));
    ellipse(f, (64.0, 105.5), (3.4, 3.4), hex(0xc9d2dd));
    fill_path(
        f,
        "M31 116.5H97Q98 121 94 121H34Q30 121 31 116.5Z",
        hex(0xaeb8c6),
    );
    brush.paw(f, (43.0, 95.0 + breath), -0.14);
    brush.paw(f, (85.0, 95.0 - breath), 0.14);
}

fn curled(f: &mut Frame, brush: Brush, pip: Pip) {
    brush.shape(f, CURLED);
    let face = Face {
        eyes: Eyes::Closed,
        lids: 1.0,
        look: (0.0, 0.0),
        mouth: if pip.pose.yawn > 0.2 {
            Snout::Yawn(pip.pose.yawn)
        } else {
            Snout::Plain
        },
        full: 0.0,
        whiskers: true,
    };
    let at = At {
        x: 52.0,
        y: 82.0,
        turn: -0.087,
        size: 0.72,
    };
    brush.head(f, at, face, pip);
    brush.limb(f, "M107 108Q99 119 78 117.5Q62 116 52 118", 11.5);
    brush.paw(f, (35.0, 117.0), 0.0);
}

/// A plain filled circle.
pub(super) fn dot(f: &mut Frame, at: (f32, f32), radius: f32, color: Color) {
    f.fill(&Path::circle(Point::new(at.0, at.1), radius), color);
}
