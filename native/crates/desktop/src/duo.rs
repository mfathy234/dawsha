//! What two companions do together: the scenes of the three ways they get on, as poses and effects for a moment in
//! seconds. Places are in art units, 128 to a companion. Pure, so it is tested without a window.

use crate::companion_prefs::Bond;
use crate::gesture::{Gaze, Lips, Mien, Pose};
use std::f32::consts::{PI, TAU};
use std::time::{Duration, Instant};

/// Where the second of the two sits, right of the first.
pub const APART: f32 = 132.0;
/// How wide the two are.
pub const WIDE: f32 = 260.0;
/// What hearts and jumps need over their heads.
pub const HEADROOM: f32 = 44.0;
/// The middle between them, where the ball lies and the dust rises.
const MIDDLE: f32 = WIDE / 2.0;

/// Something that flies, rolls or shines beside them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Effect {
    /// A heart that began `age` seconds ago and drifts sideways.
    Heart {
        at: (f32, f32),
        age: f32,
        drift: f32,
    },
    Flower {
        at: (f32, f32),
    },
    Ball {
        at: (f32, f32),
        turn: f32,
        shown: f32,
    },
    /// An angry breath that goes `way`, left or right.
    Puff {
        at: (f32, f32),
        age: f32,
        way: f32,
    },
    /// The mark of anger.
    Vein {
        at: (f32, f32),
        age: f32,
    },
    Spark {
        at: (f32, f32),
        age: f32,
    },
    Stars {
        at: (f32, f32),
        turn: f32,
    },
    /// Two paws that meet.
    Pop {
        at: (f32, f32),
        age: f32,
    },
}

/// One of the two: how far from its place, and its pose.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Figure {
    pub shift: f32,
    pub pose: Pose,
}

/// The cloud they scuffle in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Dust {
    /// For so many seconds now.
    Rolls(f32),
    /// Blowing away, from 0 to 1.
    Clears(f32),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Scene {
    pub left: Figure,
    pub right: Figure,
    pub effects: Vec<Effect>,
    pub dust: Option<Dust>,
}

impl Scene {
    /// Whether the cloud hides them.
    pub fn hidden(&self) -> bool {
        matches!(self.dust, Some(Dust::Rolls(_)))
    }

    /// The same scene with the parts of the two exchanged.
    #[must_use]
    pub fn mirrored(self) -> Self {
        Self {
            left: flipped(self.right),
            right: flipped(self.left),
            effects: self.effects.into_iter().map(across).collect(),
            dust: self.dust,
        }
    }
}

fn flipped(figure: Figure) -> Figure {
    let pose = figure.pose;
    Figure {
        shift: -figure.shift,
        pose: Pose {
            look: (-pose.look.0, pose.look.1),
            nod: (-pose.nod.0, pose.nod.1),
            lean: -pose.lean,
            paws: (pose.paws.1, pose.paws.0),
            ..pose
        },
    }
}

fn across(effect: Effect) -> Effect {
    let over = |(x, y): (f32, f32)| (WIDE - x, y);
    match effect {
        Effect::Heart { at, age, drift } => Effect::Heart {
            at: over(at),
            age,
            drift: -drift,
        },
        Effect::Flower { at } => Effect::Flower { at: over(at) },
        Effect::Ball { at, turn, shown } => Effect::Ball {
            at: over(at),
            turn: -turn,
            shown,
        },
        Effect::Puff { at, age, way } => Effect::Puff {
            at: over(at),
            age,
            way: -way,
        },
        Effect::Vein { at, age } => Effect::Vein { at: over(at), age },
        Effect::Spark { at, age } => Effect::Spark { at: over(at), age },
        Effect::Stars { at, turn } => Effect::Stars { at: over(at), turn },
        Effect::Pop { at, age } => Effect::Pop { at: over(at), age },
    }
}

pub fn length(bond: Bond) -> Duration {
    Duration::from_millis(match bond {
        Bond::Love => 10_000,
        Bond::Bicker => 12_000,
        Bond::Fight => 10_600,
    })
}

/// The scene `t` seconds after it began.
pub fn scene(bond: Bond, t: f32) -> Scene {
    match bond {
        Bond::Love => love(t),
        Bond::Bicker => bicker(t),
        Bond::Fight => fight(t),
    }
}

/// From 0 to 1 between `from` and `to`, smoothly.
fn part(t: f32, from: f32, to: f32) -> f32 {
    let share = ((t - from) / (to - from)).clamp(0.0, 1.0);
    share * share * (3.0 - 2.0 * share)
}

/// 1 between `from` and `to`, with `ease` seconds on the way in and out.
fn during(t: f32, from: f32, to: f32, ease: f32) -> f32 {
    part(t, from, from + ease).min(1.0 - part(t, to - ease, to))
}

fn sprung(t: f32) -> f32 {
    if t <= 0.0 {
        0.0
    } else {
        1.0 - (-7.0 * t).exp() * (9.0 * t).cos()
    }
}

/// They scoot closer, put their heads together, and one gives the other a flower.
fn love(t: f32) -> Scene {
    let near = part(t, 1.0, 1.9) * (1.0 - part(t, 8.0, 8.9));
    let nuzzle = during(t, 2.1, 4.7, 0.5);
    let give = part(t, 5.0, 5.9);
    let worn = if (5.9..9.0).contains(&t) {
        sprung(t - 5.9) * (1.0 - part(t, 8.6, 9.0))
    } else {
        0.0
    };
    let shy = during(t, 6.0, 8.0, 0.4);
    let steps = (during(t, 1.0, 1.9, 0.1) + during(t, 8.0, 8.9, 0.1)) * (t * 14.0).sin().abs();
    let gives = give > 0.0 && give < 1.0;
    let fast = if nuzzle > 0.2 { 8.0 } else { 3.0 };
    let one = |way: f32, melts: bool| Figure {
        shift: way * 11.0 * near,
        pose: Pose {
            lift: steps * 7.0,
            lean: way * 0.15 * nuzzle,
            nod: (way * 4.0 * nuzzle, 0.0),
            look: (way * 4.0 * (1.0 - nuzzle), 0.0),
            tail: (t * fast + if way < 0.0 { 1.0 } else { 0.0 }).sin() * 0.12,
            mien: Some(Mien {
                gaze: if nuzzle > 0.5 || melts {
                    Gaze::Happy
                } else {
                    Gaze::Open
                },
                blush: nuzzle.max(shy),
                ..Mien::default()
            }),
            ..Pose::default()
        },
    };
    let mut left = one(1.0, shy > 0.6);
    let mut right = one(-1.0, shy > 0.3);
    if gives {
        left.pose.paws.1 = 34.0 * (give * PI).sin();
    }
    right.pose.lift += shy * (t * 9.0).sin().abs() * 5.0;
    if let Some(mien) = &mut right.pose.mien {
        mien.flower = worn;
    }
    let mut effects = Vec::new();
    if gives {
        let y = 92.0 - 46.0 * give - 26.0 * (give * PI).sin();
        effects.push(Effect::Flower {
            at: (100.0 + 104.0 * give, y),
        });
    }
    const HEARTS: [(f32, f32, f32); 7] = [
        (2.6, 120.0, -10.0),
        (3.1, 138.0, 12.0),
        (3.7, 126.0, -4.0),
        (4.3, 134.0, 8.0),
        (6.4, 186.0, -8.0),
        (6.9, 198.0, 10.0),
        (7.4, 190.0, 0.0),
    ];
    effects.extend(HEARTS.map(|(from, x, drift)| Effect::Heart {
        at: (x, 14.0),
        age: t - from,
        drift,
    }));
    Scene {
        left,
        right,
        effects,
        dust: None,
    }
}

/// Which way the ball is pulled: -1 to the left one, 1 to the right one.
fn tug(t: f32) -> f32 {
    if t < 1.2 {
        0.0
    } else if t < 2.2 {
        -part(t, 1.2, 1.7)
    } else if t < 3.2 {
        -1.0 + 2.0 * part(t, 2.2, 2.6)
    } else if t < 4.2 {
        1.0 - 2.0 * part(t, 3.2, 3.6)
    } else {
        -1.0 + 2.0 * part(t, 4.2, 4.5)
    }
}

/// A tug of war over the ball. It rolls away, they turn away, one peeks, and they make up.
fn bicker(t: f32) -> Scene {
    let pull = tug(t);
    let lost = part(t, 4.6, 5.5);
    let mad = during(t, 1.6, 5.0, 0.2) > 0.5;
    let huff = during(t, 5.7, 9.0, 0.4);
    let peek = during(t, 7.6, 8.3, 0.2);
    let sorry = during(t, 9.2, 11.0, 0.3);
    let tugging = t < 4.6;
    let shiver = if t > 1.2 && tugging {
        (t * 26.0).sin() * 1.5
    } else {
        0.0
    };
    // `way` points at the other one.
    let one = |way: f32, wins: bool, peeks: bool| {
        let away = huff > 0.4;
        let pulls = match (t > 1.2 && tugging, wins) {
            (false, _) => 0.0,
            (true, true) => -0.1,
            (true, false) => 0.12,
        };
        let gaze = if away {
            Gaze::Open
        } else if sorry > 0.4 {
            Gaze::Happy
        } else if mad && !wins {
            Gaze::Cross
        } else if lost > 0.0 && lost < 1.0 {
            Gaze::Wide
        } else {
            Gaze::Open
        };
        let lips = if away {
            Lips::Flat
        } else if mad && tugging {
            if wins {
                Lips::Smile
            } else {
                Lips::Shout
            }
        } else if lost > 0.0 && t < 5.8 {
            Lips::Frown
        } else {
            Lips::Smile
        };
        let paw = if t > 1.0 && tugging {
            14.0 + way * shiver * 2.0
        } else {
            12.0 * sorry
        };
        let side = if !away {
            4.0
        } else if peeks {
            4.0 * peek - 4.5 * (1.0 - peek)
        } else {
            -4.5
        };
        Figure {
            shift: way * (12.0 * sorry - 10.0 * huff) + if tugging { -5.0 * pull } else { 0.0 },
            pose: Pose {
                lean: way * (0.08 * sorry - 0.10 * huff + pulls),
                nod: (-way * 5.0 * huff, 0.0),
                look: (way * side, if !away && tugging { 2.0 } else { 0.0 }),
                lids: if away && !(peeks && peek > 0.5) {
                    0.45
                } else {
                    0.0
                },
                paws: if way > 0.0 { (0.0, paw) } else { (paw, 0.0) },
                tail: if mad {
                    (t * 12.0 + way).sin() * 0.2
                } else {
                    0.04
                },
                mien: Some(Mien {
                    gaze,
                    lips,
                    blush: sorry,
                    ..Mien::default()
                }),
                ..Pose::default()
            },
        }
    };
    Scene {
        left: one(1.0, pull < 0.0, true),
        right: one(-1.0, pull >= 0.0, false),
        effects: quarrel(t, pull, lost, huff, mad),
        dust: None,
    }
}

fn quarrel(t: f32, pull: f32, lost: f32, huff: f32, mad: bool) -> Vec<Effect> {
    const FLOOR: f32 = 110.0;
    let mut effects = Vec::new();
    let ball = |at, turn, shown| Effect::Ball { at, turn, shown };
    if t < 4.6 {
        effects.push(ball((MIDDLE + 22.0 * pull, FLOOR), pull * 2.0, 1.0));
    } else if lost < 1.0 {
        // It bounces off to the right and fades before the edge.
        let y = FLOOR - 70.0 * (lost * TAU).sin().abs() * (1.0 - lost);
        let shown = 1.0 - part(lost, 0.6, 1.0);
        effects.push(ball((152.0 + 100.0 * lost, y), lost * 9.0, shown));
    } else if t > 10.4 {
        effects.push(ball((MIDDLE, FLOOR), 0.0, part(t, 10.4, 10.9)));
    }
    if huff > 0.5 {
        let puffs = [(6.0, 14.0, -1.0), (6.6, 246.0, 1.0), (7.1, 14.0, -1.0)];
        effects.extend(puffs.map(|(from, x, way)| Effect::Puff {
            at: (x, 72.0),
            age: t - from,
            way,
        }));
    }
    if mad && t < 4.6 {
        let x = if pull < 0.0 { 232.0 } else { 100.0 };
        effects.push(Effect::Vein {
            at: (x, 14.0),
            age: t,
        });
    }
    effects
}

/// A stare, a dust cloud, two dizzy heads. Nobody is hurt and they bump paws after.
fn fight(t: f32) -> Scene {
    let glare = during(t, 0.2, 1.5, 0.3);
    let crouch = during(t, 1.4, 1.9, 0.15);
    let jump = part(t, 1.85, 2.1);
    let out = if t > 4.9 {
        sprung((t - 4.9) * 0.8)
    } else {
        0.0
    };
    let arc = if (4.9..5.35).contains(&t) {
        ((t - 4.9) / 0.45 * PI).sin() * 34.0
    } else {
        0.0
    };
    let landing = if (5.35..5.6).contains(&t) {
        ((t - 5.35) / 0.25 * PI).sin()
    } else {
        0.0
    };
    let dizzy = t > 5.2 && t < 7.2;
    let bump = during(t, 8.0, 9.6, 0.3);
    let shake = during(t, 7.2, 7.8, 0.1);
    let together = if t < 4.9 { jump } else { 1.0 - out };
    let angry = t > 0.3 && t < 2.1;
    let one = |way: f32| {
        let gaze = if dizzy {
            Gaze::Dizzy
        } else if shake > 0.3 {
            Gaze::Shut
        } else if angry {
            Gaze::Cross
        } else if bump > 0.4 {
            Gaze::Happy
        } else {
            Gaze::Open
        };
        let lips = if dizzy {
            Lips::Wavy
        } else if angry {
            Lips::Shout
        } else {
            Lips::Smile
        };
        let low = 1.0 - 0.16 * crouch - 0.12 * landing;
        let sway = if dizzy {
            (t * 5.0 + way).sin() * 0.09
        } else {
            0.0
        };
        let paw = 26.0 * bump;
        Figure {
            shift: way
                * (50.0 * together + 8.0 * glare * (1.0 - jump) - 10.0 * crouch + 9.0 * bump)
                + shake * (t * 45.0).sin() * 3.0,
            pose: Pose {
                lift: (jump * PI).sin().max(0.0) * 26.0 + arc,
                squash: (2.0 - low, low),
                lean: way * (0.13 * glare - 0.16 * crouch + 0.05 * bump) + sway,
                look: (way * 4.0 * (1.0 - shake), 0.0),
                tail: (t * if t < 2.0 { 14.0 } else { 3.0 }).sin() * 0.16,
                paws: if way > 0.0 { (0.0, paw) } else { (paw, 0.0) },
                mien: Some(Mien {
                    gaze,
                    lips,
                    spin: t * 5.0,
                    ..Mien::default()
                }),
                ..Pose::default()
            },
        }
    };
    let (left, right) = (one(1.0), one(-1.0));
    let mut effects = Vec::new();
    if glare > 0.4 && t < 1.6 {
        effects.push(Effect::Spark {
            at: (MIDDLE, 62.0),
            age: t,
        });
    }
    if dizzy {
        effects.push(Effect::Stars {
            at: (64.0 + left.shift, 14.0),
            turn: t * 4.0,
        });
        effects.push(Effect::Stars {
            at: (64.0 + APART + right.shift, 14.0),
            turn: t * 4.0 + 4.0,
        });
    }
    if (8.25..8.8).contains(&t) {
        effects.push(Effect::Pop {
            at: (MIDDLE, 92.0),
            age: t - 8.25,
        });
    }
    let dust = if t > 2.05 && t < 4.9 {
        Some(Dust::Rolls(t - 2.05))
    } else if (4.9..5.3).contains(&t) {
        Some(Dust::Clears((t - 4.9) / 0.4))
    } else {
        None
    };
    Scene {
        left,
        right,
        effects,
        dust,
    }
}

/// The seconds before the first scene, and between two: at least, and up to this much more.
const FIRST: u64 = 15;
const GAP: (u64, u64) = (80, 70);

/// Which scene is on, and when the next one is due.
#[derive(Debug, Clone, Copy, Default)]
pub struct Stage {
    since: Option<Instant>,
    next: Option<Instant>,
}

impl Stage {
    pub fn start(&mut self, now: Instant) {
        self.since = Some(now);
    }

    /// When the running scene began.
    pub fn since(&self) -> Option<Instant> {
        self.since
    }

    /// Ends the scene that is over and begins the one that is due. Without `bond`, because there is no second
    /// companion or the two may not play now, the running one stops at once. Says whether one is on.
    pub fn tick(&mut self, bond: Option<Bond>, busy: bool, roll: u64, now: Instant) -> bool {
        let Some(bond) = bond else {
            *self = Self::default();
            return false;
        };
        let wait = |seconds: u64| now + Duration::from_secs(seconds * if busy { 2 } else { 1 });
        if let Some(since) = self.since {
            if now.saturating_duration_since(since) < length(bond) {
                return true;
            }
            self.since = None;
            self.next = Some(wait(GAP.0 + roll % GAP.1));
        }
        let due = *self.next.get_or_insert_with(|| wait(FIRST));
        if now >= due {
            self.start(now);
        }
        self.since.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scene starts and ends with both in their places, so nothing jumps when it begins, ends or is played again,
    /// and nobody leaves the picture on the way.
    #[test]
    fn a_scene_starts_and_ends_in_place_and_stays_in_the_picture() {
        for &bond in Bond::ALL {
            let end = length(bond).as_secs_f32();
            for at in [0.0, end] {
                let scene = scene(bond, at);
                for figure in [scene.left, scene.right] {
                    assert!(figure.shift.abs() < 0.6, "{bond:?} at {at}: {figure:?}");
                    assert!(figure.pose.lift.abs() < 0.6, "{bond:?} at {at}");
                    assert!(figure.pose.lean.abs() < 0.02, "{bond:?} at {at}");
                }
                assert!(scene.dust.is_none());
            }
            for step in 0..=(end * 20.0) as u32 {
                let t = step as f32 / 20.0;
                let scene = scene(bond, t);
                for figure in [scene.left, scene.right] {
                    assert!(figure.shift.abs() <= 64.0, "{bond:?} at {t}");
                    assert!(figure.pose.lift <= HEADROOM, "{bond:?} at {t}");
                }
                let back = scene.clone().mirrored().mirrored();
                assert_eq!((back.left, back.right), (scene.left, scene.right));
            }
        }
    }

    #[test]
    fn a_scene_comes_now_and_then_and_stops_at_once() {
        let begin = Instant::now();
        let at = |seconds: u64| begin + Duration::from_secs(seconds);
        let mut stage = Stage::default();
        let love = Some(Bond::Love);
        assert!(!stage.tick(love, false, 0, begin));
        assert!(stage.tick(love, false, 0, at(FIRST)));
        assert!(stage.tick(love, false, 0, at(FIRST + 5)));
        assert!(!stage.tick(love, false, 0, at(FIRST + 10)));
        assert!(!stage.tick(love, false, 0, at(FIRST + 60)));
        assert!(stage.tick(love, false, 0, at(FIRST + 10 + GAP.0)));
        assert!(!stage.tick(None, false, 0, at(FIRST + 11 + GAP.0)));
        assert!(stage.since().is_none());
    }
}
