//! Draws the HTTP workspace, request editor, response and collection runner.

use super::http_drawers::{code_drawer, console, drawer_width, status_bar};
use super::http_environments::{environment_page, environment_side};
use super::http_mocks::mocks_page;
use super::http_runner_page::runner_panel;
use super::http_side::{drawer_over, section_tabs, side_column};
use crate::app::http::env_page::EnvMsg;
use crate::app::http::folders::FolderMsg;
#[path = "http_dialogs.rs"]
mod dialogs;
use crate::app::http::{HttpDiscardAction, HttpMsg, HttpPage};
use crate::app::{App, Msg};
use crate::theme::Palette;
use crate::ui::{self, Look};
use dialogs::save_dialog;
use iced::widget::{column, container, opaque, row, stack};
use iced::{Element, Length};

/// Builds the HTTP workspace screen.
pub fn http_view(app: &App, p: Palette) -> Element<'_, Msg> {
    let state = &app.http;
    let look = Look::new(p);
    let main: Element<'_, Msg> = match state.page {
        HttpPage::Collections => workspace_page(state, look),
        HttpPage::Environments => environment_page(state, &look),
        HttpPage::History => super::http_history::history_page(state, &look),
        HttpPage::Runner => runner_panel(state, &look),
        HttpPage::Mocks => mocks_page(state, &look),
    };
    let mut work = column![];
    if let Some(banner) = disk_view::banner(state, &look) {
        work = work.push(banner);
    }
    work = work.push(main);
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
    } else if state.page == HttpPage::Environments {
        content = content
            .push(environment_side(app, &look))
            .push(ui::card::seam_v(&look))
            .push(work.width(Length::Fill).height(Length::Fill));
    } else {
        let tabs = ui::http_kit::fill(look.p.chrome, 0.0, section_tabs(state, &look, f32::MAX))
            .width(Length::Fill);
        content = content.push(
            column![tabs, ui::card::seam(&look), work]
                .width(Length::Fill)
                .height(Length::Fill),
        );
    }
    let code = state.code_open && collections;
    let over = code && drawer_over(app);
    if code && !over {
        content = content.push(code_drawer(state, &look, drawer_width(app)));
    }
    let mut content: Element<'_, Msg> = content.height(Length::Fill).into();
    if over {
        let drawer = code_drawer(state, &look, drawer_width(app));
        content = stack![
            content,
            container(opaque(drawer))
                .align_right(Length::Fill)
                .height(Length::Fill)
        ]
        .into();
    }
    if let Some(action) = &state.discard_confirmation {
        let HttpDiscardAction::Close(id) = action;
        let target = Some(id.as_str());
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
                &match preview.len() {
                    0 | 1 => "will be deleted. It cannot be undone.".to_owned(),
                    held => format!(
                        "will be deleted with the {} items it holds. It cannot be undone.",
                        held - 1
                    ),
                },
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
    if let Some((dialog, cancel)) = dialogs::mock_question(state, &look) {
        return ui::modal(&look, content, dialog, cancel);
    }
    if let Some(doomed) = &state.delete_folder {
        return ui::modal(
            &look,
            content,
            ui::confirm(
                &look,
                ui::Verb::Delete,
                "folder",
                &doomed.name,
                &format!(
                    "This deletes the folder and the {} item(s) in it, unsaved changes included.",
                    doomed.items.len().saturating_sub(1)
                ),
                Msg::Http(HttpMsg::Folder(FolderMsg::ConfirmDelete)),
                Msg::Http(HttpMsg::Folder(FolderMsg::CancelDelete)),
            ),
            Msg::Http(HttpMsg::Folder(FolderMsg::CancelDelete)),
        );
    }
    if let Some(command) = &state.curl_prompt {
        return curl_dialog(&look, content, command);
    }
    if let Some(naming) = &state.naming {
        let cancel = Msg::Http(HttpMsg::Folder(FolderMsg::Cancel));
        let title = if naming.request.is_some() {
            "Request name"
        } else if naming.folder.is_some() {
            "Folder name"
        } else {
            "Collection name"
        };
        let dialog = ui::dialog_card(
            &look,
            360.0,
            iced::widget::column![
                ui::line(&look, ui::Role::SectionTitle, ui::Ink::Text, title),
                ui::field(&look, title, naming.name.clone())
                    .on_input(|value| Msg::Http(HttpMsg::Folder(FolderMsg::Name(value))))
                    .on_submit(Msg::Http(HttpMsg::Folder(FolderMsg::Apply))),
                iced::widget::row![
                    iced::widget::Space::new().width(Length::Fill),
                    ui::btn(&look, ui::Kind::Ghost, "Cancel").on_press(cancel.clone()),
                    ui::btn(&look, ui::Kind::Primary, "Save")
                        .on_press(Msg::Http(HttpMsg::Folder(FolderMsg::Apply))),
                ]
                .spacing(ui::tokens::SP2),
            ]
            .spacing(ui::tokens::SP3),
        );
        return ui::modal(&look, content, dialog, cancel);
    }
    if let Some(ask) = &state.save_as {
        return save_dialog(&look, content, ask);
    }
    if let Some(ask) = state.disk_state.ask {
        return disk_view::question(state, &look, content, ask);
    }
    if let Some(ask) = &state.trust_ask {
        return trust_question(&look, content, ask);
    }
    if state.confirm_clear_history {
        let name = format!("{} calls", state.history.len());
        return ui::modal(
            &look,
            content,
            ui::confirm(
                &look,
                ui::Verb::Clear,
                "history",
                &name,
                "This removes every past call and its kept response.",
                Msg::Http(HttpMsg::ConfirmClearHistory),
                Msg::Http(HttpMsg::CancelClearHistory),
            ),
            Msg::Http(HttpMsg::CancelClearHistory),
        );
    }
    if let Some((_, key)) = &state.delete_variable {
        let name = if key.is_empty() { "unnamed" } else { key };
        return ui::modal(
            &look,
            content,
            ui::confirm(
                &look,
                ui::Verb::Delete,
                "variable",
                name,
                "This removes the variable and its values.",
                Msg::Http(HttpMsg::Env(EnvMsg::ConfirmDelete)),
                Msg::Http(HttpMsg::Env(EnvMsg::CancelDelete)),
            ),
            Msg::Http(HttpMsg::Env(EnvMsg::CancelDelete)),
        );
    }
    if let Some((name, domain, _)) = &state.delete_cookie {
        return ui::modal(
            &look,
            content,
            ui::confirm(
                &look,
                ui::Verb::Delete,
                "cookie",
                name,
                &format!("This removes the cookie saved for {domain}."),
                Msg::Http(HttpMsg::ConfirmDeleteCookie),
                Msg::Http(HttpMsg::CancelDeleteCookie),
            ),
            Msg::Http(HttpMsg::CancelDeleteCookie),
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

/// Whether a menu or a dialog of the HTTP screen is open.
pub(super) fn covered(state: &crate::app::http::HttpState) -> bool {
    state.menu.is_some()
        || state.request_menu.is_some()
        || state.variable_card.is_some()
        || state.discard_confirmation.is_some()
        || state.delete_request.is_some()
        || state.confirm_clear_cookies
        || state.delete_folder.is_some()
        || state.curl_prompt.is_some()
        || state.naming.is_some()
        || state.save_as.is_some()
        || state.disk_state.ask.is_some()
        || state.trust_ask.is_some()
        || state.confirm_clear_history
        || state.delete_variable.is_some()
        || state.delete_cookie.is_some()
        || state.delete_collection.is_some()
        || state.delete_environment.is_some()
}

fn curl_dialog<'a>(look: &Look, content: Element<'a, Msg>, command: &str) -> Element<'a, Msg> {
    let cancel = Msg::Http(HttpMsg::CurlPrompt(None));
    let valid = crate::app::http::is_curl(command);
    let mut input = ui::field(look, "cURL command", command)
        .label("cURL command")
        .on_input(|value| Msg::Http(HttpMsg::CurlPrompt(Some(value))))
        .on_submit(Msg::Http(HttpMsg::SubmitCurl));
    if !valid && !command.trim().is_empty() {
        input = input.error(Some("It must start with curl.".to_owned()));
    }
    let dialog = ui::dialog_card(
        look,
        360.0,
        iced::widget::column![
            ui::line(
                look,
                ui::Role::SectionTitle,
                ui::Ink::Text,
                "Paste a cURL command"
            ),
            input,
            iced::widget::row![
                iced::widget::Space::new().width(Length::Fill),
                ui::btn(look, ui::Kind::Ghost, "Cancel").on_press(cancel.clone()),
                ui::btn(look, ui::Kind::Primary, "Import")
                    .on_press_maybe(valid.then_some(Msg::Http(HttpMsg::SubmitCurl))),
            ]
            .spacing(ui::tokens::SP2),
        ]
        .spacing(ui::tokens::SP3),
    );
    ui::modal(look, content, dialog, cancel)
}

#[path = "http_disk_notice.rs"]
mod disk_view;
#[path = "http_trust.rs"]
mod trust_view;
use trust_view::trust_question;

#[path = "http_workspace_page.rs"]
mod workspace_page_view;
use workspace_page_view::workspace_page;
