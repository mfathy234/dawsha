//! Scrolls a list until one of its named blocks is in the middle of it.

use super::Msg;
use iced::advanced::widget::operation::{scrollable, Outcome, Scrollable};
use iced::advanced::widget::{operate, Operation};
use iced::widget::Id;
use iced::{Rectangle, Task, Vector};

struct Reveal {
    list: Id,
    block: Id,
    view: Option<Rectangle>,
    found: Option<Rectangle>,
}

impl Operation<f32> for Reveal {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<f32>)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&self.block) {
            self.found = Some(bounds);
        }
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        _content: Rectangle,
        _translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        if id == Some(&self.list) {
            self.view = Some(bounds);
        }
    }

    fn finish(&self) -> Outcome<f32> {
        match (self.view, self.found) {
            (Some(view), Some(block)) => {
                let lead = ((view.height - block.height) / 2.0).max(0.0);
                Outcome::Some((block.y - view.y - lead).max(0.0))
            }
            _ => Outcome::None,
        }
    }
}

pub(super) fn reveal(list: Id, block: Id) -> Task<Msg> {
    let found = operate(Reveal {
        list: list.clone(),
        block,
        view: None,
        found: None,
    });
    found.then(move |y| {
        // The thread hears where it is going first, so the rows there are built when it arrives.
        let told = Task::done(Msg::ChatView(super::ChatViewMsg::Revealed(y)));
        let to = scrollable::AbsoluteOffset { x: 0.0, y };
        told.chain(iced::widget::operation::scroll_to(list.clone(), to))
    })
}
