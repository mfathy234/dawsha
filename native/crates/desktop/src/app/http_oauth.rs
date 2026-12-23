//! Fetches an OAuth token for the open request and keeps it in the active environment.

use super::*;

pub(super) fn fetch_token(app: &crate::app::App) -> Task<crate::app::Msg> {
    let request = crate::app::http_editor::edited_request(&app.http);
    let (Ok(request), Some(workspace)) = (request, app.http.workspace.clone()) else {
        return Task::done(crate::app::Msg::Http(HttpMsg::OAuthTokenFetched(Err(
            "Open a request before requesting an access token.".to_owned(),
        ))));
    };
    let collection_id = app.http.collection_id.clone();
    let environment_id = crate::app::http_run::active_environment(&workspace);
    let owner = app.http.owner.clone();
    crate::work::perform(
        async move {
            std::thread::spawn(move || {
                let mut after = workspace.clone();
                let result = dawsha_http::fetch_workspace_token(
                    &request,
                    &mut after,
                    collection_id.as_deref(),
                    environment_id.as_deref(),
                );
                let effects = Effects {
                    owner,
                    before: workspace,
                    after,
                    collection_id,
                    environment_id,
                };
                (Box::new(effects), result)
            })
            .join()
            .ok()
        },
        |done| {
            crate::app::Msg::Http(done.map_or_else(
                || {
                    HttpMsg::OAuthTokenFetched(Err(
                        "The OAuth token worker stopped unexpectedly.".to_owned()
                    ))
                },
                |(effects, result)| HttpMsg::OAuthDone(effects, result),
            ))
        },
    )
}
