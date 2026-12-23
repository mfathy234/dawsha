//! Picks request body files inside the active HTTP workspace.

use super::*;

/// Resolves a user-selected file and refuses targets outside the canonical workspace folder.
pub fn confine_file(root: &std::path::Path, candidate: &std::path::Path) -> Result<String, String> {
    let canonical_root = root
        .canonicalize()
        .map_err(|_| "The HTTP workspace folder could not be resolved.".to_owned())?;
    let canonical_file = candidate
        .canonicalize()
        .map_err(|_| "The selected file could not be resolved.".to_owned())?;
    if !canonical_file.starts_with(&canonical_root) {
        return Err("The selected file must be inside the HTTP workspace folder.".into());
    }
    let plain_path = canonical_file.to_string_lossy();
    Ok(plain_path
        .strip_prefix("\\\\?\\")
        .unwrap_or(plain_path.as_ref())
        .to_owned())
}

pub(super) fn pick_body_file(app: &crate::app::App) -> Task<crate::app::Msg> {
    let root = dawsha_http::workspace_root(app.http.owner.as_deref());
    let tab_id = app.http.request_tab_id.clone().unwrap_or_default();
    crate::work::perform(
        async move {
            let Some(file) = rfd::AsyncFileDialog::new()
                .set_title("Choose request body file")
                .set_directory(&root)
                .pick_file()
                .await
            else {
                return (tab_id, Ok(None));
            };
            let path = file.path().to_path_buf();
            let result = std::thread::spawn(move || confine_file(&root, &path))
                .join()
                .unwrap_or_else(|_| {
                    Err("The request body file worker stopped unexpectedly.".into())
                });
            (tab_id, result.map(Some))
        },
        |(tab_id, result)| crate::app::Msg::Http(HttpMsg::BodyFilePicked(tab_id, result)),
    )
}

pub(super) fn pick_form_file(app: &crate::app::App, index: usize) -> Task<crate::app::Msg> {
    let root = dawsha_http::workspace_root(app.http.owner.as_deref());
    let tab_id = app.http.request_tab_id.clone().unwrap_or_default();
    crate::work::perform(
        async move {
            let Some(file) = rfd::AsyncFileDialog::new()
                .set_title("Choose form-data file")
                .set_directory(&root)
                .pick_file()
                .await
            else {
                return (tab_id, index, Ok(None));
            };
            let path = file.path().to_path_buf();
            let result = std::thread::spawn(move || confine_file(&root, &path))
                .join()
                .unwrap_or_else(|_| {
                    Err("The form-data file worker stopped unexpectedly.".to_owned())
                });
            (tab_id, index, result.map(Some))
        },
        |(tab_id, index, result)| {
            crate::app::Msg::Http(HttpMsg::FormFilePicked(tab_id, index, result))
        },
    )
}
