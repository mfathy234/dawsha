//! Switching projects keeps unsaved text, and a late answer leaves the shown project alone.
use dawsha_desktop::app::files::editor::EditorDocument;
use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::files_ui::{FilesBottomPanel, FilesMsg, FilesSplitter, FilesState};
use dawsha_desktop::settings::Settings;

fn edited(state: &mut FilesState, text: &str) {
    state.open_tab("note.txt", None);
    let mut document = EditorDocument::from_bytes(b"start", "note.txt").expect("fixture loads");
    document.editor.insert_text(text).expect("fixture edits");
    state.editors.insert("note.txt".to_string(), document);
}

#[cfg(windows)]
#[test]
fn unsaved_edits_survive_a_switch_written_differently_the_second_time() {
    let mut state = FilesState::default();
    state.set_folder(Some(r"C:\Work\Alpha".into()));
    edited(&mut state, "kept ");
    state.set_folder(Some(r"C:\Work\Beta".into()));
    assert!(state.editors.is_empty());

    state.set_folder(Some(r"c:/work/alpha/".into()));

    let document = &state.editors["note.txt"];
    assert_eq!(document.editor.text(), "kept start");
    assert!(document.is_dirty());
    assert_eq!(state.folder.as_deref(), Some(r"C:\Work\Alpha"));
    assert_eq!(state.folder_states.len(), 0);
}

#[test]
fn window_choices_go_along_and_a_pending_open_stays_with_its_project() {
    let mut state = FilesState {
        pending_open: Some(("first.rs".into(), None, None)),
        ..FilesState::default()
    };
    state.set_folder(Some("C:/work/one".into()));
    assert!(state.pending_open.is_some());
    state.bottom_panel = FilesBottomPanel::Problems;
    state.bottom_panel_open = true;
    state.bottom_panel_height = 333.0;
    state.explorer_width = 321.0;
    state.inspector_width = 299.0;
    state.inspector_hidden = true;

    state.set_folder(Some("C:/work/two".into()));

    assert!(state.pending_open.is_none());
    assert_eq!(state.bottom_panel, FilesBottomPanel::Problems);
    assert!(state.bottom_panel_open && state.inspector_hidden);
    assert_eq!(state.bottom_panel_height, 333.0);
    assert_eq!(
        (state.explorer_width, state.inspector_width),
        (321.0, 299.0)
    );

    state.set_folder(Some("C:/work/one".into()));
    assert_eq!(
        state.pending_open.as_ref().map(|p| p.0.as_str()),
        Some("first.rs")
    );
}

#[test]
fn an_answer_for_another_project_leaves_the_shown_one_as_it_was() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    app.files.set_folder(Some("C:/work/one".into()));
    edited(&mut app.files, "one ");
    app.files.set_folder(Some("C:/work/two".into()));
    app.files.column_drag_start = Some((FilesSplitter::Explorer, 10.0, 280.0, 260.0));
    app.files.path_menu_open = true;
    app.files.pending_open = Some(("later.rs".into(), None, None));
    let changed = std::sync::Arc::clone(&app.files.changed);

    let _ = update(
        &mut app,
        Msg::Files(FilesMsg::FolderDone(
            "C:/work/one".into(),
            Box::new(FilesMsg::DismissNotice),
        )),
    );

    assert_eq!(app.files.folder.as_deref(), Some("C:/work/two"));
    assert!(app.files.column_drag_start.is_some() && app.files.path_menu_open);
    assert!(app.files.pending_open.is_some());
    assert!(std::sync::Arc::ptr_eq(&changed, &app.files.changed));
    let one = app.files.folder_states.values().next().expect("one kept");
    assert_eq!(one.editors["note.txt"].editor.text(), "one start");
}
