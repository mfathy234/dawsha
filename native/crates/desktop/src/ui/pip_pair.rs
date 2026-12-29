//! Two companions side by side, and what flies between them while they play a scene.

use super::pip::{draw_pip, ellipse, turned, white, Pip};
use super::pip_mien::flower;
use super::pip_wear::{colors, hex, Colors};
use super::svg_path::svg_path;
use crate::duo::{Dust, Effect, Scene, APART, HEADROOM, WIDE};
use iced::widget::canvas::{Frame, LineCap, LineJoin, Stroke};
use iced::{Color, Rectangle, Size, Vector};
use std::f32::consts::TAU;

const ART: f32 = 128.0;
/// How wide two are for one of the size 1.
pub const PAIR: f32 = (APART + ART) / ART;
/// What the scenes need beside them, in art units.
const BESIDE: f32 = 24.0;
const HEART: Color = hex(0xff8fab);
const GOLD: Color = hex(0xffc945);
const BALL: Color = hex(0xff6f61);
const VEIN: Color = hex(0xff6b6b);
/// Seen on a dark window and on a light one.
const BREATH: Color = hex(0x9aa3b2);
const DUST: [Color; 4] = [hex(0xa99f92), hex(0xe2d9cb), hex(0xefe8dd), hex(0xbdb2a3)];

/// The room a pair of `size` draws in, from its top left corner: hearts and jumps go over their heads.
pub fn reach(size: f32) -> Rectangle {
    let unit = size / ART;
    Rectangle {
        x: -BESIDE * unit,
        y: -HEADROOM * unit,
        width: size * PAIR + 2.0 * BESIDE * unit,
        height: size + (HEADROOM + 8.0) * unit,
    }
}

/// Draws the two, each `size` pixels square, and the scene they are in the middle of.
pub fn draw(frame: &mut Frame, [left, right]: [Pip; 2], scene: Option<&Scene>, size: f32) {
    let unit = size / ART;
    let shift = |at: usize| match (scene, at) {
        (None, _) => 0.0,
        (Some(scene), 0) => scene.left.shift,
        (Some(scene), _) => scene.right.shift,
    };
    if !scene.is_some_and(Scene::hidden) {
        for (at, (pip, home)) in [(left, 0.0), (right, APART)].into_iter().enumerate() {
            frame.with_save(|f| {
                f.translate(Vector::new((home + shift(at)) * unit, 0.0));
                draw_pip(f, pip, Size::new(size, size));
            });
        }
    }
    let Some(scene) = scene else {
        return;
    };
    frame.with_save(|f| {
        f.scale(unit);
        if let Some(dust) = scene.dust {
            scuffle(f, dust, [colors(left.coat), colors(right.coat)], unit);
        }
        for &one in &scene.effects {
            effect(f, one, unit);
        }
    });
}

fn line(frame: &mut Frame, d: &str, color: Color, width: f32, px: f32) {
    let stroke = Stroke::default()
        .with_color(color)
        .with_width((width * px).max(0.8))
        .with_line_cap(LineCap::Round)
        .with_line_join(LineJoin::Round);
    frame.stroke(&svg_path(d), stroke);
}

/// Draws about `at`, turned and sized.
fn about(frame: &mut Frame, at: (f32, f32), turn: f32, size: f32, draw: impl FnOnce(&mut Frame)) {
    frame.with_save(|f| {
        f.translate(Vector::new(at.0, at.1));
        f.rotate(turn);
        f.scale(size);
        draw(f);
    });
}

fn faded(color: Color, alpha: f32) -> Color {
    Color { a: alpha, ..color }
}

fn star(frame: &mut Frame, at: (f32, f32), radius: f32, turn: f32) {
    about(frame, at, turn, radius / 13.0, |f| {
        let star = "M0 -13L4 -4L13 -4L6 2L9 12L0 6L-9 12L-6 2L-13 -4L-4 -4Z";
        f.fill(&svg_path(star), GOLD);
    });
}

fn effect(frame: &mut Frame, effect: Effect, px: f32) {
    match effect {
        Effect::Heart { at, age, drift } => heart(frame, at, age / 1.6, drift),
        Effect::Flower { at } => flower(frame, at, 1.3),
        Effect::Ball { at, turn, shown } => ball(frame, at, turn, shown, px),
        Effect::Puff { at, age, way } => puff(frame, at, age / 0.9, way),
        Effect::Vein { at, age } => about(frame, at, 0.0, 1.0 + 0.12 * (age * 14.0).sin(), |f| {
            let vein = "M-8 -3Q-3 -3 -3 -8M8 -3Q3 -3 3 -8M-8 3Q-3 3 -3 8M8 3Q3 3 3 8";
            line(f, vein, VEIN, 3.0, px);
        }),
        Effect::Spark { at, age } => {
            let at = (at.0 - 14.0, at.1 + (age * 40.0).sin() * 3.0);
            about(frame, at, 0.0, 1.0, |f| {
                line(f, "M0 0l7 -7l5 11l6 -12l5 9l5 -4", GOLD, 3.0, px);
            });
        }
        Effect::Stars { at, turn } => {
            for one in 0..3 {
                let angle = turn + one as f32 / 3.0 * TAU;
                let place = (at.0 + 34.0 * angle.cos(), at.1 + 7.0 * angle.sin());
                star(frame, place, 5.0 + 1.5 * angle.sin(), angle);
            }
        }
        Effect::Pop { at, age } => {
            let gone = (age / 0.55).clamp(0.0, 1.0);
            for ray in 0..7 {
                turned(frame, at, ray as f32 / 7.0 * TAU, |f| {
                    let from = at.0 + 8.0 + 18.0 * gone;
                    let ray = format!("M{from} {}h6", at.1);
                    line(f, &ray, faded(GOLD, 1.0 - gone), 3.0, px);
                });
            }
        }
    }
}

/// `gone` is how much of its life is over.
fn heart(frame: &mut Frame, at: (f32, f32), gone: f32, drift: f32) {
    if !(0.0..1.0).contains(&gone) {
        return;
    }
    let left = 1.0 - gone;
    let place = (at.0 + drift * gone, at.1 - 40.0 * (1.0 - left * left));
    let shown = (gone * 7.0).min(1.0) * left.powf(0.7);
    about(frame, place, 0.0, 1.1 * (0.4 + gone * 2.0).min(1.0), |f| {
        let heart = "M0 8C-16 -2 -7 -11 0 -5C7 -11 16 -2 0 8Z";
        f.fill(&svg_path(heart), faded(HEART, shown));
    });
}

fn ball(frame: &mut Frame, at: (f32, f32), turn: f32, shown: f32, px: f32) {
    about(frame, at, turn, 1.0, |f| {
        ellipse(f, (0.0, 0.0), (12.0, 12.0), faded(BALL, shown));
        line(f, "M-10 -6Q0 2 10 -6", white(0.9 * shown), 3.0, px);
        ellipse(f, (-3.5, 5.0), (2.6, 2.6), white(0.6 * shown));
    });
}

fn puff(frame: &mut Frame, at: (f32, f32), gone: f32, way: f32) {
    if !(0.0..1.0).contains(&gone) {
        return;
    }
    for (out, radius) in [(0.0, 5.0), (8.0, 4.0), (14.0, 2.6)] {
        let place = (at.0 + way * (out + 22.0 * gone), at.1 - out * 0.3);
        let radius = radius * (1.0 + gone * 0.5);
        let color = faded(BREATH, (1.0 - gone) * 0.8);
        ellipse(frame, place, (radius, radius), color);
    }
}

/// A number from 0 to 1 that looks like chance and is the same for the same place and moment.
fn chance(at: usize, step: f32) -> f32 {
    ((at as f32 * 91.7 + step * 37.3).sin() * 43_758.0).rem_euclid(1.0)
}

/// The cloud, with a paw of either coat and a star sticking out now and then.
fn scuffle(frame: &mut Frame, dust: Dust, coats: [Colors; 2], px: f32) {
    const PUFFS: [(f32, f32, f32); 9] = [
        (0.0, 0.0, 40.0),
        (-38.0, 6.0, 27.0),
        (38.0, 8.0, 28.0),
        (-22.0, -26.0, 26.0),
        (24.0, -26.0, 25.0),
        (-20.0, 27.0, 24.0),
        (22.0, 28.0, 25.0),
        (-52.0, -10.0, 17.0),
        (53.0, -10.0, 17.0),
    ];
    let (time, size) = match dust {
        Dust::Rolls(time) => {
            let grown = time * 1.6;
            (time, 1.0 - (-7.0 * grown).exp() * (9.0 * grown).cos())
        }
        Dust::Clears(gone) => (0.0, (1.0 - gone).max(0.01)),
    };
    about(frame, (WIDE / 2.0, 76.0), 0.0, size, |f| {
        if matches!(dust, Dust::Rolls(_)) {
            sticking_out(f, (time * 9.0).floor(), coats);
        }
        let round = |at: usize, radius: f32| radius + (time * 13.0 + at as f32 * 2.0).sin() * 3.0;
        for (at, (x, y, radius)) in PUFFS.into_iter().enumerate() {
            let radius = round(at, radius) + 1.6;
            ellipse(f, (x * 1.02, y + 3.0), (radius, radius), DUST[0]);
        }
        for (at, (x, y, radius)) in PUFFS.into_iter().enumerate() {
            let radius = round(at, radius);
            let color = DUST[if at % 3 == 0 { 1 } else { 2 }];
            ellipse(f, (x, y), (radius, radius), color);
        }
        let swirl = "M-22 -8q10 -12 20 0t18 0M-14 14q8 10 18 0t14 2";
        line(f, swirl, DUST[3], 3.0, px * size);
    });
}

fn sticking_out(frame: &mut Frame, step: f32, coats: [Colors; 2]) {
    for paw in 0..4 {
        let angle = chance(paw, step) * TAU;
        let wear = coats[paw % 2];
        let place = (62.0 * angle.cos(), 40.0 * angle.sin());
        about(frame, place, angle + TAU / 4.0, 1.0, |f| {
            ellipse(f, (0.0, 0.0), (10.0, 14.0), wear.accent);
            ellipse(f, (0.0, 2.0), (7.0, 10.0), wear.body);
        });
    }
    for one in 0..3 {
        let place = (
            (chance(one + 9, step) - 0.5) * 170.0,
            (chance(one + 19, step) - 0.5) * 120.0 - 8.0,
        );
        star(
            frame,
            place,
            8.0 + chance(one, step) * 4.0,
            chance(one, step) * 3.0,
        );
    }
}
