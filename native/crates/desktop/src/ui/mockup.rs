//! A picture with the places that differ marked on it, and the mockup over it up to a line that can be dragged.
//! The line and the captions lie on top of any picture, so they keep their own dark and light.

use super::look::{alpha, Look};
use iced::advanced::image as core_image;
use iced::widget::canvas::{self, Action, Frame, Path, Stroke, Text};
use iced::widget::image::Handle;
use iced::widget::{stack, Canvas};
use iced::{
    alignment, mouse, Color, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme,
};

const RADIUS: f32 = 14.0;
const MARK_RADIUS: f32 = 8.0;
const MARK_LEAST: f32 = 12.0;
const BADGE: f32 = 10.0;
const KNOB: f32 = 14.0;
const PLATE: Color = Color::from_rgba(0.078, 0.102, 0.09, 0.82);
const LINE: Color = Color::from_rgb(0.078, 0.102, 0.09);

/// One numbered place, as fractions of the picture: left, top, width and height.
#[derive(Debug, Clone, Copy)]
pub struct Mark {
    pub number: usize,
    pub part: [f32; 4],
}

/// The mockup drawn over the built picture, left of `at`.
pub struct Over<M> {
    pub mockup: Handle,
    pub at: f32,
    pub on_slide: OnSlide<M>,
}

/// What says where the line was dragged to, 0 to 1.
pub type OnSlide<M> = fn(f32) -> M;

/// `picture` at `size` with its marks, and the mockup over it when asked.
pub fn compare<'a, M: Clone + 'a>(
    look: &Look,
    picture: Handle,
    over: Option<Over<M>>,
    marks: Vec<Mark>,
    size: Size,
) -> Element<'a, M> {
    let split = over.as_ref().map(|o| (o.mockup.clone(), o.at));
    let under = Canvas::new(Pictures { picture, split })
        .width(Length::Fixed(size.width))
        .height(Length::Fixed(size.height));
    let top = Canvas::new(Marks {
        marks,
        slide: over.map(|o| (o.at, o.on_slide)),
        edge: look.p.err,
        badge: look.danger_fill,
        ink: look.on_danger_fill,
    })
    .width(Length::Fixed(size.width))
    .height(Length::Fixed(size.height));
    stack![under, top].into()
}

struct Pictures {
    picture: Handle,
    split: Option<(Handle, f32)>,
}

fn rounded(handle: &Handle) -> core_image::Image {
    let mut image = core_image::Image::new(handle.clone());
    image.border_radius = RADIUS.into();
    image
}

impl<M> canvas::Program<M> for Pictures {
    type State = ();

    fn draw(
        &self,
        (): &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let whole = Rectangle::with_size(bounds.size());
        frame.draw_image(whole, rounded(&self.picture));
        if let Some((mockup, at)) = &self.split {
            let left = Rectangle {
                width: whole.width * at,
                ..whole
            };
            if left.width >= 1.0 {
                frame.with_clip(left, |frame| frame.draw_image(whole, rounded(mockup)));
            }
        }
        vec![frame.into_geometry()]
    }
}

struct Marks<M> {
    marks: Vec<Mark>,
    slide: Option<(f32, OnSlide<M>)>,
    edge: Color,
    badge: Color,
    ink: Color,
}

fn words(content: impl Into<String>, at: Point, color: Color, size: f32) -> Text {
    Text {
        content: content.into(),
        position: at,
        color,
        size: size.into(),
        font: super::fonts::ui(),
        align_x: alignment::Horizontal::Center.into(),
        align_y: alignment::Vertical::Center,
        ..Text::default()
    }
}

impl<M> Marks<M> {
    fn mark(&self, frame: &mut Frame, mark: Mark) {
        let size = frame.size();
        let [left, top, wide, tall] = mark.part;
        let at = Point::new(left * size.width, top * size.height);
        let area = Size::new(
            (wide * size.width).max(MARK_LEAST),
            (tall * size.height).max(MARK_LEAST),
        );
        let path = Path::rounded_rectangle(at, area, MARK_RADIUS.into());
        frame.fill(&path, alpha(self.edge, 18.0));
        frame.stroke(
            &path,
            Stroke::default().with_color(self.edge).with_width(2.0),
        );
        // Kept inside the picture at its edges.
        let badge = Point::new(
            at.x.clamp(BADGE, (size.width - BADGE).max(BADGE)),
            at.y.clamp(BADGE, (size.height - BADGE).max(BADGE)),
        );
        frame.fill(&Path::circle(badge, BADGE), self.badge);
        frame.fill_text(words(mark.number.to_string(), badge, self.ink, 11.0));
    }
}

fn line(frame: &mut Frame, at: f32) {
    let size = frame.size();
    let x = (size.width * at).clamp(1.0, (size.width - 1.0).max(1.0));
    frame.fill_rectangle(Point::new(x - 1.0, 0.0), Size::new(2.0, size.height), LINE);
    let middle = Point::new(x, size.height / 2.0);
    frame.fill(&Path::circle(middle, KNOB), Color::WHITE);
    frame.stroke(
        &Path::circle(middle, KNOB),
        Stroke::default()
            .with_color(alpha(Color::BLACK, 25.0))
            .with_width(1.0),
    );
}

fn caption(frame: &mut Frame, label: &str, left: f32, width: f32) {
    let top = frame.size().height - 36.0;
    let size = Size::new(width, 24.0);
    let plate = Path::rounded_rectangle(Point::new(left, top), size, 10.0.into());
    frame.fill(&plate, PLATE);
    let middle = Point::new(left + width / 2.0, top + 12.0);
    frame.fill_text(words(label, middle, Color::WHITE, 12.0));
}

impl<M: Clone> canvas::Program<M> for Marks<M> {
    type State = bool;

    fn update(
        &self,
        held: &mut bool,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<Action<M>> {
        let (_, on_slide) = self.slide?;
        let Event::Mouse(event) = event else {
            return None;
        };
        let to = |x: f32| on_slide(((x - bounds.x) / bounds.width.max(1.0)).clamp(0.0, 1.0));
        match event {
            mouse::Event::ButtonPressed(mouse::Button::Left) => {
                let at = cursor.position_over(bounds)?;
                *held = true;
                Some(Action::publish(to(at.x)).and_capture())
            }
            mouse::Event::CursorMoved { position } if *held => {
                Some(Action::publish(to(position.x)).and_capture())
            }
            mouse::Event::ButtonReleased(mouse::Button::Left) if *held => {
                *held = false;
                Some(Action::capture())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _held: &bool,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        for &mark in &self.marks {
            self.mark(&mut frame, mark);
        }
        if let Some((at, _)) = self.slide {
            line(&mut frame, at);
            caption(&mut frame, "Mockup", 12.0, 68.0);
            caption(&mut frame, "Built", bounds.width - 58.0, 46.0);
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        held: &bool,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if self.slide.is_some() && (*held || cursor.is_over(bounds)) {
            mouse::Interaction::ResizingHorizontally
        } else {
            mouse::Interaction::default()
        }
    }
}
