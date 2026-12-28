//! User action handling for the Tools workspace.

use super::*;
use iced::widget::text_editor;

/// Applies a Tools action and starts a fresh local computation when needed.
pub(super) fn update(app: &mut App, message: ToolsMsg) -> Task<Msg> {
    if crypto::handles(&message) {
        return crypto::update(app, message);
    }
    match message {
        ToolsMsg::Cleanup(message) => return cleanup::update(app, message),
        ToolsMsg::JwtKeyEdit(action) => {
            app.tools.jwt_key.perform(action);
            app.tools.jwt_verdict = None;
            app.tools.jwt_verify_generation = app.tools.jwt_verify_generation.wrapping_add(1);
        }
        ToolsMsg::VerifyJwt => {
            let decoded = match &app.tools.for_page(ToolPage::Jwt).result {
                ToolResult::Jwt(Ok(decoded)) => decoded.clone(),
                _ => {
                    app.tools.jwt_verdict = Some(Err("Paste a token to decode it first.".into()));
                    return Task::none();
                }
            };
            let generation = app.tools.jwt_verify_generation.wrapping_add(1);
            app.tools.jwt_verify_generation = generation;
            let key = app.tools.jwt_key.text();
            return crate::work::perform(
                async move { dawsha_devtools::verify_jwt(&decoded, &key) },
                move |result| Msg::Tools(ToolsMsg::JwtVerified(generation, result)),
            );
        }
        ToolsMsg::JwtVerified(generation, result) => {
            if generation == app.tools.jwt_verify_generation {
                app.tools.jwt_verdict = Some(result);
            }
        }
        ToolsMsg::JwtFromRequest => return jwt::from_request(app),
        ToolsMsg::JwtFromResponse => return jwt::from_response(app),
        ToolsMsg::JwtTokenLoaded(generation, result) => {
            if app.tools.for_page(ToolPage::Jwt).generation == generation {
                match result {
                    Ok(token) => return jwt::set_jwt_token(app, Some(token), ""),
                    Err(error) => {
                        app.status = error.clone();
                        app.tools.jwt_source_error = Some(error);
                    }
                }
            }
        }
        ToolsMsg::JwtClear => {
            app.tools.jwt_key = text_editor::Content::new();
            app.tools.jwt_source_error = None;
            app.tools.jwt_verdict = None;
            app.tools.jwt_verify_generation = app.tools.jwt_verify_generation.wrapping_add(1);
            app.tools.for_page_mut(ToolPage::Jwt).left = text_editor::Content::new();
            return compute::recompute(app);
        }
        ToolsMsg::Select(page) => {
            saved::supersede(app);
            app.tools.page = page;
            app.tools.crypto_picker_open = false;
            app.tools.crypto_saved_open = false;
            app.tools.crypto_naming = false;
            app.tools.crypto_delete_pending = None;
            if page == ToolPage::Cleanup {
                return cleanup::selected(app);
            }
            if page == ToolPage::Encrypt {
                return Task::batch([compute::recompute(app), saved::refresh_keys(app)]);
            }
            return compute::recompute(app);
        }
        ToolsMsg::Operation(operation) => {
            if app.tools.page == ToolPage::Encrypt {
                return crypto::choose(app, &operation);
            }
            app.tools.json_status = None;
            app.tools.for_page_mut(app.tools.page).operation = operation;
            return compute::recompute(app);
        }
        ToolsMsg::JsonRewrite(minify) => return json::json_rewrite(app, minify, None),
        ToolsMsg::JsonLastResponse => return json::last_response(app),
        ToolsMsg::JsonRewritten(generation, left, right) => {
            let state = app.tools.for_page_mut(ToolPage::Json);
            if state.generation != generation {
                return Task::none();
            }
            match left {
                Ok(text) => {
                    if state.left.text() != text {
                        state.left = text_editor::Content::with_text(&text);
                    }
                    state.json_errors[0] = None;
                }
                Err(error) => state.json_errors[0] = Some(error),
            }
            match right {
                Ok(text) => {
                    if state.right.text() != text {
                        state.right = text_editor::Content::with_text(&text);
                    }
                    state.json_errors[1] = None;
                }
                Err(error) => state.json_errors[1] = Some(error),
            }
            return compute::recompute(app);
        }
        ToolsMsg::RegexFlag(flag) => {
            if app.tools.regex_flags.contains(flag) {
                app.tools.regex_flags.retain(|current| current != flag);
            } else if "gimsu".contains(flag) {
                app.tools.regex_flags.push(flag);
            }
            return compute::recompute(app);
        }
        ToolsMsg::RegexPattern(value) => {
            app.tools.for_page_mut(ToolPage::Regex).left = text_editor::Content::with_text(&value);
            return compute::recompute(app);
        }
        ToolsMsg::RegexPreset(id) => {
            if let Some(preset) = dawsha_devtools::regex_presets()
                .iter()
                .find(|preset| preset.id == id)
            {
                let regex = app.tools.for_page_mut(ToolPage::Regex);
                regex.left = text_editor::Content::with_text(preset.pattern);
                regex.right = text_editor::Content::with_text(preset.sample);
                app.tools.regex_flags = preset.flags.into();
            }
            return compute::recompute(app);
        }
        ToolsMsg::RegexClear => {
            let state = app.tools.for_page_mut(ToolPage::Regex);
            state.left = text_editor::Content::new();
            state.right = text_editor::Content::new();
            app.tools.regex_replacement.clear();
            app.tools.regex_ranges.clear();
            return compute::recompute(app);
        }
        ToolsMsg::RegexCopyPattern => {
            let pattern = compute::typed(&app.tools.for_page(ToolPage::Regex).left);
            if pattern.is_empty() {
                app.status = "There is nothing to copy yet.".into();
                return Task::none();
            }
            app.status = "Pattern copied.".into();
            let flags = app.tools.regex_flags.clone();
            return crate::app::clips::copied(app, format!("/{pattern}/{flags}"));
        }
        ToolsMsg::DiffSwap => {
            let state = app.tools.for_page_mut(ToolPage::Diff);
            let left = state.left.text();
            let right = state.right.text();
            state.left = text_editor::Content::with_text(&right);
            state.right = text_editor::Content::with_text(&left);
            return compute::recompute(app);
        }
        ToolsMsg::DiffClear => {
            let state = app.tools.for_page_mut(ToolPage::Diff);
            state.left = text_editor::Content::new();
            state.right = text_editor::Content::new();
            return compute::recompute(app);
        }
        ToolsMsg::DiffCopy => {
            let text = match &app.tools.for_page(ToolPage::Diff).result {
                result @ ToolResult::Diff(Ok(_)) => result.display_text(),
                _ => String::new(),
            };
            if text.is_empty() {
                app.status = "There is nothing to copy yet.".into();
                return Task::none();
            }
            app.status = "Diff copied.".into();
            return crate::app::clips::copied(app, text);
        }
        ToolsMsg::DiffIgnoreWhitespace(value) => {
            app.tools
                .for_page_mut(ToolPage::Diff)
                .diff_ignore_whitespace = value;
            return compute::recompute(app);
        }
        ToolsMsg::DiffIgnoreCase(value) => {
            app.tools.for_page_mut(ToolPage::Diff).diff_ignore_case = value;
            return compute::recompute(app);
        }
        ToolsMsg::ConverterTimestamp(value) => {
            app.tools
                .for_page_mut(ToolPage::Converter)
                .converter_timestamp = value;
            return compute::recompute(app);
        }
        ToolsMsg::ConverterCron(value) => {
            app.tools.for_page_mut(ToolPage::Converter).converter_cron = value;
            return compute::recompute(app);
        }
        ToolsMsg::ConverterEncoding(action) => {
            app.tools
                .for_page_mut(ToolPage::Converter)
                .converter_encoding
                .perform(action);
            return compute::recompute(app);
        }
        ToolsMsg::ConverterMode(mode) => {
            app.tools.for_page_mut(ToolPage::Converter).converter_mode = mode;
            return compute::recompute(app);
        }
        ToolsMsg::ConverterDirection(decode) => {
            app.tools.for_page_mut(ToolPage::Converter).converter_decode = decode;
            return compute::recompute(app);
        }
        ToolsMsg::ConverterNow => {
            app.tools
                .for_page_mut(ToolPage::Converter)
                .converter_timestamp = "now".into();
            return compute::recompute(app);
        }
        ToolsMsg::ConverterUseResult => {
            let text = match &app.tools.for_page(ToolPage::Converter).result {
                ToolResult::Converter(ConverterResult {
                    encoding: Some(Ok(value)),
                    ..
                }) => value.clone(),
                _ => return Task::none(),
            };
            app.tools
                .for_page_mut(ToolPage::Converter)
                .converter_encoding = text_editor::Content::with_text(&text);
            return compute::recompute(app);
        }
        ToolsMsg::ConverterCopyResult => {
            let text = match &app.tools.for_page(ToolPage::Converter).result {
                ToolResult::Converter(ConverterResult {
                    encoding: Some(Ok(value)),
                    ..
                }) => value.clone(),
                _ => return Task::none(),
            };
            app.status = "Result copied.".into();
            return crate::app::clips::copied(app, text);
        }
        ToolsMsg::CopyValue(name, value) => {
            app.status = format!("{name} copied.");
            return crate::app::clips::copied(app, value);
        }
        ToolsMsg::ConverterOutput(action) if !action.is_edit() => {
            app.tools.converter_output.perform(action);
        }
        ToolsMsg::RegexReplacement(value) => {
            app.tools.regex_replacement = value;
            return compute::recompute(app);
        }
        ToolsMsg::Left(action) => return edit(app, 0, action),
        ToolsMsg::Right(action) => return edit(app, 1, action),
        ToolsMsg::Computed(page, generation, result, ranges, diff_rows) => {
            if app.tools.accept_result(page, generation, *result) {
                accepted(app, page, ranges, diff_rows);
            }
        }
        _ => {}
    }
    Task::none()
}

/// Keeps what a finished computation says beside its result.
fn accepted(
    app: &mut App,
    page: ToolPage,
    ranges: Vec<(usize, usize)>,
    diff_rows: Vec<dawsha_editor::SideRow>,
) {
    match page {
        ToolPage::Json => {
            let state = app.tools.for_page_mut(ToolPage::Json);
            state.json_errors = match &state.result {
                ToolResult::Json(Err(JsonToolError::Original(message))) => {
                    [Some(message.clone()), None]
                }
                ToolResult::Json(Err(JsonToolError::Modified(message))) => {
                    [None, Some(message.clone())]
                }
                ToolResult::Json(Err(JsonToolError::Both(original, modified))) => {
                    [Some(original.clone()), Some(modified.clone())]
                }
                _ => [None, None],
            };
        }
        ToolPage::Regex => app.tools.regex_ranges = ranges,
        ToolPage::Diff => app.tools.diff_rows = diff_rows,
        _ => {}
    }
}

/// Applies an edit to one of the current page's two boxes. Moving or selecting computes nothing.
fn edit(app: &mut App, side: usize, action: text_editor::Action) -> Task<Msg> {
    let page = app.tools.page;
    let changed = action.is_edit();
    let pasted = matches!(
        action,
        text_editor::Action::Edit(text_editor::Edit::Paste(_))
    );
    let state = app.tools.for_page_mut(page);
    if side == 0 {
        state.left.perform(action);
    } else {
        state.right.perform(action);
    }
    if !changed {
        return Task::none();
    }
    match page {
        ToolPage::Encrypt => saved::supersede(app),
        ToolPage::Json => {
            if let Some(error) = app.tools.for_page_mut(page).json_errors.get_mut(side) {
                *error = None;
            }
            app.tools.json_status = None;
            if pasted {
                return json::json_rewrite(app, false, Some(side));
            }
        }
        ToolPage::Jwt => {
            app.tools.jwt_source_error = None;
            app.tools.jwt_verdict = None;
            app.tools.jwt_verify_generation = app.tools.jwt_verify_generation.wrapping_add(1);
        }
        _ => {}
    }
    compute::recompute(app)
}
