//! How boxes are drawn on the themes without a round corner. Pixel leaves the corner itself out, Front page squares it;
//! both put something of their own in the place of a soft shadow. A few boxes are drawn in a way of their own, which
//! their radius names.

use super::Stuff;
use crate::ui::look::mix;
use iced::advanced::renderer::Quad;
use iced::border::Radius;
use iced::{Background, Border, Color, Rectangle, Shadow, Vector};
use iced_wgpu::shape::Shape;

/// A story on Front page: a thick and a thin rule over it, and neither sides nor a fill.
pub(super) const STORY: f32 = 0.01;
/// A pane on Front page: a thick rule on top and thin ones on the other sides.
pub(super) const HEADED: f32 = 0.02;
/// A block: on Front page with a rule round it, on Pixel lit from above.
pub(super) const BLOCK: f32 = 0.03;
/// Only the left side of the line.
pub(super) const LEFT: f32 = 0.04;

/// The side of one pixel of Pixel's corners.
pub(super) const UNIT: f32 = 3.0;
/// A dot up to this size stays one.
const DOT: f32 = 11.0;
/// A shadow softer than this lies under something that floats.
const FLOATS: f32 = 8.0;

type Draw<'a> = &'a mut dyn FnMut(Quad, Background);

/// How `stuff` draws its boxes.
pub fn shape_of(stuff: Option<Stuff>) -> Option<Shape> {
    match stuff {
        Some(Stuff::News) => Some(printed),
        Some(Stuff::Pixel) => Some(stepped),
        _ => None,
    }
}

fn named(quad: &Quad, name: f32) -> bool {
    (quad.border.radius.top_left - name).abs() < 0.004
}

fn part(x: f32, y: f32, width: f32, height: f32) -> Rectangle {
    Rectangle {
        x,
        y,
        width: width.max(0.0),
        height: height.max(0.0),
    }
}

fn fill(draw: Draw<'_>, bounds: Rectangle, color: Color) {
    if color.a <= 0.0 || bounds.width <= 0.0 || bounds.height <= 0.0 {
        return;
    }
    let quad = Quad {
        bounds,
        snap: true,
        ..Quad::default()
    };
    draw(quad, Background::Color(color));
}

/// The box without its corners and its shadow.
fn square(quad: Quad) -> Quad {
    Quad {
        border: Border {
            radius: Radius::default(),
            ..quad.border
        },
        shadow: Shadow::default(),
        ..quad
    }
}

fn inset(bounds: Rectangle, by: f32) -> Rectangle {
    part(
        bounds.x + by,
        bounds.y + by,
        bounds.width - 2.0 * by,
        bounds.height - 2.0 * by,
    )
}

/// Whether there is nothing to change about it: most boxes are plain rows and cells.
fn plain(quad: &Quad) -> bool {
    quad.border.radius == Radius::default() && quad.shadow.color.a <= 0.0
}

fn is_dot(quad: &Quad) -> bool {
    let side = quad.bounds.width.min(quad.bounds.height);
    side <= DOT && quad.border.radius.top_left >= side / 2.0
}

/// Front page.
fn printed(quad: Quad, background: Background, draw: Draw<'_>) {
    if plain(&quad) {
        return draw(quad, background);
    }
    let (b, ink) = (quad.bounds, quad.border.color);
    if named(&quad, STORY) {
        fill(draw, part(b.x, b.y, b.width, 3.0), ink);
        return fill(draw, part(b.x, b.y + 5.0, b.width, 1.0), ink);
    }
    if named(&quad, LEFT) {
        draw(
            Quad {
                border: Border::default(),
                ..square(quad)
            },
            background,
        );
        return fill(draw, part(b.x, b.y, 1.0, b.height), ink);
    }
    if named(&quad, HEADED) {
        draw(square(quad), background);
        return fill(draw, part(b.x, b.y, b.width, 4.0), ink);
    }
    if named(&quad, BLOCK) {
        let Background::Color(color) = background else {
            return draw(square(quad), background);
        };
        if b.height < 26.0 {
            return fill(draw, b, color);
        }
        draw(framed(b, color), Background::Color(Color::TRANSPARENT));
        return fill(draw, inset(b, 3.0), color);
    }
    if is_dot(&quad) {
        return draw(quad, background);
    }
    if quad.shadow.blur_radius >= FLOATS && quad.shadow.color.a > 0.0 && quad.border.width > 0.0 {
        // A second rule stands round what floats, on the same paper.
        draw(framed(inset(b, -3.0), ink), background);
    }
    draw(square(quad), background);
}

fn framed(bounds: Rectangle, color: Color) -> Quad {
    Quad {
        bounds,
        border: Border {
            color,
            width: 1.0,
            radius: Radius::default(),
        },
        snap: true,
        ..Quad::default()
    }
}

/// Pixel.
fn stepped(quad: Quad, background: Background, draw: Draw<'_>) {
    if plain(&quad) {
        return draw(quad, background);
    }
    let Background::Color(color) = background else {
        // A colour that changes over the box cannot be laid in rows.
        return draw(square(quad), background);
    };
    let b = quad.bounds;
    let small = b.width.min(b.height);
    let line = if quad.border.color.a > 0.0 {
        quad.border.width
    } else {
        0.0
    };
    let step = if line > 0.0 {
        line.max(1.0)
    } else if small >= 24.0 {
        UNIT
    } else if small > DOT {
        2.0
    } else {
        0.0
    };
    let corner = Corners::of(quad.border.radius, step);
    let shadow = quad.shadow;
    if shadow.color.a > 0.0 && shadow.blur_radius >= FLOATS {
        let under = b + Vector::new(6.0, 6.0);
        let shade = Color {
            a: 0.35,
            ..Color::BLACK
        };
        corner.lay(draw, under, step, shade);
    }
    if line <= 0.0 {
        corner.lay(draw, b, step, color);
    } else {
        fill(draw, inset(b, line), color);
        corner.outline(draw, b, line, quad.border.color);
    }
    if named(&quad, BLOCK) {
        let (x, width) = (b.x + step, b.width - 2.0 * step);
        let foot = if b.height >= 30.0 { 4.0 } else { UNIT };
        let lit = mix(Color::WHITE, color, 30.0);
        fill(draw, part(x, b.y, width, 2.0), Color { a: color.a, ..lit });
        let dark = mix(Color::BLACK, color, 24.0);
        let y = b.y + b.height - foot;
        // The foot goes up to the corners it leaves out.
        fill(
            draw,
            part(b.x, y, b.width, foot - step),
            Color { a: color.a, ..dark },
        );
        fill(
            draw,
            part(x, b.y + b.height - step, width, step),
            Color { a: color.a, ..dark },
        );
    }
}

/// How far each corner is cut, from the top left on.
struct Corners([f32; 4]);

impl Corners {
    fn of(radius: Radius, step: f32) -> Corners {
        let cut = |radius: f32| if radius > 0.0 { step } else { 0.0 };
        Corners([
            cut(radius.top_left),
            cut(radius.top_right),
            cut(radius.bottom_right),
            cut(radius.bottom_left),
        ])
    }

    /// The whole shape in three rows, so that a colour that lets something through lies nowhere twice.
    fn lay(&self, draw: Draw<'_>, b: Rectangle, step: f32, color: Color) {
        let [a, e, c, d] = self.0;
        if self.0 == [0.0; 4] || b.height <= 2.0 * step {
            return fill(draw, b, color);
        }
        fill(draw, part(b.x + a, b.y, b.width - a - e, step), color);
        fill(
            draw,
            part(b.x, b.y + step, b.width, b.height - 2.0 * step),
            color,
        );
        let y = b.y + b.height - step;
        fill(draw, part(b.x + d, y, b.width - c - d, step), color);
    }

    /// Four strips that meet only at their corners' tips.
    fn outline(&self, draw: Draw<'_>, b: Rectangle, line: f32, color: Color) {
        let [a, e, c, d] = self.0;
        let (right, bottom) = (b.x + b.width - line, b.y + b.height - line);
        fill(draw, part(b.x + a, b.y, b.width - a - e, line), color);
        fill(draw, part(b.x + d, bottom, b.width - c - d, line), color);
        let side = part(b.x, b.y + line, line, b.height - 2.0 * line);
        fill(draw, side, color);
        fill(draw, Rectangle { x: right, ..side }, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn(shape: Shape, quad: Quad) -> Vec<Rectangle> {
        let mut all = Vec::new();
        shape(quad, Color::BLACK.into(), &mut |quad, _| {
            assert_eq!(quad.border.radius, Radius::default());
            all.push(quad.bounds);
        });
        all
    }

    fn boxed(radius: f32, width: f32) -> Quad {
        Quad {
            bounds: part(10.0, 20.0, 100.0, 40.0),
            border: Border {
                color: Color::WHITE,
                width,
                radius: radius.into(),
            },
            ..Quad::default()
        }
    }

    #[test]
    fn a_stepped_box_leaves_out_its_corners_and_lies_nowhere_twice() {
        for quad in [boxed(8.0, 0.0), boxed(8.0, 3.0)] {
            let parts = drawn(stepped, quad);
            let area: f32 = parts.iter().map(|b| b.width * b.height).sum();
            assert_eq!(area, 100.0 * 40.0 - 4.0 * UNIT * UNIT);
            for (at, one) in parts.iter().enumerate() {
                for other in &parts[at + 1..] {
                    assert!(one.intersection(other).is_none(), "{one:?} {other:?}");
                }
            }
        }
    }

    #[test]
    fn a_story_is_two_rules_and_a_pane_has_a_thick_one() {
        assert_eq!(
            drawn(printed, boxed(STORY, 1.0)),
            [part(10.0, 20.0, 100.0, 3.0), part(10.0, 25.0, 100.0, 1.0)]
        );
        let pane = drawn(printed, boxed(HEADED, 1.0));
        assert_eq!(pane[1], part(10.0, 20.0, 100.0, 4.0));
    }
}
