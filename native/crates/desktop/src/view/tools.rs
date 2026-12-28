//! The Tools page: six tabs along the top, then the open tool's head and body.

use crate::app::{tools::ToolPage, tools::ToolsMsg, App, Msg};
use crate::theme::Palette;
use crate::ui::{self, Ink, Look, Role};
use iced::widget::{column, container, responsive, row, Space};
use iced::{Alignment, Element, Length, Padding};

mod tools_cleanup;
mod tools_converter;
mod tools_crypto;
mod tools_crypto_key;
mod tools_diff;
mod tools_json;
mod tools_jwt;
mod tools_parts;
mod tools_regex;

/// Below this width the note beside the title is left out.
const NOTE_ABOVE: f32 = 1180.0;
/// Below this width the tabs draw closer together, so all seven stay in view.
const TIGHT_TABS_BELOW: f32 = 920.0;
/// Below this width the tabs drop their icons, so the seventh is not cut.
const PLAIN_TABS_BELOW: f32 = 860.0;
/// The tab strip with its padding.
const TABS_HEIGHT: f32 = 48.0;
/// The head row: title and actions.
const HEAD_HEIGHT: f32 = 62.0;

/// Below this width the actions go under the title.
const STACK_HEAD_BELOW: f32 = 700.0;

/// The room a tool's body has.
#[derive(Debug, Clone, Copy)]
pub(super) struct Room {
    /// Width inside the side padding.
    pub(super) width: f32,
    /// Width of the whole pane right of the sidebar.
    pub(super) pane: f32,
    /// Height under the head row.
    pub(super) height: f32,
}

impl Room {
    fn new(width: f32, height: f32) -> Self {
        Self {
            width: (width - 2.0 * ui::tokens::SP5).max(0.0),
            pane: width,
            height: (height - HEAD_HEIGHT - ui::tokens::SP5).max(0.0),
        }
    }
}

/// Draws the Tools workspace.
pub fn tools_view(app: &App, palette: Palette) -> Element<'_, Msg> {
    let look = Look::new(palette);
    let body = responsive(move |size| {
        let room = Room::new(size.width, size.height - TABS_HEIGHT);
        let content = match app.tools.page {
            ToolPage::Jwt => tools_jwt::body(app, &look, room),
            ToolPage::Json => tools_json::body(app, &look, room),
            ToolPage::Encrypt => tools_crypto::body(app, &look, room),
            ToolPage::Regex => tools_regex::body(app, &look, room),
            ToolPage::Diff => tools_diff::body(app, &look, room),
            ToolPage::Converter => tools_converter::body(app, &look, room),
            ToolPage::Cleanup => tools_cleanup::body(app, &look, room),
        };
        let content = container(content).padding(Padding {
            top: 0.0,
            right: ui::tokens::SP5,
            bottom: ui::tokens::SP5,
            left: ui::tokens::SP5,
        });
        column![
            tabs(app, &look, size.width),
            head(app, &look, size.width),
            ui::scroll(&look, content.width(Length::Fill))
        ]
        .height(Length::Fill)
        .into()
    });
    let page = ui::region(look.p.surface, body)
        .width(Length::Fill)
        .height(Length::Fill);
    let page = tools_crypto_key::dialogs(app, &look, page.into());
    tools_cleanup::dialogs(app, &look, page)
}

fn tabs<'a>(app: &App, look: &Look, width: f32) -> Element<'a, Msg> {
    let tools = [
        (ToolPage::Jwt, "JWT decoder", ui::icons::KEY_SMALL),
        (ToolPage::Json, "JSON tools", ui::icons::BRACES),
        (ToolPage::Encrypt, "Encrypt & decrypt", ui::icons::LOCK),
        (ToolPage::Regex, "Regex tester", ui::icons::SEARCH),
        (ToolPage::Diff, "Text diff", ui::icons::SWAP),
        (ToolPage::Converter, "Dev converter", ui::icons::TERM),
        (ToolPage::Cleanup, "Clean up", ui::icons::TRASH),
    ];
    let items = tools
        .into_iter()
        .map(|(page, label, icon)| {
            let selected = app.tools.page == page;
            let ink = if selected { Ink::Text } else { Ink::Text2 };
            let tab = ui::tab(label, selected, Msg::Tools(ToolsMsg::Select(page)));
            if width < PLAIN_TABS_BELOW {
                tab
            } else {
                tab.lead(ui::icon_ink(look, icon, 14.0, ink))
            }
        })
        .collect();
    container(ui::pill_tabs(look, items, width < TIGHT_TABS_BELOW))
        .height(Length::Fixed(TABS_HEIGHT))
        .padding(Padding::from([ui::tokens::SP2, ui::tokens::SP4]))
        .into()
}

fn head<'a>(app: &'a App, look: &Look, width: f32) -> Element<'a, Msg> {
    let (title, note, actions) = match app.tools.page {
        ToolPage::Jwt => (
            "JWT decoder",
            "decoded here, nothing is sent anywhere",
            tools_jwt::actions(look),
        ),
        ToolPage::Json => (
            "JSON tools",
            "format two documents and compare their values by path",
            tools_json::actions(look),
        ),
        ToolPage::Encrypt => (
            "Encrypt & decrypt",
            "Encrypt, decrypt, hash and encode text. Everything runs on this computer.",
            Vec::new(),
        ),
        ToolPage::Regex => (
            "Regex tester",
            "JavaScript syntax, evaluated in this window",
            tools_regex::actions(look),
        ),
        ToolPage::Diff => (
            "Text diff",
            "compare two texts line by line",
            tools_diff::actions(app, look),
        ),
        ToolPage::Converter => (
            "Dev converter",
            "timestamps, cron schedules and encodings, all local",
            Vec::new(),
        ),
        ToolPage::Cleanup => (
            "Clean up",
            "leftovers from your projects",
            tools_cleanup::actions(app, look),
        ),
    };
    let mut line = row![ui::line(look, Role::DialogTitle, Ink::Text, title)]
        .spacing(10)
        .align_y(Alignment::Center);
    if width > NOTE_ABOVE {
        line = line.push(ui::line(look, Role::Body, Ink::Text3, note));
    }
    line = line.push(Space::new().width(Length::Fill));
    let stacked = width < STACK_HEAD_BELOW && !actions.is_empty();
    let mut below = row![].spacing(ui::tokens::SP2);
    for action in actions {
        if stacked {
            below = below.push(action);
        } else {
            line = line.push(action);
        }
    }
    let (content, height): (Element<'a, Msg>, Length) = if stacked {
        (
            column![line, below.wrap()].spacing(ui::tokens::SP2).into(),
            Length::Shrink,
        )
    } else {
        (line.into(), Length::Fixed(HEAD_HEIGHT))
    };
    container(content)
        .height(height)
        .padding(Padding {
            top: ui::tokens::SP4,
            right: ui::tokens::SP5,
            bottom: 10.0,
            left: ui::tokens::SP5,
        })
        .align_y(Alignment::Center)
        .into()
}
