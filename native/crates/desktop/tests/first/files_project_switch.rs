//! Switching projects keeps unsaved text, and a late answer leaves the shown project alone.
use dawsha_desktop::app::files::editor::EditorDocument;
use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::files_ui::{FilesMsg, FilesSplitter, FilesState};
use dawsha_desktop::settings::Settings;
use iced_runtime::futures::futures::StreamExt;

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

/// Runs a task and what follows from it, as the window would.
fn settle(app: &mut App, first: iced::Task<Msg>) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let mut waiting = vec![first];
    for _ in 0..200 {
        let Some(task) = waiting.pop() else { return };
        let Some(stream) = iced_runtime::task::into_stream(task) else {
            continue;
        };
        for action in runtime.block_on(stream.collect::<Vec<_>>()) {
            if let iced_runtime::Action::Output(message @ Msg::Files(_)) = action {
                waiting.push(update(app, message));
            }
        }
        if app.files.listing.is_some() {
            return;
        }
    }
}

#[test]
fn switching_to_another_worktree_lists_its_files() {
    let root = std::env::temp_dir().join(format!("dawsha-worktree-{}", std::process::id()));
    let (main, tree) = (root.join("shop"), root.join("shop-loyalty"));
    for folder in [&main, &tree] {
        std::fs::create_dir_all(folder).expect("a folder");
    }
    std::fs::write(tree.join("loyalty.txt"), "card").expect("a file");
    let mut app = App::new(None, String::new(), Settings::default());
    app.files.set_folder(Some(main.display().to_string()));

    let chosen = Ok(tree.display().to_string());
    let task = update(&mut app, Msg::Files(FilesMsg::WorkspaceSelected(chosen)));
    settle(&mut app, task);

    let listing = format!("{:?}", app.files.listing.as_ref().expect("the files"));
    assert!(listing.contains("loyalty.txt"), "{listing}");
    let _ = std::fs::remove_dir_all(&root);
}
