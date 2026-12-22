//! The work area: request tabs, the request and the response.

use crate::app::http::{HttpLayout, HttpMsg, HttpPane, HttpState};
use crate::app::Msg;
use crate::ui::{self, http_kit, Kind, Look};
use crate::view::http_support::websocket_panel;
use iced::widget::{column, container};
use iced::{Element, Length, Padding};

/// Draws the open request and its response, or what stands in their place.
pub(super) fn workspace_page<'a>(state: &'a HttpState, look: Look) -> Element<'a, Msg> {
    if state.loading {
        return pane(
            &look,
            ui::page_fixed(ui::loading(&look, "Loading HTTP workspace…")),
        );
    }
    if state.workspace.is_none() {
        let Some(error) = &state.error else {
            return pane(
                &look,
                ui::page_fixed(ui::loading(&look, "Loading HTTP workspace…")),
            );
        };
        return pane(
            &look,
            ui::page_fixed(ui::empty(
                &look,
                "The workspace could not be read",
                error,
                vec![ui::btn(&look, Kind::Primary, "Try again")
                    .on_press(Msg::Http(HttpMsg::Load))
                    .into()],
            )),
        );
    }
    let tabs = crate::view::http_tabsbar::tabs_bar(state, &look);
    if state.request_tab_id.is_none() {
        let empty = ui::page_fixed(ui::empty(
            &look,
            "No request open",
            "Pick a request in the collections, or start a new one.",
            vec![ui::btn(&look, Kind::Default, "New request")
                .on_press(Msg::Http(HttpMsg::AddRequest))
                .into()],
        ));
        return pane(&look, column![tabs, empty].into());
    }
    let request = crate::view::http_request::request_area(state, &look);
    if state.request_kind == "websocket" {
        return pane(
            &look,
            column![tabs, request, websocket_panel(state, &look)]
                .height(Length::Fill)
                .into(),
        );
    }
    let grid = match state.layout {
        HttpLayout::Side | HttpLayout::Code => &state.split_grids.side,
        HttpLayout::Stack => &state.split_grids.stack,
    };
    let layout = state.layout;
    let stacked = layout == HttpLayout::Stack;
    let split = ui::split_grid(
        &look,
        grid,
        move |_, side, _| match side {
            HttpPane::Request => container(crate::view::http_request_sections::request_section(
                state, &look,
            ))
            .padding(Padding {
                top: 0.0,
                right: if stacked {
                    ui::tokens::SP3
                } else {
                    ui::tokens::SP2
                },
                bottom: if stacked { 0.0 } else { ui::tokens::SP3 },
                left: ui::tokens::SP3,
            })
            .width(Length::Fill)
            .height(Length::Fill)
            .into(),
            HttpPane::Response => {
                container(crate::view::http_response::response_panel(state, &look))
                    .padding(Padding {
                        top: 0.0,
                        right: ui::tokens::SP3,
                        bottom: ui::tokens::SP3,
                        left: if stacked { ui::tokens::SP3 } else { 0.0 },
                    })
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into()
            }
        },
        move |event| Msg::Http(HttpMsg::PaneResized(layout, event.split, event.ratio)),
    );
    pane(
        &look,
        column![tabs, request, split].height(Length::Fill).into(),
    )
}

/// The flat surface of the work area.
fn pane<'a>(look: &Look, content: Element<'a, Msg>) -> Element<'a, Msg> {
    http_kit::fill(look.p.surface, 0.0, content)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
