//! What Mar3y does with what he is given: a belly rub, the remote, a cup, a box and a ful sandwich. Each is drawn
//! from how far it is, 0 to 1.

use super::pip::{ellipse, fill_path, Eyes, Pip};
use super::pip_mar3y::{dot, placed, At, Brush, Face, Snout};
use super::pip_wear::hex;
use crate::gesture::Gesture;
use iced::widget::canvas::Frame;
use iced::Color;
use std::f32::consts::TAU;

const CARD: Color = hex(0xc99a63);
const FLAP: Color = hex(0xddb27c);
const INSIDE: Color = hex(0x8e6840);
const TAPE: Color = hex(0xe9cfa6);
const WOOD: Color = hex(0xa98a66);
const CUP: Color = hex(0xf0705f);
const CUP_DARK: Color = hex(0xd9574c);
const COFFEE: Color = hex(0x7a4a34);
const PLASTIC: Color = hex(0x39404e);
const SIGNAL: Color = hex(0x7cc4ff);
const CRUST: Color = hex(0xd9a35c);
const CRUST_DARK: Color = hex(0xb67b3b);
const FUL: Color = hex(0x7b4a2d);
const FUL_LIGHT: Color = hex(0x9c653f);
const HERB: Color = hex(0x6fa84f);
const TOMATO: Color = hex(0xe5584a);

/// 0 before `from`, 1 after `to`, eased between.
fn part(t: f32, from: f32, to: f32) -> f32 {
    let t = ((t - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: f32, b: f32, share: f32) -> f32 {
    a + (b - a) * share
}

fn face(eyes: Eyes, lids: f32, look: (f32, f32), mouth: Snout) -> Face {
    Face {
        eyes,
        lids,
        look,
        mouth,
        full: 0.0,
        whiskers: true,
    }
}

pub(super) fn draw(f: &mut Frame, brush: Brush, pip: Pip, treat: Gesture, t: f32) {
    match treat {
        Gesture::Belly => belly(f, brush, pip, t),
        Gesture::Cup => cup(f, brush, pip, t),
        Gesture::Boxed => boxed(f, brush, pip, t),
        Gesture::Ful => ful(f, brush, pip, t),
        _ => remote(f, brush, pip, t),
    }
}

/// On his back, rocking, with all four paws in the air.
fn belly(f: &mut Frame, brush: Brush, pip: Pip, t: f32) {
    let rock = (t * 4.0 * TAU).sin() * part(t, 0.0, 0.15) * (1.0 - part(t, 0.85, 1.0));
    let small = Brush {
        px: brush.px * 0.9,
        ..brush
    };
    placed(f, (13.0, 11.0), 0.0, 0.9, |f| {
        small.limb(f, "M100 106Q120 108 120 94Q119 86 112 88", 11.0);
        small.shape(
            f,
            "M34 104C36 88 60 82 82 86C102 90 110 104 104 113Q96 121 64 121Q36 121 34 104Z",
        );
        let fur = Color {
            a: 0.5,
            ..small.wear.shade
        };
        fill_path(f, "M52 98Q74 88 94 100Q90 113 70 113Q54 111 52 98Z", fur);
        let (a, b) = (rock * 3.0, -rock * 3.0);
        small.limb(f, &format!("M88 92Q92 82 {} 76", 90.0 + a), 11.0);
        small.limb(f, &format!("M100 100Q110 92 {} 84", 112.0 + b), 11.0);
        small.sole(f, (90.0 + a, 71.0), 0.07 + rock * 0.12);
        small.sole(f, (114.0 + b, 78.0), 0.42 - rock * 0.12);
        small.limb(f, &format!("M60 92Q60 82 {} 77", 64.0 + b), 9.0);
        small.limb(f, &format!("M70 91Q74 84 {} 80", 78.0 + a), 9.0);
        small.paw(f, (65.0 + b, 74.0), 0.52);
        small.paw(f, (80.0 + a, 77.0), 0.7);
        let at = At {
            x: 36.0,
            y: 86.0,
            turn: -0.49 + rock * 0.06,
            size: 0.66,
        };
        let happy = face(Eyes::Closed, 1.0, (0.0, 0.0), Snout::Smug);
        small.head(f, at, happy, pip);
    });
}

/// He takes the remote and changes the channel, and does not look away from it.
fn remote(f: &mut Frame, brush: Brush, pip: Pip, t: f32) {
    let up = part(t, 0.0, 0.14) * (1.0 - part(t, 0.9, 1.0));
    brush.cushion(f);
    brush.side_tail(f, 0.0);
    brush.slouch(f);
    brush.paw(f, (98.0, 97.0), 0.42);
    let hand = (mix(55.0, 33.0, up), mix(104.0, 92.0, up));
    let bend = format!("M48 84Q{} 88 {} {}", mix(42.0, 34.0, up), hand.0, hand.1);
    brush.limb(f, &bend, 9.5);
    let press = (t * 3.0 * TAU).sin().max(0.0) * up;
    placed(f, (hand.0 - 4.0, hand.1 - 9.0 + press), -0.42, 1.0, |f| {
        fill_path(
            f,
            "M-1.5 -13H1.500Q4.5 -13 4.5 -10V8Q4.5 11 1.5 11H-1.500Q-4.5 11 -4.5 8V-10Q-4.5 -13 -1.5 -13Z",
            PLASTIC,
        );
        dot(f, (0.0, -8.5), 1.9, hex(0xff6b61));
        for x in [-1.9, 1.9] {
            for y in [-3.0, 0.8, 4.6] {
                dot(f, (x, y), 1.1, hex(0xc9d2dd));
            }
        }
    });
    brush.paw(f, hand, -0.35);
    if up > 0.9 && press > 0.15 {
        brush.line(f, "M17 66q-1 -6 4 -9", SIGNAL, 2.2);
        if press > 0.5 {
            brush.line(f, "M10 65q-1 -11 8 -15", SIGNAL, 2.2);
        }
    }
    let at = At {
        x: 66.0,
        y: 47.0,
        turn: 0.035,
        size: 0.76,
    };
    let stare = face(Eyes::Open, 0.0, (-3.6 * up, 0.0), Snout::Plain);
    brush.head(f, at, stare, pip);
}

/// Three taps to the edge of the little table, and over it goes. Then he looks at you.
fn cup(f: &mut Frame, brush: Brush, pip: Pip, t: f32) {
    fill_path(
        f,
        "M74 98H103Q105 98 105 100Q105 102 103 102H74Q72 102 72 100Q72 98 74 98Z",
        WOOD,
    );
    fill_path(f, "M87 102H91V120H87Z", WOOD);
    let pushed = 6.0 * part(t, 0.14, 0.2) + 6.0 * part(t, 0.3, 0.36) + 7.0 * part(t, 0.48, 0.55);
    let fall = ((t - 0.55) / 0.14).clamp(0.0, 1.0);
    let at = (84.0 + pushed + 10.0 * fall, 87.0 + 26.0 * fall * fall);
    brush.limb(f, "M40 113Q14 116 11 101Q10 91 18 88", 11.5);
    let shift = -22.0;
    placed(f, (shift, 0.0), 0.0, 1.0, |f| {
        brush.upright(f, (0.0, 0.0), (true, t > 0.68))
    });
    placed(f, at, 1.57 * fall, 1.0, |f| {
        brush.line(f, "M-8 -5q-8 0 -7 6q1 5 8 4", CUP_DARK, 2.6);
        fill_path(f, "M-9 -11H9L7 11Q0 13 -7 11Z", CUP);
        ellipse(f, (0.0, -11.0), (9.0, 2.6), COFFEE);
    });
    let look = if t < 0.55 {
        (3.6, 1.5)
    } else if t < 0.72 {
        (3.6, 3.0)
    } else {
        (0.0, 0.0)
    };
    if t <= 0.68 {
        // Between two taps the paw comes back a little.
        let back = 5.0
            * (part(t, 0.21, 0.25) * (1.0 - part(t, 0.27, 0.32))
                + part(t, 0.37, 0.42) * (1.0 - part(t, 0.44, 0.49)));
        let hand = (71.0 + pushed - back, 91.0);
        brush.limb(f, &format!("M58 98Q64 90 {} {}", hand.0, hand.1), 9.0);
        brush.paw(f, hand, 0.17);
    }
    let innocent = face(Eyes::Open, 0.36, look, Snout::Smug);
    let at = At {
        x: 40.0,
        y: 54.0,
        turn: -0.07,
        size: 0.78,
    };
    brush.head(f, at, innocent, pip);
}

/// If it fits, he sits: ears first, then a look to each side, then down again.
fn boxed(f: &mut Frame, brush: Brush, pip: Pip, t: f32) {
    let out = part(t, 0.16, 0.32) * (1.0 - part(t, 0.86, 0.98));
    let pop = mix(0.6, 1.0, part(t, 0.0, 0.08));
    let look = 3.8 * (part(t, 0.38, 0.44) - 2.0 * part(t, 0.54, 0.6) + part(t, 0.7, 0.76));
    let brush = Brush {
        px: brush.px * pop,
        ..brush
    };
    placed(f, (64.0, 122.0), 0.0, pop, |f| {
        f.translate(iced::Vector::new(-64.0, -122.0));
        fill_path(f, "M24 78H104V90H24Z", INSIDE);
        let at = At {
            x: 64.0 + look * 0.5,
            y: mix(86.0, 60.0, out),
            turn: 0.0,
            size: 0.8,
        };
        let mut curious = face(Eyes::Wide, 0.0, (look, 1.0), Snout::Hidden);
        // Low in the box they would stick out through its sides.
        curious.whiskers = out > 0.7;
        brush.head(f, at, curious, pip);
        fill_path(f, "M22 84H106L100 122H28Z", CARD);
        fill_path(f, "M22 84L10 74L30 72L40 84Z", FLAP);
        fill_path(f, "M106 84L118 74L98 72L88 84Z", FLAP);
        fill_path(f, "M58 84H70V97L64 94L58 97Z", TAPE);
        if out > 0.5 {
            brush.paw(f, (44.0, 85.0), 0.0);
            brush.paw(f, (84.0, 85.0), 0.0);
        }
    });
}

/// Stuffed baladi bread in both paws, gone in three bites. The cheeks stay full until the end.
fn ful(f: &mut Frame, brush: Brush, pip: Pip, t: f32) {
    const BITES: [f32; 3] = [0.2, 0.42, 0.64];
    let eaten = BITES.iter().filter(|&&at| t >= at).count();
    // The sandwich comes up to the mouth for each bite.
    let near = BITES
        .iter()
        .map(|at| (1.0 - ((t - at) / 0.07).abs()).max(0.0))
        .fold(0.0, f32::max);
    let chews = if eaten > 0 && near == 0.0 && t < 0.9 {
        (t * 14.0 * TAU).sin()
    } else {
        0.0
    };
    brush.cushion(f);
    brush.side_tail(f, (t * 3.0 * TAU).sin() * 0.05);
    brush.slouch(f);
    let mouth = if t < BITES[0] && near > 0.2 {
        Snout::Yawn(near)
    } else if eaten == 3 && t > 0.9 {
        Snout::Smug
    } else {
        Snout::Plain
    };
    let happy = eaten > 0 && near == 0.0;
    let mut chewing = face(
        if happy { Eyes::Closed } else { Eyes::Wide },
        if happy { 1.0 } else { 0.0 },
        (0.0, 3.0),
        mouth,
    );
    chewing.full = if eaten > 0 {
        (1.0 - part(t, 0.85, 0.95)) * (0.75 + 0.25 * chews)
    } else {
        0.0
    };
    let at = At {
        x: 65.0,
        y: 46.0 + chews.abs() * 0.8 + near * 1.5,
        turn: 0.03,
        size: 0.76,
    };
    brush.head(f, at, chewing, pip);
    let y = mix(93.0, 80.0, near);
    if eaten < 3 {
        placed(f, (65.0, y), 0.0, 1.0, |f| sandwich(f, brush, eaten));
    }
    let (left, right) = if eaten < 3 {
        ((48.0, y + 5.0), (82.0, y + 5.0))
    } else {
        ((57.0, 100.0), (74.0, 100.0))
    };
    brush.limb(f, &format!("M47 84Q36 96 {} {}", left.0, left.1), 9.0);
    brush.limb(f, &format!("M84 84Q96 96 {} {}", right.0, right.1), 9.0);
    brush.paw(f, left, 0.3);
    brush.paw(f, right, -0.3);
}

/// Half a round loaf, open at the top, with the beans, a little green and tomato showing. Each bite takes a
/// scoop out of the top.
fn sandwich(f: &mut Frame, brush: Brush, eaten: usize) {
    let (filling, bread) = match eaten {
        0 => (
            "M-19 -4Q-17 -11 -10 -9Q-5 -14 1 -10Q7 -14 12 -9Q18 -10 19 -4Z",
            "M-21 -5H21Q21 13 0 13Q-21 13 -21 -5Z",
        ),
        1 => (
            "M-19 -4Q-17 -11 -10 -9Q-6 -11 -4 -5Q0 1 7 0Q10 -4 13 -8Q18 -10 19 -4L6 3H-6Z",
            "M-21 -5H-5Q-2 3 6 2Q10 1 12 -5H21Q21 13 0 13Q-21 13 -21 -5Z",
        ),
        _ => (
            "M-17 0Q-15 -5 -11 -2Q-5 5 2 3Q8 5 13 -1Q17 -4 18 0L8 8H-8Z",
            "M-20 0H-12Q-6 8 2 5Q9 7 13 0H20Q17 13 0 13Q-17 13 -20 0Z",
        ),
    };
    fill_path(f, filling, FUL);
    if eaten == 0 {
        for at in [(-12.0, -7.0), (-2.0, -9.0), (9.0, -8.0)] {
            ellipse(f, at, (3.2, 2.2), FUL_LIGHT);
        }
        ellipse(f, (-7.0, -9.5), (2.6, 1.6), HERB);
        ellipse(f, (4.0, -10.0), (2.8, 1.8), TOMATO);
        ellipse(f, (14.5, -7.5), (2.4, 1.5), HERB);
    } else {
        ellipse(f, (-14.0, -3.5), (2.6, 1.6), HERB);
        ellipse(f, (15.5, -3.5), (2.4, 1.6), TOMATO);
    }
    fill_path(f, bread, CRUST);
    brush.line(f, "M-15 4Q-10 10 0 10.5", CRUST_DARK, 1.4);
    for at in [(-6.0, 5.5), (5.0, 8.0), (11.0, 4.0)] {
        ellipse(f, at, (1.7, 1.1), CRUST_DARK);
    }
}
