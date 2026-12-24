//! What the people companions share: the stance a mood or gesture puts one in, its face, arms, laptop and the
//! things around it. Each character draws its own head and body, in the art units Pip and Mishmish use.

use super::pip::{ellipse, eyes_of, fill_path, stroke_path, white, yawn, Eyes, Mouth, Pip};
use super::pip_wear::{self, hex, Colors};
use crate::companion::Mood;
use iced::widget::canvas::{Frame, Path};
use iced::{Color, Point, Size, Vector};

/// The size of a person against the art's square, about the ground, so a hop keeps room above the head.
pub(super) const ROOM: f32 = 0.92;
const ABOUT: (f32, f32) = (64.0, 124.0);
/// The head against the sizes it is drawn in, about its crown, so a body shows below it.
const HEAD: f32 = 0.91;
const CROWN: (f32, f32) = (64.0, 15.0);
const BODY: &str = "M44 104Q46 93 64 93Q82 93 84 104V112Q84 121 64 121Q44 121 44 112Z";

/// How a person holds itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Stance {
    Sit,
    /// At its laptop.
    Work,
    /// Someone waits for the user.
    Worried,
    /// Arms up.
    Cheer,
    Sleep,
}

/// The colours of one character in one coat that the coat's own colours do not cover.
#[derive(Debug, Clone, Copy)]
pub(super) struct Kit {
    pub skin: Color,
    pub hair: Color,
    /// The arms of a sitting person.
    pub sleeve: Color,
    /// What it lies on when asleep.
    pub rest: Color,
    pub shoe: Color,
    /// The accent only this character wears: a bobble, a scarf, a leaf.
    pub pop: Color,
    /// A second one: a satchel, a stem, a shirt.
    pub extra: Color,
    /// An edge round the arms, for clothes too dark to show on a dark window.
    pub rim: Option<Color>,
}

/// What one character draws itself.
pub(super) struct Person {
    pub kit: fn(Colors, &Pip) -> Kit,
    /// Behind the head: the body and what hangs on it.
    pub body: fn(&mut Frame, Colors, Kit, Stance, f32),
    /// The head and face, in the head's own place.
    pub head: fn(&mut Frame, &Shown, f32),
    /// Where the cheeks are, to the left and right.
    pub cheeks: (f32, f32),
    /// Whether the right hand holds something while it sits.
    pub holds: bool,
    /// How high it floats over its shadow; 0 for one that sits on the ground.
    pub hover: f32,
}

/// What the head shows at this moment.
pub(super) struct Shown {
    pub pip: Pip,
    pub wear: Colors,
    pub kit: Kit,
    pub stance: Stance,
    pub eyes: Eyes,
    pub mouth: Mouth,
    pub cheeks: (f32, f32),
}

fn stance(pip: &Pip, asleep: bool) -> Stance {
    let pose = pip.pose;
    if asleep {
        Stance::Sleep
    } else if pose.wave > 0.0 || pose.toy.is_some() {
        Stance::Sit
    } else if pip.mood == Mood::Waiting {
        Stance::Worried
    } else if pip.lift > 0.0 {
        Stance::Cheer
    } else if pip.mood == Mood::Working {
        Stance::Work
    } else {
        Stance::Sit
    }
}

pub(super) fn draw(
    frame: &mut Frame,
    person: &Person,
    pip: Pip,
    (asleep, eyes, mouth): (bool, Eyes, Mouth),
    wear: Colors,
    scale: f32,
) {
    let kit = (person.kit)(wear, &pip);
    let shown = Shown {
        pip,
        wear,
        kit,
        stance: stance(&pip, asleep),
        eyes,
        mouth,
        cheeks: person.cheeks,
    };
    frame.translate(Vector::new(ABOUT.0, ABOUT.1));
    frame.scale(ROOM);
    frame.translate(Vector::new(-ABOUT.0, -ABOUT.1));
    let px = scale * ROOM;
    if person.hover > 0.0 && shown.stance != Stance::Sleep {
        float(frame, person.hover, &pip);
    }
    if shown.stance == Stance::Sleep {
        if let Some(rim) = kit.rim {
            ellipse(frame, (64.0, 112.0), (39.0, 13.5), rim);
        }
        ellipse(frame, (64.0, 112.0), (36.0, 11.0), kit.rest);
        frame.with_save(|f| {
            f.translate(Vector::new(0.0, 26.0));
            f.scale_nonuniform(Vector::new(1.0, 0.8));
            head(f, person, &shown, px);
        });
        ellipse(frame, (46.0, 117.0), (9.0, 6.5), kit.skin);
        ellipse(frame, (82.0, 117.0), (9.0, 6.5), kit.skin);
        snores(frame, px);
        return;
    }
    (person.body)(frame, wear, kit, shown.stance, px);
    frame.with_save(|f| {
        f.translate(Vector::new(pip.pose.nod.0, pip.pose.nod.1));
        head(f, person, &shown, px);
    });
    if shown.stance == Stance::Work {
        laptop(frame, kit, px);
    } else {
        arms(frame, person, &shown, px);
    }
    if shown.stance == Stance::Worried {
        sweat(frame);
    }
}

/// Leaves a shadow on the ground and lifts what is drawn after it; the breath swings it a little further than
/// the others, only when a picture is drawn anyway.
fn float(frame: &mut Frame, hover: f32, pip: &Pip) {
    let risen = (pip.breath + pip.lift + pip.pose.lift) / ROOM;
    let shadow = Color {
        a: 0.3,
        ..hex(0x6d5bd0)
    };
    ellipse(frame, (64.0, 122.0 + risen), (27.0, 4.0), shadow);
    // A hop takes the place of the hover, so the head never leaves the picture.
    let held = (hover - pip.lift - pip.pose.lift).max(0.0);
    frame.translate(Vector::new(0.0, -(held + pip.breath)));
}

/// The head with what it wears.
fn head(frame: &mut Frame, person: &Person, shown: &Shown, px: f32) {
    frame.with_save(|f| {
        f.translate(Vector::new(CROWN.0, CROWN.1));
        f.scale(HEAD);
        f.translate(Vector::new(-CROWN.0, -CROWN.1));
        let px = px * HEAD;
        (person.head)(f, shown, px);
        if shown.pip.accessory.fits(shown.pip.who) {
            pip_wear::draw(f, shown.pip.accessory, shown.wear, px);
        }
    });
}

/// A line `width` art units wide that stays visible on a small companion.
pub(super) fn line(frame: &mut Frame, d: &str, width: f32, ink: Color, px: f32) {
    stroke_path(frame, d, (width * px).max(0.8), ink);
}

/// The eyes, cheeks and mouth on skin.
pub(super) fn face(frame: &mut Frame, shown: &Shown, px: f32) {
    let (pip, kit, ink) = (shown.pip, shown.kit, shown.wear.ink);
    let skin = Colors {
        body: kit.skin,
        ..shown.wear
    };
    let look = |down: f32| (pip.look.0, pip.look.1 + down);
    match shown.stance {
        Stance::Cheer => line(frame, "M37 70Q46 56 55 70M73 70Q82 56 91 70", 3.8, ink, px),
        Stance::Worried => {
            eyes_of(frame, Eyes::Wide, skin, look(2.0), pip.pose.lids);
            line(frame, "M37 51Q43 50 51 45M91 51Q85 50 77 45", 3.0, ink, px);
        }
        Stance::Work => eyes_of(frame, Eyes::Down, skin, look(2.5), pip.pose.lids),
        Stance::Sit | Stance::Sleep => {
            eyes_of(frame, shown.eyes, skin, look(0.0), pip.pose.lids);
        }
    }
    let cheek = Color {
        a: 0.85,
        ..shown.wear.cheek
    };
    ellipse(frame, (shown.cheeks.0, 82.0), (7.0, 4.2), cheek);
    ellipse(frame, (shown.cheeks.1, 82.0), (7.0, 4.2), cheek);
    mouth(frame, shown, px);
}

fn mouth(frame: &mut Frame, shown: &Shown, px: f32) {
    let (ink, cheek) = (shown.wear.ink, shown.wear.cheek);
    if shown.pip.pose.yawn > 0.2 {
        yawn(frame, shown.pip.pose.yawn, shown.wear);
        return;
    }
    match shown.stance {
        Stance::Sleep => ellipse(frame, (64.0, 89.0), (3.2, 3.6), ink),
        Stance::Worried => line(frame, "M55 90Q59.5 85 64 89Q68.5 93 73 88", 2.8, ink, px),
        Stance::Cheer => {
            fill_path(frame, "M54 83Q64 85 74 83Q73 97 64 97Q55 97 54 83Z", ink);
            ellipse(frame, (64.0, 93.0), (6.0, 3.0), cheek);
        }
        Stance::Work => {
            line(frame, "M59 87Q64 89.5 69 87", 2.8, ink, px);
            ellipse(frame, (67.0, 90.5), (3.0, 2.8), cheek);
        }
        Stance::Sit if shown.pip.pose.wave > 0.5 || shown.mouth == Mouth::Pant => {
            fill_path(
                frame,
                "M56 84Q64 86 72 84Q70 93.5 64 93.5Q58 93.5 56 84Z",
                ink,
            );
            ellipse(frame, (64.0, 91.0), (4.0, 2.0), cheek);
        }
        Stance::Sit => line(frame, "M57 85.5Q64 92.5 71 85.5", 2.8, ink, px),
    }
}

/// The toes of a sitting person's shoes.
pub(super) fn shoes(frame: &mut Frame, colour: Color) {
    for x in [52.0, 76.0] {
        ellipse(frame, (x, 119.5), (11.0, 6.0), colour);
        ellipse(frame, (x - 3.0, 117.5), (4.0, 2.0), white(0.35));
    }
}

pub(super) fn body_shape(frame: &mut Frame, colour: Color) {
    fill_path(frame, BODY, colour);
}

fn arm(frame: &mut Frame, d: &str, kit: Kit, hand: (f32, f32), px: f32) {
    let (sleeve, skin) = (kit.sleeve, kit.skin);
    if let Some(rim) = kit.rim {
        line(frame, d, 14.0, rim, px);
    }
    line(frame, d, 11.0, sleeve, px);
    ellipse(frame, hand, (7.2, 6.8), skin);
}

fn arms(frame: &mut Frame, person: &Person, shown: &Shown, px: f32) {
    let (kit, pose) = (shown.kit, shown.pip.pose);
    match shown.stance {
        Stance::Worried => {
            arm(frame, "M49 104Q40 114 56 110", kit, (58.0, 106.0), px);
            arm(frame, "M79 104Q88 114 72 110", kit, (70.0, 106.0), px);
        }
        Stance::Cheer => {
            arm(frame, "M49 106Q24 108 17 84", kit, (16.0, 76.0), px);
            arm(frame, "M79 106Q104 108 111 84", kit, (112.0, 76.0), px);
        }
        _ => {
            let up = pose.paws.0;
            let d = format!("M50 102Q40 {} 37 {}", 104.0 - up, 109.0 - up);
            arm(frame, &d, kit, (36.0, 111.0 - up), px);
            if pose.wave > 0.0 {
                wave(frame, shown, px);
            } else if person.holds {
                arm(frame, "M78 101Q86 101 87 106", kit, (88.0, 107.0), px);
            } else {
                let up = pose.paws.1;
                let d = format!("M78 102Q88 {} 91 {}", 104.0 - up, 109.0 - up);
                arm(frame, &d, kit, (92.0, 111.0 - up), px);
            }
        }
    }
}

/// The right arm on its way up and swinging.
fn wave(frame: &mut Frame, shown: &Shown, px: f32) {
    let pose = shown.pip.pose;
    let (up, swing) = (pose.wave, pose.tail * 18.0);
    let hand = (92.0 + 20.0 * up + swing * up, 111.0 - 29.0 * up);
    let d = format!(
        "M78 103Q{} {} {} {}",
        88.0 + 14.0 * up,
        104.0 + 4.0 * up,
        hand.0 - up,
        hand.1 + 5.0 * up
    );
    arm(frame, &d, shown.kit, hand, px);
    if up > 0.6 {
        line(
            frame,
            "M121 68Q126 74 125 82M112 64Q116 65 119 68",
            3.0,
            shown.kit.pop,
            px,
        );
    }
}

/// The back of a laptop, with a hand on each side.
fn laptop(frame: &mut Frame, kit: Kit, px: f32) {
    line(
        frame,
        "M48 103Q34 108 33 115M80 103Q94 108 95 115",
        12.0,
        kit.sleeve,
        px,
    );
    fill_path(
        frame,
        "M38 101Q38 98 41 98H87Q90 98 90 101L93 119H35Z",
        hex(0xc3cad6),
    );
    fill_path(
        frame,
        "M29 118H99Q99 124 93 124H35Q29 124 29 118Z",
        hex(0x8a93a6),
    );
    ellipse(frame, (64.0, 108.5), (4.5, 4.5), kit.sleeve);
    ellipse(frame, (32.0, 116.0), (8.0, 7.0), kit.skin);
    ellipse(frame, (96.0, 116.0), (8.0, 7.0), kit.skin);
}

/// The drop beside a worried head.
fn sweat(frame: &mut Frame) {
    fill_path(
        frame,
        "M17 42Q26 55 24 59Q22 64 17 64Q12 64 10 59Q9 55 17 42Z",
        hex(0x74b6ff),
    );
    ellipse(frame, (14.0, 57.0), (2.0, 3.0), white(0.8));
}

/// The two letters over a sleeper.
pub(super) fn snores(frame: &mut Frame, px: f32) {
    let grey = hex(0x8a93a6);
    line(frame, "M104 40H113L104 49H113", 3.0, grey, px);
    line(frame, "M113 22H126L113 33H126", 3.6, grey, px);
}

/// A rectangle with rounded corners, in art units.
pub(super) fn block(
    frame: &mut Frame,
    (x, y): (f32, f32),
    (width, height): (f32, f32),
    radius: f32,
    colour: Color,
) {
    let path = Path::rounded_rectangle(Point::new(x, y), Size::new(width, height), radius.into());
    frame.fill(&path, colour);
}
