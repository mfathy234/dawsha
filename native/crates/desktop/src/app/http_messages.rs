//! Declares messages accepted by the HTTP workspace.

use super::*;

/// Actions available on the HTTP screen.
#[derive(Debug, Clone)]
pub enum HttpMsg {
    /// Changes the visible HTTP workspace section.
    Navigate(HttpPage),
    /// Updates the request tree filter.
    Search(String),
    /// Updates the history filter.
    HistorySearch(String),
    /// Selects a visible history entry.
    SelectHistory(String),
    /// The console, past calls and long bodies.
    Results(crate::app::http::results::ResultMsg),
    /// Copies the collection with this id.
    DuplicateCollectionId(String),
    /// Opens delete confirmation for the collection with this id.
    AskDeleteCollectionId(String),
    /// Opens or closes a request row action menu.
    ToggleRequestMenu(Option<String>),
    /// Duplicates a request from its collection row menu.
    DuplicateRequest(String),
    /// Opens delete confirmation for a request row.
    AskDeleteRequestId(String),
    /// Picks a file of this import format.
    ImportFile(&'static str),
    /// What the picked file holds.
    ImportedFile(Result<Option<Value>, String>),
    /// Writes a collection as a Postman file.
    ExportCollection(String),
    /// Writes the response body to a file.
    SaveBody,
    /// A file the person asked for was written.
    FileSaved(Result<Option<String>, String>),
    /// Opens the "Paste a cURL command" dialog, types in it, or closes it.
    CurlPrompt(Option<String>),
    /// Imports the typed cURL command.
    SubmitCurl,
    /// History persistence completed on the worker thread.
    HistorySaved(Result<(), String>),
    /// Layout persistence completed on the worker thread.
    LayoutSaved(Result<(), String>),
    /// The late answer of work started in this project, dropped when another one is shown.
    ForProject(Option<String>, Box<HttpMsg>),
    /// The cookie update of this project completed on the worker thread.
    CookiesUpdated(Option<String>, Result<Vec<Value>, String>),
    /// Open request tabs persisted to the machine file.
    TabsSaved(Result<(), String>),
    /// Changes the active HTTP workspace folder.
    SwitchWorkspace(Option<String>),
    /// Whether the files changed under the window.
    DiskChanged(bool),
    /// The files as read again, with what they held.
    Reloaded(Result<(Value, crate::files_load::DiskStamp), String>),
    /// Asks before one version replaces the other.
    DiskAsk(Option<DiskAsk>),
    /// Keeps the typed version of the conflicting requests.
    DiskKeep,
    /// Answers the open question with yes.
    DiskConfirm,
    /// Answers the trust question; `false` sends without the scripts.
    TrustScripts(bool),
    /// The trust answer was written.
    TrustSaved(Result<(), String>),
    /// Loads a saved request into the request tabs.
    Load,
    /// Workspace, cookies and history finished loading.
    Loaded(Result<HttpWorkspaceLoad, String>),
    /// Selects a collection in the side tree.
    SelectCollection(String),
    /// Starts a new request in the selected collection.
    SelectCollectionAndAddRequest(String),
    /// Expands or collapses a collection in the side tree.
    ToggleCollection(String),
    /// Selects a request in the side tree.
    SelectRequest(String),
    /// Selects a request in a specific collection tree.
    SelectRequestInCollection(String, String),
    /// Activates a request tab.
    ActivateRequest(String),
    /// Closes a request tab.
    CloseRequest(String),
    /// Confirms discarding the pending request edits.
    ConfirmDiscard,
    /// Cancels discarding the pending request edits.
    CancelDiscard,
    /// Updates the request URL.
    SetRequestUrl(String),
    /// Updates the request name.
    SetRequestName(String),
    /// Updates the request method or kind.
    SetRequestMethod(String),
    /// Chooses a request and response arrangement.
    SetLayout(HttpLayout),
    /// Updates a dragged request and response split.
    PaneResized(HttpLayout, iced::widget::pane_grid::Split, f32),
    /// Shows or hides the HTTP console.
    ToggleConsole,
    /// Shows or hides the generated request code drawer.
    ToggleCode,
    /// Changes the generated request code language.
    SetCodeLanguage(String),
    /// Selects a request editor section.
    SetRequestSection(RequestSection),
    /// Applies an edit to the request section JSON.
    SectionEdit(text_editor::Action),
    /// Replaces structured request section values from a form control.
    SetSectionData(String),
    /// Shows the text of one authorization secret, or hides it again.
    RevealSecret(String),
    /// Toggles query parameters between table and bulk formats.
    ToggleParamsBulkEdit,
    /// Updates which key/value row is under the pointer.
    HoverKeyValue(Option<String>),
    /// Opens one of the drop-down menus, or closes the open one.
    ToggleMenu(Option<HttpMenu>),
    /// Enter in the address: moves a typed query string into the params table.
    SubmitUrl,
    /// Copies the response body as received.
    CopyBody,
    /// Copies the generated request code.
    CopyCode(String),
    /// Copies the code drawer's text and says whether secrets went with it.
    CopySnippet(String),
    /// Formats a valid JSON request body.
    FormatJsonBody,
    /// Keeps the shown response as the baseline of its tab.
    PinBaseline,
    /// Stops comparing with the pinned response.
    UnpinBaseline,
    /// Keeps the shown response as an example of the request.
    SaveExample,
    /// Types in the response search field.
    ResponseSearch(String),
    /// Folds or opens the block starting at this line.
    ToggleFold(usize),
    /// Which test results are listed.
    FilterTests(crate::app::http::response_tools::TestFilter),
    /// The "All projects" tree.
    Projects(crate::app::http::projects::ProjectsMsg),
    /// Opens or closes the card of a variable in the address.
    VariableCard(Option<String>),
    /// Turns the card's value into its input.
    EditVariable,
    /// Types in that input.
    VariableText(String),
    /// Writes the typed value where the variable lives, or adds it.
    SaveVariable,
    /// The variable matrix.
    Matrix(crate::app::http::matrix::MatrixMsg),
    /// The tree, the save dialog, pasting, finding and going back.
    Tree(crate::app::http::tree_ops::TreeMsg),
    /// Draws unchanged lines in the Diff tab too.
    DiffAll(bool),
    /// Selects a response detail section.
    SetResponseSection(ResponseSection),
    /// Switches between pretty and raw response body text.
    ToggleResponseRaw,
    /// Applies a JSON editor action to the request.
    Edit(text_editor::Action),
    /// Applies an editor action to the request script.
    ScriptEdit(text_editor::Action),
    /// Adds a ready-made line to the end of the open script.
    AppendScript(String),
    /// Selects the pre-request or post-response script.
    ScriptPhase(bool),
    /// Saves the edited request.
    Save,
    /// Request save completed.
    Saved(Result<(), String>),
    /// Adds a collection.
    AddCollection,
    /// Adds a request.
    AddRequest,
    /// Duplicates the selected collection.
    DuplicateCollection,
    /// Moves the selected request to the chosen folder.
    MoveRequest,
    /// Chooses a destination folder for the move dialog.
    MoveParent(String),
    /// Opens delete confirmation for the selected request.
    AskDeleteRequest,
    /// Closes the request delete confirmation.
    CancelDelete,
    /// Deletes the selected request after confirmation.
    ConfirmDelete,
    /// Changes the active environment.
    SetEnvironment(Option<String>),
    /// Sends the edited HTTP request.
    Send,
    /// HTTP request completed.
    Sent(Result<Value, String>),
    /// A send finished, with what it changed.
    Exchanged(Box<SendDone>),
    /// An OAuth token request finished, with what it changed.
    OAuthDone(Box<Effects>, Result<Option<u64>, String>),
    /// Shows or hides the real secrets in the code drawer.
    ToggleIncludeSecrets,
    /// Sets one of the History filters: status, method or who.
    HistoryFilter(&'static str, String),
    /// Opens a tab of the open past call.
    HistoryTab(usize),
    /// Asks before removing every past call.
    AskClearHistory,
    /// Keeps the history.
    CancelClearHistory,
    /// Removes every past call.
    ConfirmClearHistory,
    /// An action on a folder or collection name.
    Folder(crate::app::http::folders::FolderMsg),
    /// An action of the Environments page.
    Env(crate::app::http::env_page::EnvMsg),
    /// An action of the quick request line in the Side panel.
    Quick(crate::app::http::quick::QuickMsg),
    /// Asks before removing one cookie.
    CancelDeleteCookie,
    /// Removes the cookie that was asked about.
    ConfirmDeleteCookie,
    /// Turns a cut table cell into its input.
    EditCell(String),
    /// Text typed into a table cell, with the section it makes.
    TypeCell(String, String),
    /// Cancels the active HTTP request.
    CancelSend,
    /// Starts a collection run.
    RunCollection,
    /// How far the run with this id is.
    RunProgress(String, dawsha_http::RunProgress),
    /// The history entry of one finished step.
    RunStepDone(String, Value),
    /// The run with this id has ended.
    RunFinished(String, Result<Vec<dawsha_http::RunStep>, String>),
    /// Reads the past runs of this workspace.
    ListRuns,
    /// The past runs of the workspace of this folder.
    RunsListed(Option<String>, Result<Vec<Value>, String>),
    /// Shows one past run.
    OpenRun(String),
    /// Leaves the past run.
    CloseRun,
    /// Writes the shown results to a file.
    ExportRun,
    /// Cancels the active collection run.
    CancelRun,
    /// Chooses the collection and folder the runner is on.
    RunnerScope(String, Option<String>),
    /// Changes whether run responses are kept in History.
    RunnerSaveResponses(bool),
    /// Changes whether variables a run changes are written.
    RunnerKeepVariables(bool),
    /// One step of a run changed variables that are to be kept.
    RunEffects(Box<Effects>),
    /// A run was written to its project's machine file: its history and cookies.
    RunKept(Option<String>, Vec<Value>, Vec<Value>),
    /// Updates collection runner iterations.
    RunnerIterations(String),
    /// Updates delay between runner requests.
    RunnerDelay(String),
    /// Changes whether a runner stops after a failure.
    RunnerStopOnFailure(bool),
    /// Includes or excludes a request in the runner.
    RunnerToggleRequest(String),
    /// Moves a request in the runner order.
    RunnerMoveRequest(String, bool),
    /// Opens the runner data file picker.
    PickRunnerData,
    /// Runner data file selection completed.
    RunnerDataPicked(Result<Option<String>, String>),
    /// The mock servers page.
    Mock(crate::app::http::mocks::MockMsg),
    /// Opens cookie clearing confirmation.
    AskClearCookies,
    /// Closes cookie clearing confirmation.
    CancelClearCookies,
    /// Clears saved cookies after confirmation.
    ConfirmClearCookies,
    /// Deletes one saved cookie by its identifying fields.
    DeleteCookie(String, String, String),
    /// Opens collection deletion confirmation.
    AskDeleteCollection,
    /// Closes collection deletion confirmation.
    CancelDeleteCollection,
    /// Deletes a collection after confirmation.
    ConfirmDeleteCollection,
    /// Opens environment deletion confirmation.
    AskDeleteEnvironment(String),
    /// Closes environment deletion confirmation.
    CancelDeleteEnvironment,
    /// Deletes an environment after confirmation.
    ConfirmDeleteEnvironment,
    /// Opens the WebSocket connection.
    ConnectWebSocket,
    /// WebSocket connection attempt completed.
    WebSocketConnected(String, Result<Arc<dawsha_http::WebSocketSession>, String>),
    /// Appends one WebSocket event to the visible log.
    WebSocketEvent(Value),
    /// Closes the WebSocket connection.
    DisconnectWebSocket,
    /// Updates the WebSocket message composer.
    WebSocketMessage(String),
    /// Sends the composed WebSocket message.
    SendWebSocketMessage,
    /// Replaces the text in the multiline request body editor.
    SetBodyText(String),
    /// Replaces the text in the multiline GraphQL query editor.
    SetGraphqlQuery(String),
    /// Replaces the text in the multiline GraphQL variables editor.
    SetGraphqlVariables(String),
    /// Opens the workspace-confined request body file picker.
    PickBodyFile,
    /// Request body file selection completed for the named tab.
    BodyFilePicked(String, Result<Option<String>, String>),
    /// Edits the multiline raw body.
    BodyTextEdit(text_editor::Action),
    /// Edits the multiline GraphQL query.
    GraphqlQueryEdit(text_editor::Action),
    /// Edits the multiline GraphQL variables.
    GraphqlVariablesEdit(text_editor::Action),
    /// Fetches and securely stores an OAuth access token for the active request.
    FetchOAuthToken,
    /// OAuth access token request completed.
    OAuthTokenFetched(Result<Option<u64>, String>),
    /// Opens the workspace-confined picker for a form-data file row.
    PickFormFile(usize),
    /// Form-data file selection completed for the named tab and row.
    FormFilePicked(String, usize, Result<Option<String>, String>),
}
