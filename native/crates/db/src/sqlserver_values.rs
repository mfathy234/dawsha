//! SQL Server parameter handling and result value conversion.
use crate::types::{DbCell, MAX_CELL_CHARS};
use chrono::{Duration, NaiveDate, NaiveDateTime};
use serde_json::Value;
use tiberius::{
    numeric::Numeric,
    time::{Date, DateTime, DateTime2, DateTimeOffset, SmallDateTime, Time},
    ColumnData, Row,
};

pub(super) fn loopback(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost") || host == "::1" || host.starts_with("127.")
}

pub(super) fn param_to_string(value: &Value) -> Option<String> {
    if value.is_null() {
        None
    } else if let Some(text) = value.as_str() {
        Some(text.into())
    } else {
        Some(value.to_string())
    }
}

pub(super) fn json_text(row: &[Value], index: usize) -> String {
    row.get(index)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .unwrap_or_default()
}

pub(super) fn json_value(row: &[Value], index: usize) -> Value {
    row.get(index).cloned().unwrap_or(Value::Null)
}

pub(super) fn tds_value(row: &Row, index: usize) -> Value {
    row.cells()
        .nth(index)
        .map_or(Value::Null, |(_, data)| cell(data))
}

pub(super) fn row_values(row: &Row) -> Vec<DbCell> {
    row.cells().map(|(_, data)| cell(data)).collect()
}

/// A cell as the grid shows it. Every type has an arm, so a value is never mistaken for NULL.
fn cell(data: &ColumnData<'_>) -> Value {
    let shown = match data {
        ColumnData::Bit(v) => v.map(Value::Bool),
        ColumnData::U8(v) => v.map(Value::from),
        ColumnData::I16(v) => v.map(Value::from),
        ColumnData::I32(v) => v.map(Value::from),
        ColumnData::I64(v) => v.map(Value::from),
        // The shortest text of the 32-bit number, so 0.1 does not read as 0.10000000149011612.
        ColumnData::F32(v) => v.map(|v| float(v.to_string().parse().unwrap_or(f64::from(v)))),
        ColumnData::F64(v) => v.map(float),
        ColumnData::String(v) => v.as_ref().map(|v| text(v)),
        ColumnData::Guid(v) => v.map(|v| text(&v.to_string().to_uppercase())),
        ColumnData::Binary(v) => v
            .as_ref()
            .map(|v| Value::String(format!("<binary {} bytes>", v.len()))),
        ColumnData::Numeric(v) => v.map(|v| Value::String(decimal(v))),
        ColumnData::Xml(v) => v.as_ref().map(|v| text(v.as_ref().as_ref())),
        ColumnData::DateTime(v) => v.map(|v| moment(datetime(v), 3)),
        ColumnData::SmallDateTime(v) => v.map(|v| moment(small_datetime(v), 0)),
        ColumnData::Time(v) => v.map(clock),
        ColumnData::Date(v) => v.map(|v| day(v).map_or(Value::Null, |d| text(&d.to_string()))),
        ColumnData::DateTime2(v) => v.map(|v| moment(datetime2(v), v.time().scale())),
        ColumnData::DateTimeOffset(v) => v.map(with_offset),
    };
    shown.unwrap_or(Value::Null)
}

fn float(value: f64) -> Value {
    serde_json::Number::from_f64(value).map_or(Value::Null, Value::Number)
}

fn text(value: &str) -> Value {
    if value.chars().count() <= MAX_CELL_CHARS {
        return Value::String(value.to_owned());
    }
    let mut cut: String = value.chars().take(MAX_CELL_CHARS).collect();
    cut.push('…');
    Value::String(cut)
}

/// The exact decimal, with the zeros its scale asks for.
fn decimal(value: Numeric) -> String {
    let scale = usize::from(value.scale());
    let sign = if value.value() < 0 { "-" } else { "" };
    let digits = format!(
        "{:0>width$}",
        value.value().unsigned_abs(),
        width = scale + 1
    );
    let (whole, part) = digits.split_at(digits.len() - scale);
    match part {
        "" => format!("{sign}{whole}"),
        _ => format!("{sign}{whole}.{part}"),
    }
}

/// The time of day in nanoseconds.
fn nanos(time: Time) -> i64 {
    let unit = 10_i64.pow(9 - u32::from(time.scale().min(9)));
    i64::try_from(time.increments()).unwrap_or(0) * unit
}

fn day(date: Date) -> Option<NaiveDate> {
    NaiveDate::from_ymd_opt(1, 1, 1)?.checked_add_signed(Duration::days(i64::from(date.days())))
}

fn midnight_1900() -> Option<NaiveDateTime> {
    NaiveDate::from_ymd_opt(1900, 1, 1)?.and_hms_opt(0, 0, 0)
}

/// `datetime` counts in 1/300 of a second, which SQL Server itself shows rounded to milliseconds.
fn datetime(value: DateTime) -> Option<NaiveDateTime> {
    let millis = (i64::from(value.seconds_fragments()) * 10 + 1) / 3;
    midnight_1900()?.checked_add_signed(
        Duration::days(i64::from(value.days())) + Duration::milliseconds(millis),
    )
}

/// `smalldatetime` counts whole minutes, whatever the driver's name for the field says.
fn small_datetime(value: SmallDateTime) -> Option<NaiveDateTime> {
    let minutes = i64::from(value.seconds_fragments());
    midnight_1900()?
        .checked_add_signed(Duration::days(i64::from(value.days())) + Duration::minutes(minutes))
}

fn datetime2(value: DateTime2) -> Option<NaiveDateTime> {
    day(value.date())?
        .and_hms_opt(0, 0, 0)?
        .checked_add_signed(Duration::nanoseconds(nanos(value.time())))
}

/// The part of a second with the digits the column keeps.
fn fraction(nanos: u32, scale: u8) -> String {
    match usize::from(scale.min(9)) {
        0 => String::new(),
        digits => format!(".{}", &format!("{nanos:09}")[..digits]),
    }
}

fn written(at: NaiveDateTime, scale: u8) -> String {
    let part = fraction(at.and_utc().timestamp_subsec_nanos(), scale);
    format!("{}{part}", at.format("%Y-%m-%dT%H:%M:%S"))
}

fn moment(at: Option<NaiveDateTime>, scale: u8) -> Value {
    at.map_or(Value::Null, |at| Value::String(written(at, scale)))
}

fn clock(time: Time) -> Value {
    let all = nanos(time);
    let seconds = all / 1_000_000_000;
    let part = fraction(
        u32::try_from(all % 1_000_000_000).unwrap_or(0),
        time.scale(),
    );
    let (hours, minutes) = (seconds / 3600, seconds / 60 % 60);
    Value::String(format!("{hours:02}:{minutes:02}:{:02}{part}", seconds % 60))
}

/// The server sends the moment in UTC with its offset; it reads as the local time it was stored with.
fn with_offset(value: DateTimeOffset) -> Value {
    let offset = i64::from(value.offset());
    let scale = value.datetime2().time().scale();
    let local = datetime2(value.datetime2())
        .and_then(|utc| utc.checked_add_signed(Duration::minutes(offset)));
    let (sign, size) = (if offset < 0 { '-' } else { '+' }, offset.abs());
    local.map_or(Value::Null, |at| {
        let zone = format!("{sign}{:02}:{:02}", size / 60, size % 60);
        Value::String(format!("{}{zone}", written(at, scale)))
    })
}
