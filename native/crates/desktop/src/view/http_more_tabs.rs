//! A row of section tabs that lists the ones it has no room for behind a "…" button.

use crate::app::http::{HttpMenu, HttpMsg};
use crate::app::Msg;
use crate::ui::{self, http_kit, Look, Role};
use iced::widget::{responsive, row};
use iced::{Element, Length};

/// The room the "…" button takes.
const MORE_WIDTH: f32 = 32.0;

pub(super) struct SectionTab {
    pub label: &'static str,
    pub count: Option<String>,
    pub selected: bool,
    pub open: Msg,
}

impl SectionTab {
    fn width(&self) -> f32 {
        let count = self.count.as_ref().map_or(0.0, |count| {
            ui::text_width(count, Role::Caption, None) + 16.0 + ui::tokens::SP1
        });
        ui::text_width(self.label, Role::Body, None) + 2.0 * ui::tokens::SP2 + count
    }
}

/// Which tabs stay on the strip; the open one always does.
fn fitting(widths: &[f32], chosen: Option<usize>, room: f32) -> Vec<bool> {
    let mut shown = vec![true; widths.len()];
    if widths.iter().sum::<f32>() > room {
        let mut used = MORE_WIDTH + chosen.map_or(0.0, |at| widths[at]);
        let mut full = false;
        for (at, width) in widths.iter().enumerate() {
            if Some(at) == chosen {
                continue;
            }
            full |= used + width > room;
            shown[at] = !full;
            if !full {
                used += width;
            }
        }
    }
    shown
}

/// Draws `tabs` on one line; `menu` names the list the hidden ones open in.
pub(super) fn strip<'a>(
    look: &Look,
    tabs: Vec<SectionTab>,
    menu: HttpMenu,
    open: bool,
) -> Element<'a, Msg> {
    let look = *look;
    responsive(move |size| {
        let widths: Vec<f32> = tabs.iter().map(SectionTab::width).collect();
        let shown = fitting(
            &widths,
            tabs.iter().position(|tab| tab.selected),
            size.width,
        );
        let mut line = row![].align_y(iced::Alignment::Center);
        let mut hidden = Vec::new();
        for (tab, shown) in tabs.iter().zip(shown) {
            if shown {
                let pill = tab
                    .count
                    .clone()
                    .map(|count| http_kit::count_pill(&look, count, look.p.text2));
                line = line.push(http_kit::pill_tab(
                    &look,
                    None,
                    Some(tab.label.to_owned()),
                    pill,
                    tab.selected,
                    tab.open.clone(),
                ));
            } else {
                hidden.push(ui::menu_item(
                    &look,
                    ui::Lead::None,
                    tab.label,
                    tab.count.clone(),
                    false,
                    Some(tab.open.clone()),
                ));
            }
        }
        if !hidden.is_empty() {
            let more = ui::icon_btn(
                &look,
                ui::icons::MORE,
                "More tabs",
                ui::IconSize::Sm,
                open,
                Some(Msg::Http(HttpMsg::ToggleMenu(Some(menu)))),
            );
            line = line.push(ui::hung_menu(
                more,
                open.then(|| ui::menu(&look, 220.0, hidden)),
                Msg::Http(HttpMsg::ToggleMenu(None)),
            ));
        }
        line.into()
    })
    .width(Length::Fill)
    .height(Length::Shrink)
    .into()
}
