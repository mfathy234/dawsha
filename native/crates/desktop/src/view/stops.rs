//! Keyboard stops for the parts of a page that are not rows: each pressable control takes a place in the order the
//! keyboard walks, and the one it is on is ringed.

use crate::app::Msg;
use crate::ui::{self, Look};
use iced::Element;
use std::cell::RefCell;

pub(super) struct Stops {
    focus: Option<usize>,
    presses: RefCell<Vec<Msg>>,
}

impl Stops {
    pub(super) fn new(focus: Option<usize>) -> Self {
        Self {
            focus,
            presses: RefCell::default(),
        }
    }

    /// `control` as the next stop; Enter sends `press`. A control that cannot be pressed is passed over.
    pub(super) fn stop<'a>(
        &self,
        look: &Look,
        control: impl Into<Element<'a, Msg>>,
        press: Option<Msg>,
    ) -> Element<'a, Msg> {
        let Some(press) = press else {
            return control.into();
        };
        let mut presses = self.presses.borrow_mut();
        let focused = self.focus == Some(presses.len());
        presses.push(press);
        let ringed = ui::focus_ring(look, focused, ui::tokens::R_TILE, control.into());
        if focused {
            iced::widget::container(ringed)
                .id(super::settings::focus_id())
                .into()
        } else {
            ringed
        }
    }

    pub(super) fn into_presses(self) -> Vec<Msg> {
        self.presses.into_inner()
    }
}
