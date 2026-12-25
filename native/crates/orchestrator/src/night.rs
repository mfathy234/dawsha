//! The hours of a run set for tonight: 23:00 to 07:00 on this PC's clock.

use chrono::{TimeZone, Timelike};

pub const FROM_HOUR: u32 = 23;
pub const TO_HOUR: u32 = 7;

/// Whether the moment `now` (milliseconds since 1970) falls in the night of the zone's clock. Judged from the clock
/// time of that moment, so midnight and clock changes need nothing special.
pub fn open<Z: TimeZone>(now: i64, zone: &Z) -> bool {
    zone.timestamp_millis_opt(now).single().is_some_and(|at| {
        let hour = at.hour();
        !(TO_HOUR..FROM_HOUR).contains(&hour)
    })
}
