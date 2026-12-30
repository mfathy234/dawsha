//! Somebody who walks: where they are, the way that is left, and how fast they go along it.

use super::math::turn;

/// How long a walk should take, and the slowest and fastest somebody goes for it.
#[derive(Debug, Clone, Copy)]
pub struct Trip {
    pub time: f32,
    pub pace: (f32, f32),
}

#[derive(Debug, Clone, Default)]
pub struct Walker {
    pub x: f32,
    pub z: f32,
    pub heading: f32,
    path: Vec<(f32, f32)>,
    pace: f32,
    /// Seconds until it sets off.
    wait: f32,
}

impl Walker {
    pub fn at((x, z): (f32, f32), heading: f32) -> Self {
        Self {
            x,
            z,
            heading,
            ..Self::default()
        }
    }

    pub fn place(&self) -> (f32, f32) {
        (self.x, self.z)
    }

    /// Is at `end` at once.
    pub fn put(&mut self, end: (f32, f32)) {
        (self.x, self.z) = end;
        self.stop();
    }

    pub fn stop(&mut self) {
        self.path.clear();
        self.wait = 0.0;
    }

    /// Whether it has a way before it, also while it waits its turn.
    pub fn walks(&self) -> bool {
        !self.path.is_empty()
    }

    pub fn waits(&self) -> bool {
        self.walks() && self.wait > 0.0
    }

    /// Whether its legs move.
    pub fn strides(&self) -> bool {
        self.walks() && self.wait <= 0.0
    }

    /// Sets off along `path` after `wait` seconds, faster when it is far.
    pub fn go(&mut self, path: Vec<(f32, f32)>, trip: Trip, wait: f32) {
        let mut from = self.place();
        let mut long = 0.0;
        for to in &path {
            long += (to.0 - from.0).hypot(to.1 - from.1);
            from = *to;
        }
        self.pace = (long / trip.time).clamp(trip.pace.0, trip.pace.1);
        (self.path, self.wait) = (path, wait);
    }

    /// The part of `dt` that passes for somebody who takes `share` of the time and never goes faster than `most`.
    /// Waiting takes as long as ever.
    pub fn slowed(&self, dt: f32, share: f32, most: f32) -> f32 {
        if self.waits() {
            return dt;
        }
        dt * share.min(most / self.pace.max(1.0))
    }

    /// Goes on for `dt`, and looks to `front` once it is there.
    pub fn step(&mut self, dt: f32, front: f32) {
        if self.waits() {
            self.wait -= dt;
            return;
        }
        let mut left = self.pace * dt;
        while let Some((x, z)) = self.path.first().copied() {
            let (dx, dz) = (x - self.x, z - self.z);
            let far = dx.hypot(dz);
            if far > left {
                self.x += dx / far * left;
                self.z += dz / far * left;
                self.heading = turn(self.heading, dx.atan2(dz), (dt * 14.0).min(1.0));
                return;
            }
            (self.x, self.z) = (x, z);
            left -= far;
            self.path.remove(0);
        }
        self.heading = turn(self.heading, front, (dt * 9.0).min(1.0));
    }
}
