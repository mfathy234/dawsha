//! Dispatches HTTP workspace messages and coordinates request actions.

use super::*;

/// Handles an HTTP screen action.
pub fn update(app: &mut crate::app::App, message: HttpMsg) -> Task<crate::app::Msg> {
    if let Some(offset) = super::results::only_scrolls(&message) {
        app.http.results.scroll = offset;
        return Task::none();
    }
    let task = dispatch(app, message);
    crate::app::http_view_data::refresh(&mut app.http);
    task
}

fn dispatch(app: &mut crate::app::App, message: HttpMsg) -> Task<crate::app::Msg> {
    if matches!(
        message,
        HttpMsg::Send | HttpMsg::Save | HttpMsg::ActivateRequest(_)
    ) {
        app.http.notice = None;
    }
    if matches!(
        message,
        HttpMsg::Navigate(_)
            | HttpMsg::SetRequestSection(_)
            | HttpMsg::ActivateRequest(_)
            | HttpMsg::SelectRequest(_)
            | HttpMsg::SelectRequestInCollection(..)
    ) {
        app.http.revealed = None;
    }
    match message {
        HttpMsg::RevealSecret(key) => {
            let next = Some((app.http.request_tab_id.clone(), key));
            app.http.revealed = if app.http.revealed == next {
                None
            } else {
                next
            };
            Task::none()
        }
        HttpMsg::Results(message) => super::results::update(app, message),
        HttpMsg::Navigate(page) => {
            app.http.results.iterations = None;
            app.http.results.delay = None;
            app.http.page = page;
            app.http.env_reveal = false;
            super::env_page::flush(app)
        }
        HttpMsg::Folder(message) => super::folders::update(app, message),
        HttpMsg::Env(message) => super::env_page::update(app, message),
        HttpMsg::Quick(message) => super::quick::update(app, message),
        HttpMsg::Search(value) => {
            app.http.search = value;
            Task::none()
        }
        HttpMsg::HistorySearch(value) => {
            app.http.history_search = value;
            app.http.history_selected = None;
            Task::none()
        }
        HttpMsg::HistoryFilter(field, value) => {
            match field {
                "status" => app.http.history_status = value,
                "method" => app.http.history_method = value,
                _ => app.http.history_who = value,
            }
            app.http.history_selected = None;
            app.http.menu = None;
            Task::none()
        }
        HttpMsg::HistoryTab(tab) => {
            app.http.history_tab = tab;
            Task::none()
        }
        HttpMsg::AskClearHistory => {
            app.http.confirm_clear_history = true;
            Task::none()
        }
        HttpMsg::CancelClearHistory => {
            app.http.confirm_clear_history = false;
            Task::none()
        }
        HttpMsg::ConfirmClearHistory => {
            app.http.confirm_clear_history = false;
            app.http.history.clear();
            app.http.history_selected = None;
            persist_history(app)
        }
        HttpMsg::SelectHistory(id) => {
            app.http.history_selected = Some(id);
            app.http.results.compare = None;
            app.http.page = HttpPage::History;
            Task::none()
        }
        HttpMsg::ToggleRequestMenu(id) => {
            app.http.request_menu = id;
            Task::none()
        }
        HttpMsg::DuplicateRequest(id) => duplicate_request(app, &id),
        HttpMsg::AskDeleteRequestId(id) => {
            app.http.request_menu = None;
            app.http.delete_request = app.http.workspace.as_ref().and_then(|workspace| {
                let collection = collection_of(workspace, &id)?.get("id")?.as_str()?;
                dawsha_http::delete_request_preview(workspace, collection, &id)
                    .ok()
                    .map(|preview| (id.clone(), preview))
            });
            Task::none()
        }
        HttpMsg::DuplicateCollectionId(id) => {
            app.http.request_menu = None;
            let selected = app.http.collection_id.replace(id);
            let task = duplicate_collection(app);
            app.http.collection_id = selected;
            task
        }
        HttpMsg::AskDeleteCollectionId(id) => {
            app.http.request_menu = None;
            app.http.delete_collection = app.http.workspace.as_ref().and_then(|workspace| {
                let found = workspace["collections"]
                    .as_array()?
                    .iter()
                    .find(|item| item["id"].as_str() == Some(id.as_str()))?;
                Some((id.clone(), found["name"].as_str()?.to_owned()))
            });
            Task::none()
        }
        HttpMsg::CurlPrompt(text) => {
            app.http.menu = None;
            app.http.curl_prompt = text;
            Task::none()
        }
        HttpMsg::SubmitCurl => super::import::submit_curl(app),
        HttpMsg::ImportFile(format) => super::import::pick(app, format),
        HttpMsg::ImportedFile(result) => super::import::imported(app, result),
        HttpMsg::ExportCollection(id) => super::import::export(app, &id),
        HttpMsg::SaveBody => super::import::save_body(app),
        HttpMsg::FileSaved(result) => {
            match result {
                Ok(Some(notice)) => app.http.notice = Some(notice),
                Ok(None) => {}
                Err(error) => app.http.error = Some(error),
            }
            Task::none()
        }
        HttpMsg::HistorySaved(result) => {
            if let Err(error) = result {
                app.http.error = Some(error);
            }
            Task::none()
        }
        HttpMsg::LayoutSaved(result) => {
            if let Err(error) = result {
                app.http.error = Some(error);
            }
            Task::none()
        }
        HttpMsg::ForProject(owner, answer) => {
            if owner == app.http.owner {
                return update(app, *answer);
            }
            // A save or load that failed after the project was left is still said, and again when it is back.
            let failed = match *answer {
                HttpMsg::Saved(Err(error))
                | HttpMsg::HistorySaved(Err(error))
                | HttpMsg::LayoutSaved(Err(error))
                | HttpMsg::TabsSaved(Err(error))
                | HttpMsg::TrustSaved(Err(error))
                | HttpMsg::FileSaved(Err(error)) => {
                    app.status = format!("The project you left was not saved: {error}");
                    Some(error)
                }
                HttpMsg::Loaded(Err(error)) => Some(error),
                _ => None,
            };
            if let Some(error) = failed {
                app.http.parked.keep_error(owner, error);
            }
            Task::none()
        }
        HttpMsg::CookiesUpdated(owner, result) => {
            if owner != app.http.owner {
                if let Err(error) = result {
                    app.status = format!("The project you left was not saved: {error}");
                    app.http.parked.keep_error(owner, error);
                }
                return Task::none();
            }
            match result {
                Ok(cookies) => {
                    app.http.cookies = cookies;
                    app.http.error = None;
                }
                Err(error) => app.http.error = Some(error),
            }
            Task::none()
        }
        HttpMsg::TabsSaved(result) => {
            if let Err(error) = result {
                app.http.error = Some(error);
            }
            Task::none()
        }
        HttpMsg::ToggleMenu(menu) => {
            app.http.menu = if app.http.menu == menu { None } else { menu };
            Task::none()
        }
        other
            if matches!(
                &other,
                HttpMsg::SwitchWorkspace(_)
                    | HttpMsg::ActivateRequest(_)
                    | HttpMsg::CloseRequest(_)
                    | HttpMsg::ConfirmDiscard
                    | HttpMsg::CancelDiscard
            ) =>
        {
            super::http_update_tabs::update_tabs(app, other)
        }
        HttpMsg::SetRequestUrl(value) => match super::import::paste(app, &value) {
            Some(task) => task,
            None => update_request_field(app, "url", value),
        },
        HttpMsg::SetRequestName(value) => update_request_field(app, "name", value),
        HttpMsg::SetRequestMethod(value) => update_request_field(app, "method", value),
        HttpMsg::HoverKeyValue(row) => {
            app.http.hovered_key_value = row;
            Task::none()
        }
        HttpMsg::SubmitUrl => {
            if app.http.request_kind == "websocket" {
                return connect_websocket(app);
            }
            if !crate::app::http_editor::split_url_query(&mut app.http) {
                return crate::app::http_run::send(app);
            }
            app.http.request_tab = RequestSection::Params;
            crate::app::http_editor::select_section(&mut app.http);
            Task::batch([crate::app::http_run::send(app), persist_tabs(app)])
        }
        HttpMsg::CopyBody => app
            .http
            .response
            .as_ref()
            .and_then(|response| response["bodyText"].as_str())
            .map_or_else(Task::none, |body| iced::clipboard::write(body.to_owned())),
        HttpMsg::CopyCode(code) => iced::clipboard::write(code),
        HttpMsg::CopySnippet(code) => {
            app.http.notice = Some(
                if app.http.include_secrets {
                    "Copied, with secrets."
                } else {
                    "Copied. Secrets are shown as dots; tick 'Include secrets' to copy the real ones."
                }
                .to_owned(),
            );
            iced::clipboard::write(code)
        }
        HttpMsg::SetLayout(layout) => {
            if layout == HttpLayout::Code {
                app.http.code_open = !app.http.code_open;
            } else {
                app.http.layout = layout;
            }
            persist_layout(app)
        }
        HttpMsg::ToggleConsole => {
            app.http.console_open = !app.http.console_open;
            Task::none()
        }
        HttpMsg::ToggleCode => {
            app.http.code_open = !app.http.code_open;
            persist_layout(app)
        }
        HttpMsg::SetCodeLanguage(language) => {
            if ["curl", "fetch", "csharp", "python", "http"].contains(&language.as_str()) {
                app.http.code_language = language;
                app.http.menu = None;
            }
            Task::none()
        }
        HttpMsg::SetRequestSection(section) => {
            app.http.menu = None;
            if let Err(error) = crate::app::http_editor::edited_request(&app.http) {
                app.http.error = Some(error);
                return Task::none();
            }
            crate::app::http_editor::commit_section(&mut app.http);
            app.http.editing_cell = None;
            app.http.request_tab = section;
            app.http.menu = None;
            crate::app::http_editor::select_section(&mut app.http);
            if section == RequestSection::Scripts {
                crate::app::http_editor::select_script(&mut app.http);
            }
            persist_tabs(app)
        }
        HttpMsg::SectionEdit(action) => {
            let edited = action.is_edit();
            app.http.section_editor.perform(action);
            if !edited {
                return Task::none();
            }
            app.http.request_is_dirty = true;
            crate::app::http_editor::commit_section(&mut app.http);
            if app.http.request_tab == RequestSection::Headers {
                app.http.header_count =
                    serde_json::from_str::<Value>(&app.http.section_editor.text())
                        .ok()
                        .and_then(|value| value.as_array().map(Vec::len))
                        .unwrap_or_default();
            }
            persist_tabs(app)
        }
        HttpMsg::SetSectionData(value) => {
            app.http.section_editor = text_editor::Content::with_text(&value);
            crate::app::http_editor::sync_body_editors(&mut app.http);
            crate::app::http_editor::commit_section(&mut app.http);
            app.http.request_is_dirty = true;
            app.http.menu = None;
            if app.http.request_tab == RequestSection::Headers {
                app.http.header_count = serde_json::from_str::<Value>(&value)
                    .ok()
                    .and_then(|section| section.as_array().map(Vec::len))
                    .unwrap_or_default();
            }
            persist_tabs(app)
        }
        other if super::http_update_body::handles(&other) => {
            super::http_update_body::update(app, other)
        }
        HttpMsg::EditCell(id) => {
            app.http.editing_cell = Some(id.clone());
            iced::widget::operation::focus(iced::widget::Id::from(id))
        }
        HttpMsg::TypeCell(id, section) => {
            app.http.editing_cell = Some(id);
            dispatch(app, HttpMsg::SetSectionData(section))
        }
        HttpMsg::ToggleParamsBulkEdit => super::http_update_params::update(app),
        HttpMsg::SetResponseSection(section) => {
            app.http.menu = None;
            app.http.response_tab = section;
            persist_tabs(app)
        }
        HttpMsg::PinBaseline => {
            let shown = app
                .http
                .response
                .clone()
                .filter(|r| r.get("error").is_none());
            if let (Some(tab), Some(response)) = (app.http.request_tab_id.clone(), shown) {
                app.http.diff.pin(tab, response);
            }
            Task::none()
        }
        HttpMsg::UnpinBaseline => {
            if let Some(tab) = &app.http.request_tab_id {
                app.http.diff.unpin(tab);
            }
            if app.http.response_tab == ResponseSection::Diff {
                app.http.response_tab = ResponseSection::Body;
            }
            Task::none()
        }
        HttpMsg::SaveExample => {
            super::response_tools::save_example(app);
            Task::none()
        }
        HttpMsg::ResponseSearch(search) => {
            app.http.tools.search = search;
            Task::none()
        }
        HttpMsg::ToggleFold(line) => {
            if !app.http.tools.folds.remove(&line) {
                app.http.tools.folds.insert(line);
            }
            Task::none()
        }
        HttpMsg::FilterTests(filter) => {
            app.http.tools.tests = filter;
            Task::none()
        }
        HttpMsg::Tree(message) => super::tree_ops::update(app, message),
        HttpMsg::Projects(message) => super::projects::update(app, message),
        HttpMsg::VariableCard(name) => {
            app.http.variable_card = name;
            app.http.variable_text = None;
            Task::none()
        }
        HttpMsg::EditVariable => super::variables::edit(app),
        HttpMsg::VariableText(text) => {
            app.http.variable_text = Some(text);
            Task::none()
        }
        HttpMsg::SaveVariable => super::variables::save(app),
        HttpMsg::Matrix(message) => {
            use super::matrix::MatrixMsg;
            match message {
                MatrixMsg::Open(open) => app.http.matrix = open.then(Default::default),
                MatrixMsg::Query(query) => {
                    if let Some(matrix) = &mut app.http.matrix {
                        matrix.query = query;
                    }
                }
                MatrixMsg::Issues(issues) => {
                    if let Some(matrix) = &mut app.http.matrix {
                        matrix.issues = issues;
                    }
                }
            }
            Task::none()
        }
        HttpMsg::DiffAll(all) => {
            app.http.diff.all = all;
            Task::none()
        }
        HttpMsg::ToggleResponseRaw => {
            app.http.response_raw = !app.http.response_raw;
            persist_tabs(app)
        }
        HttpMsg::Load => load(app),
        HttpMsg::Loaded(result) => {
            // An answer for a workspace that is no longer shown is dropped.
            if result
                .as_ref()
                .is_ok_and(|loaded| loaded.0["projectDir"].as_str() != app.http.owner.as_deref())
            {
                return Task::none();
            }
            app.http.loading = false;
            match result {
                Ok((workspace, cookies, history, layout, code_open, tabs)) => {
                    app.http.layout = layout;
                    app.http.code_open = code_open;
                    app.http.collection_id = workspace
                        .get("collections")
                        .and_then(Value::as_array)
                        .and_then(|items| items.first())
                        .and_then(|item| item.get("id"))
                        .and_then(Value::as_str)
                        .map(str::to_owned);
                    app.http.expanded_collections =
                        app.http.collection_id.iter().cloned().collect();
                    let mut workspace = workspace;
                    if workspace
                        .get("collections")
                        .and_then(Value::as_array)
                        .is_none_or(Vec::is_empty)
                    {
                        let id = fresh_id("collection");
                        if let Some(collections) = workspace
                            .get_mut("collections")
                            .and_then(Value::as_array_mut)
                        {
                            collections.push(json!({"id":id,"name":"New collection","auth":{"type":"inherit"},"variables":[],"order":[],"folders":{},"requests":{}}));
                        }
                        app.http.collection_id = Some(id);
                        if let Some(id) = app.http.collection_id.as_ref() {
                            app.http.expanded_collections.push(id.clone());
                        }
                    }
                    app.http.workspace = Some(workspace);
                    app.http.cookies = cookies;
                    app.http.history = history;
                    let owner = app.http.owner.clone();
                    app.http.error = app.http.parked.take_error(&owner);
                    restore_tabs(&mut app.http, &tabs);
                    super::mocks::load(app);
                }
                Err(error) => app.http.error = Some(error),
            }
            super::projects::open_pending(app)
        }
        HttpMsg::SelectCollection(id) => {
            crate::app::http_editor::store_active_tab(&mut app.http);
            if !app.http.expanded_collections.iter().any(|open| open == &id) {
                app.http.expanded_collections.push(id.clone());
            }
            app.http.collection_id = Some(id);
            app.http.request_id = None;
            crate::app::http_editor::select_first_request(&mut app.http);
            persist_tabs(app)
        }
        HttpMsg::SelectCollectionAndAddRequest(id) => {
            crate::app::http_editor::store_active_tab(&mut app.http);
            if !app.http.expanded_collections.iter().any(|open| open == &id) {
                app.http.expanded_collections.push(id.clone());
            }
            app.http.collection_id = Some(id);
            add_request(app)
        }
        HttpMsg::ToggleCollection(id) => {
            if app.http.expanded_collections.iter().any(|open| open == &id) {
                app.http.expanded_collections.retain(|open| open != &id);
            } else {
                app.http.expanded_collections.push(id);
            }
            Task::none()
        }
        HttpMsg::SelectRequestInCollection(collection_id, id) => {
            crate::app::http_editor::store_active_tab(&mut app.http);
            if !app
                .http
                .expanded_collections
                .iter()
                .any(|open| open == &collection_id)
            {
                app.http.expanded_collections.push(collection_id.clone());
            }
            app.http.collection_id = Some(collection_id);
            if !app.http.open_requests.iter().any(|open| open == &id) {
                app.http.open_requests.push(id.clone());
            }
            crate::app::http_editor::select_request(&mut app.http, &id);
            persist_tabs(app)
        }
        HttpMsg::SelectRequest(id) => {
            crate::app::http_editor::store_active_tab(&mut app.http);
            if !app.http.open_requests.iter().any(|open| open == &id) {
                app.http.open_requests.push(id.clone());
            }
            crate::app::http_editor::select_request(&mut app.http, &id);
            persist_tabs(app)
        }
        HttpMsg::Edit(action) => {
            let edited = action.is_edit();
            app.http.editor.perform(action);
            if !edited {
                return Task::none();
            }
            app.http.request_is_dirty = true;
            persist_tabs(app)
        }
        HttpMsg::ScriptEdit(action) => {
            let edited = action.is_edit();
            app.http.script_editor.perform(action);
            if !edited {
                return Task::none();
            }
            app.http.request_is_dirty = true;
            crate::app::http_editor::commit_section(&mut app.http);
            persist_tabs(app)
        }
        HttpMsg::AppendScript(code) => {
            let current = app.http.script_editor.text();
            let current = current.trim_end();
            let joined = if current.is_empty() {
                code
            } else {
                format!("{current}\n{code}")
            };
            app.http.script_editor = text_editor::Content::with_text(&joined);
            app.http.menu = None;
            app.http.request_is_dirty = true;
            crate::app::http_editor::commit_section(&mut app.http);
            persist_tabs(app)
        }
        HttpMsg::ScriptPhase(pre) => {
            crate::app::http_editor::commit_section(&mut app.http);
            app.http.script_phase = pre;
            app.http.menu = None;
            crate::app::http_editor::select_script(&mut app.http);
            persist_tabs(app)
        }
        HttpMsg::Save => {
            // Saving over a request that changed on disk is a question first.
            if app
                .http
                .request_tab_id
                .as_ref()
                .is_some_and(|id| app.http.disk_state.conflicts.contains(id))
            {
                app.http.disk_state.ask = Some(DiskAsk::Overwrite);
                return Task::none();
            }
            if crate::app::http_editor::split_url_query(&mut app.http) {
                crate::app::http_editor::select_section(&mut app.http);
            }
            Task::batch([save(app), persist_tabs(app)])
        }
        HttpMsg::Saved(result) => {
            let before = app.http.delete_undo.take();
            if let Err(error) = result {
                app.http.error = Some(error);
                // The delete did not reach the disk, so the window shows what is still there.
                if let Some(before) = before {
                    app.http.workspace = Some(*before);
                } else {
                    app.http.disk_state.held = true;
                }
            } else {
                app.http.error = None;
            }
            Task::none()
        }
        HttpMsg::AddCollection => add_collection(app),
        HttpMsg::AddRequest => add_request(app),
        HttpMsg::DuplicateCollection => duplicate_collection(app),
        HttpMsg::MoveRequest => move_request(app),
        HttpMsg::MoveParent(value) => {
            app.http.move_parent = value;
            Task::none()
        }
        HttpMsg::AskDeleteRequest => {
            let Some((workspace, collection_id, request_id)) =
                crate::app::http_editor::selected(&app.http)
            else {
                return Task::none();
            };
            app.http.delete_request =
                dawsha_http::delete_request_preview(workspace, collection_id, request_id)
                    .ok()
                    .map(|preview| (request_id.to_owned(), preview));
            Task::none()
        }
        HttpMsg::CancelDelete => {
            app.http.delete_request = None;
            Task::none()
        }
        HttpMsg::ConfirmDelete => delete_request(app),
        HttpMsg::SetEnvironment(id) => {
            if let Some(workspace) = app.http.workspace.as_mut() {
                workspace["activeEnvironmentId"] = id.map_or(Value::Null, Value::String);
                app.http.menu = None;
                crate::app::http_editor::refresh_variables(&mut app.http);
                return save_workspace(app);
            }
            Task::none()
        }
        other => super::http_update_runtime::update_runtime(app, other),
    }
}
