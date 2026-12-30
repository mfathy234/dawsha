//! Headless layout checks for tests: nothing overlaps, sticks out, vanishes or is cut off.

use crate::app::Msg;
use crate::ui::{self, Role};
use iced::advanced::layout::{Layout, Limits, Node};
use iced::advanced::renderer::Headless;
use iced::advanced::widget::{Operation, Tree};
use iced::{Element, Pixels, Rectangle, Size};

/// Taller than this, a text has wrapped onto a second line.
const ONE_LINE: f32 = 24.0;

#[derive(Default)]
struct Texts(Vec<(Rectangle, String)>);

impl Operation for Texts {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }
    fn text(&mut self, _id: Option<&iced::widget::Id>, bounds: Rectangle, text: &str) {
        self.0.push((bounds, text.to_string()));
    }
}

fn area(node: &Node) -> bool {
    node.size().width > 0.5 && node.size().height > 0.5
}

fn walk(node: &Node, path: &str, problems: &mut Vec<String>) {
    let children = node.children();
    for (i, child) in children.iter().enumerate() {
        let bounds = child.bounds();
        if area(child) && (bounds.x < -0.5 || bounds.x + bounds.width > node.size().width + 0.5) {
            problems.push(format!(
                "{path}.{i} sticks out: {bounds:?} in {:?}",
                node.size()
            ));
        }
        for (j, other) in children.iter().enumerate().skip(i + 1) {
            let shared = bounds.intersection(&other.bounds());
            // Two children at one origin are layers of a stack (a search field and its glyph).
            let layers = bounds.position() == other.bounds().position();
            if !layers && shared.is_some_and(|s| s.width > 0.5 && s.height > 0.5) {
                problems.push(format!(
                    "{path}: {i} and {j} overlap: {bounds:?} {:?}",
                    other.bounds()
                ));
            }
        }
        walk(child, &format!("{path}.{i}"), problems);
    }
}

/// Loads the shipped typefaces once, so a PC without them installed measures the same words.
fn load_fonts() {
    static LOADED: std::sync::Once = std::sync::Once::new();
    LOADED.call_once(|| {
        let mut system = iced::advanced::graphics::text::font_system()
            .write()
            .expect("font system locks");
        for file in ui::fonts::FILES {
            system.load_font(std::borrow::Cow::Borrowed(file));
        }
    });
}

/// Lays `element` out in `width` and lists what is wrong with it.
pub(super) fn problems(mut element: Element<'_, Msg>, width: f32, height: f32) -> Vec<String> {
    load_fonts();
    let renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
        Default::default(),
        Pixels(13.0),
        Some("tiny-skia"),
    ))
    .expect("headless software renderer");
    let mut tree = Tree::new(&element);
    let limits = Limits::new(Size::ZERO, Size::new(width, height));
    let node = element
        .as_widget_mut()
        .layout(&mut tree, &renderer, &limits);
    let mut problems = Vec::new();
    walk(&node, "root", &mut problems);
    let mut texts = Texts::default();
    element
        .as_widget_mut()
        .operate(&mut tree, Layout::new(&node), &renderer, &mut texts);
    assert!(!texts.0.is_empty(), "the screen shows no text");
    for (bounds, text) in texts.0.iter().filter(|(_, text)| !text.is_empty()) {
        if bounds.width < 1.0 || bounds.height < 1.0 {
            problems.push(format!("{text:?} has no size: {bounds:?}"));
        } else if bounds.x + bounds.width > width + 0.5 {
            problems.push(format!("{text:?} is past the edge: {bounds:?}"));
        } else if bounds.height < ONE_LINE
            // A lone letter is a key cap in the narrower code font, which this cannot measure.
            && text.chars().count() > 1
            // The font picker shows this name in its own, narrower face.
            && text != "Dawsha Arabic"
            // The pictures of the handwritten themes show this in their own, narrower pen.
            && text != "Asks to run a command"
            // Key caps use the narrower code font.
            && bounds.width + 1.0
                < ui::text_width(text, Role::Caption, None)
                    .min(ui::text_width(text, Role::MonoSm, None))
        {
            problems.push(format!("{text:?} is cut: {bounds:?}"));
        }
    }
    problems
}
