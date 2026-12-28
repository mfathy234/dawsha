//! The full pages reached from the top bar, the sidebar and the palette: Skills, MCP, Usage, Projects and Inbox.

mod cost_lists;
mod cost_over;
mod inbox;
mod instructions;
mod mcp;
mod mcp_app;
mod mcp_factory;
mod mcp_knowledge;
mod mcp_orchestrator;
mod projects;
mod skills;
mod tasks;
mod usage;
mod usage_tables;

use crate::app::{App, Layout, Msg};
use crate::theme::Palette;
use iced::Element;

/// The width inside a page's side margins.
fn content_width(app: &App) -> f32 {
    app.grid_area().w + 2.0 * crate::theme::GAP - 2.0 * crate::ui::tokens::SP7
}

/// The dialogs a page has open, drawn over the window.
pub(super) fn dialogs(app: &App, p: Palette) -> Vec<Element<'_, Msg>> {
    let mut open = Vec::new();
    if app.layout == Layout::Usage && app.pages.usage.asking {
        open.push(usage::export_dialog(&app.pages.usage, p));
    }
    if app.layout == Layout::Usage {
        let typed = app.pages.usage.cost.typing.as_deref();
        open.extend(typed.map(|typed| usage::amount_dialog(typed, p)));
    }
    if app.layout == Layout::Projects {
        open.extend(tasks::dialog(app, p));
    }
    open
}

/// The page `app.layout` stands for, or None when the layout is not one of these pages.
pub(super) fn page_view(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    match app.layout {
        Layout::Mcp => Some(mcp::page(app, p)),
        Layout::Skills => Some(skills::page(app, p)),
        Layout::Usage => Some(usage::page(app, p)),
        Layout::Projects => Some(projects::page(app, p)),
        Layout::Inbox => Some(inbox::page(app, p)),
        Layout::Notes => Some(crate::view::notebook::page(app, p)),
        _ => None,
    }
}
