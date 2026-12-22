//! Draws the HTTP workspace, request editor, response and collection runner.

use super::http_drawers::{code_drawer, console, status_bar};
use super::http_environments::environment_page;
use super::http_runner_view::{mock_panel, runner_panel};
use super::http_side::{section_tabs, side_column};
use crate::app::http::{HttpDiscardAction, HttpMsg, HttpPage};
use crate::app::{App, Msg};
use crate::theme::Palette;
use crate::ui::{self, Look};
use iced::widget::{column, row};
use iced::{Element, Length};

/// Builds the HTTP workspace screen.
pub fn http_view(app: &App, p: Palette) -> Element<'_, Msg> {
    let state = &app.http;
    let look = Look::new(p);
    let main: Element<'_, Msg> = match state.page {
        HttpPage::Collections => workspace_page(state, look),
        HttpPage::Environments => secondary(&look, environment_page(state, &look).into()),
        HttpPage::History => secondary(&look, super::http_history::history_page(state, &look)),
        HttpPage::Runner => secondary(&look, runner_panel(state, &look)),
        HttpPage::Mocks => secondary(&look, mock_panel(state, &look)),
    };
    let mut work = column![main];
    if state.console_open {
        work = work.push(console(state, &look));
    }
    work = work.push(status_bar(app, &look));
    let collections = state.page == HttpPage::Collections;
    let mut content = row![];
    if collections {
        content = content
            .push(side_column(app, &look))
            .push(ui::card::seam_v(&look));
        content = content.push(work.width(Length::Fill).height(Length::Fill));
    } else {
        let tabs =
            ui::http_kit::fill(look.p.chrome, 0.0, section_tabs(state, &look)).width(Length::Fill);
        content = content.push(
            column![tabs, ui::card::seam(&look), work]
                .width(Length::Fill)
                .height(Length::Fill),
        );
    }
    if state.code_open && collections {
        content = content.push(code_drawer(state, &look));
    }
    let content: Element<'_, Msg> = content.height(Length::Fill).into();
    if let Some(action) = &state.discard_confirmation {
        // Name the tab being closed; leaving the workspace names the first unsaved one.
        let target = match action {
            HttpDiscardAction::Close(id) => Some(id.as_str()),
            HttpDiscardAction::SwitchWorkspace(_) if state.request_is_dirty => {
                state.request_tab_id.as_deref()
            }
            HttpDiscardAction::SwitchWorkspace(_) => state
                .request_tabs
                .iter()
                .find(|(_, tab)| tab.dirty)
                .map(|(id, _)| id.as_str()),
        };
        let name = if target == state.request_tab_id.as_deref() {
            state.request_name.clone()
        } else {
            target
                .and_then(|id| state.request_tabs.get(id))
                .and_then(|tab| serde_json::from_str::<serde_json::Value>(&tab.editor_text).ok())
                .and_then(|request| request["name"].as_str().map(str::to_owned))
                .unwrap_or_else(|| "Request".to_owned())
        };
        return ui::modal(
            &look,
            content,
            ui::confirm(
                &look,
                ui::Verb::Discard,
                "request",
                &name,
                "has unsaved changes. Discard them?",
                Msg::Http(HttpMsg::ConfirmDiscard),
                Msg::Http(HttpMsg::CancelDiscard),
            ),
            Msg::Http(HttpMsg::CancelDiscard),
        );
    }
    if let Some((_, preview)) = &state.delete_request {
        let name = state
            .delete_request
            .as_ref()
            .and_then(|(id, _)| {
                state
                    .workspace
                    .as_ref()?
                    .get("collections")?
                    .as_array()?
                    .iter()
                    .find_map(|collection| collection["requests"].get(id))
            })
            .and_then(|request| request["name"].as_str())
            .unwrap_or("Request");
        return ui::modal(
            &look,
            content,
            ui::confirm(
                &look,
                ui::Verb::Delete,
                "request",
                name,
                &format!(
                    "This will delete {name} and {} stored item(s).",
                    preview.len()
                ),
                Msg::Http(HttpMsg::ConfirmDelete),
                Msg::Http(HttpMsg::CancelDelete),
            ),
            Msg::Http(HttpMsg::CancelDelete),
        );
    }
    if state.confirm_clear_cookies {
        return ui::modal(
            &look,
            content,
            ui::confirm(
                &look,
                ui::Verb::Clear,
                "cookie jar",
                "all cookies",
                "This removes all saved cookies.",
                Msg::Http(HttpMsg::ConfirmClearCookies),
                Msg::Http(HttpMsg::CancelClearCookies),
            ),
            Msg::Http(HttpMsg::CancelClearCookies),
        );
    }
    if let Some((_, name)) = &state.delete_collection {
        return ui::modal(
            &look,
            content,
            ui::confirm(
                &look,
                ui::Verb::Delete,
                "collection",
                name,
                "This deletes the collection and its requests.",
                Msg::Http(HttpMsg::ConfirmDeleteCollection),
                Msg::Http(HttpMsg::CancelDeleteCollection),
            ),
            Msg::Http(HttpMsg::CancelDeleteCollection),
        );
    }
    if let Some((_, name)) = &state.delete_environment {
        return ui::modal(
            &look,
            content,
            ui::confirm(
                &look,
                ui::Verb::Delete,
                "environment",
                name,
                "This removes the environment and its variables.",
                Msg::Http(HttpMsg::ConfirmDeleteEnvironment),
                Msg::Http(HttpMsg::CancelDeleteEnvironment),
            ),
            Msg::Http(HttpMsg::CancelDeleteEnvironment),
        );
    }
    content
}

/// A section other than the request: scrolled, with room around it.
fn secondary<'a>(look: &Look, content: Element<'a, Msg>) -> Element<'a, Msg> {
    ui::scroll_sized(
        look,
        iced::widget::container(content).padding([ui::tokens::SP4, ui::tokens::SP5]),
        Length::Fill,
        Length::Fill,
    )
}

#[path = "http_workspace_page.rs"]
mod workspace_page_view;
use workspace_page_view::workspace_page;
