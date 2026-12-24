//! The messages of the MCP details: open a server, check again, show and copy a value.

use super::{App, Msg};
use crate::mcp_details::{read_value, McpDetail, SecretRef};
use iced::Task;
use std::time::Duration;

/// How long a shown value stays on screen.
const SHOWN_FOR: Duration = Duration::from_secs(10);

pub(super) fn update(app: &mut App, message: McpDetail) -> Task<Msg> {
    match message {
        McpDetail::Toggle(id) => {
            let details = &mut app.panel.mcp.details;
            if !details.open.remove(&id) {
                details.open.insert(id);
            }
            details.shown = None;
            details.copied = None;
        }
        McpDetail::Recheck => {
            if !app.panel.mcp.status_loading {
                return super::mcp::status_task(app);
            }
        }
        McpDetail::Show(target) => return read(app, target, false),
        McpDetail::Copy(target) => return read(app, target, true),
        McpDetail::Hide => app.panel.mcp.details.shown = None,
        McpDetail::Expired(showing) => {
            if showing == app.panel.mcp.details.showing {
                app.panel.mcp.details.shown = None;
            }
        }
        McpDetail::Read(target, copy, Ok(value)) => {
            let details = &mut app.panel.mcp.details;
            if !details.open.contains(&target.id) {
                return Task::none();
            }
            if copy {
                details.copied = Some(target);
                return iced::clipboard::write::<Msg>(value.reveal().to_string());
            }
            details.shown = Some((target, value));
            details.showing = details.showing.wrapping_add(1);
            let showing = details.showing;
            return crate::work::perform(
                async { tokio::time::sleep(SHOWN_FOR).await },
                move |()| Msg::McpDetail(McpDetail::Expired(showing)),
            );
        }
        McpDetail::Read(_, _, Err(error)) => app.panel.mcp.error = Some(error),
    }
    Task::none()
}

fn read(app: &App, target: SecretRef, copy: bool) -> Task<Msg> {
    let locations = app.locations.mcp.clone();
    let projects = super::mcp::projects_of(app);
    let asked = target.clone();
    crate::work::perform(
        async move { read_value(locations.as_ref(), &projects, &asked) },
        move |result| Msg::McpDetail(McpDetail::Read(target.clone(), copy, result)),
    )
}
