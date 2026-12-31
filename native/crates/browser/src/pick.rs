//! The element the picker described. Everything here came from a web page and is checked as such.

use serde_json::Value;

const INVALID: &str = "That element could not be described. Pick it again.";

pub(crate) const PICK_FAILED: &str =
    "Could not pick that element. Try again after the page has loaded.";
pub(crate) const OUTSIDE: &str =
    "That element is outside the visible page. Scroll to it and try again.";
pub(crate) const NOTHING_THERE: &str = "The page has nothing to capture yet.";

/// A rectangle in the page's CSS pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageBounds {
    /// Left offset.
    pub x: f64,
    /// Top offset.
    pub y: f64,
    /// Width.
    pub width: f64,
    /// Height.
    pub height: f64,
}

/// A bounded description of one element returned by the page picker.
#[derive(Debug, Clone, PartialEq)]
pub struct PickedElement {
    /// Lowercase HTML tag name.
    pub tag: String,
    /// Element id.
    pub id: String,
    /// Element classes.
    pub classes: Vec<String>,
    /// Accessible name or visible text.
    pub name: String,
    /// Visible text content.
    pub text: String,
    /// A CSS selector for the element.
    pub selector: String,
    /// Where it sits in the viewport.
    pub bounds: PageBounds,
}

fn text(value: &Value, key: &str, limit: usize) -> Result<String, String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|text| text.encode_utf16().count() <= limit)
        .map(str::to_string)
        .ok_or_else(|| INVALID.to_string())
}

fn number(value: &Value, key: &str) -> Result<f64, String> {
    value
        .get(key)
        .and_then(Value::as_f64)
        .filter(|number| number.is_finite() && number.abs() < 100_000.0)
        .ok_or_else(|| INVALID.to_string())
}

/// Reads and checks the picker's answer.
pub fn read_picked_element(value: &Value) -> Result<PickedElement, String> {
    let tag = text(value, "tag", 80)?;
    let mut letters = tag.chars();
    if !letters.next().is_some_and(|c| c.is_ascii_lowercase())
        || !letters.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return Err(INVALID.to_string());
    }
    let classes = value
        .get("classes")
        .and_then(Value::as_array)
        .filter(|classes| classes.len() <= 20)
        .ok_or_else(|| INVALID.to_string())?
        .iter()
        .map(|class| {
            class
                .as_str()
                .filter(|class| class.encode_utf16().count() <= 200)
                .map(str::to_string)
                .ok_or_else(|| INVALID.to_string())
        })
        .collect::<Result<Vec<_>, _>>()?;
    let bounds = value.get("bounds").ok_or_else(|| INVALID.to_string())?;
    let bounds = PageBounds {
        x: number(bounds, "x")?,
        y: number(bounds, "y")?,
        width: number(bounds, "width")?,
        height: number(bounds, "height")?,
    };
    let selector = text(value, "selector", 2048)?;
    if selector.is_empty() || bounds.width <= 0.0 || bounds.height <= 0.0 {
        return Err(INVALID.to_string());
    }
    Ok(PickedElement {
        tag,
        id: text(value, "id", 500)?,
        classes,
        name: text(value, "name", 500)?,
        text: text(value, "text", 500)?,
        selector,
        bounds,
    })
}

/// The part of an element inside a viewport of the given size, in whole pixels; `None` when none of it is.
pub fn clip_element(bounds: PageBounds, width: f64, height: f64) -> Option<PageBounds> {
    let x = bounds.x.floor().max(0.0);
    let y = bounds.y.floor().max(0.0);
    let right = (bounds.x + bounds.width).ceil().min(width.floor());
    let bottom = (bounds.y + bounds.height).ceil().min(height.floor());
    (right > x && bottom > y).then_some(PageBounds {
        x,
        y,
        width: right - x,
        height: bottom - y,
    })
}
