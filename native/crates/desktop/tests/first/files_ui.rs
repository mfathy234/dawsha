use dawsha_desktop::app::files::editor::EditorDocument;
use dawsha_desktop::files_ui::FilesState;
use dawsha_files::ExplorerListing;

fn listing() -> ExplorerListing {
    ExplorerListing {
        files: vec!["src/main.rs".into(), "README.md".into()],
        truncated: false,
        repo: true,
        prefix: String::new(),
        ignored: vec!["target/debug.log".into()],
        ignored_more: 0,
    }
}

#[test]
fn opening_a_file_adds_one_tab_and_reopening_activates_it() {
    let mut state = FilesState::default();
    let (first, new) = state.open_tab("README.md", None);
    assert!(new);
    let (second, _) = state.open_tab("src/main.rs", Some(7));
    assert_eq!(state.active, Some(second));
    let (again, new_again) = state.open_tab("README.md", Some(3));
    assert_eq!(again, first);
    assert!(!new_again);
    assert_eq!(state.tabs.len(), 2);
    assert_eq!(state.active, Some(first));
    assert_eq!(state.tabs[first].line, Some(3));
}

#[test]
fn switching_folders_restores_unsaved_text_and_undo_history() {
    let mut state = FilesState::default();
    assert!(state.set_folder(Some("C:/work/one".into())));
    state.listing = Some(listing());
    state.toggle_folder("src");
    state.open_tab("README.md", None);
    let mut document = EditorDocument::from_bytes(b"hello", "README.md").expect("text loads");
    document
        .editor
        .set_selections(dawsha_editor::Selections::at(5));
    document.editor.insert_text("!").expect("text edits");
    state.editors.insert("README.md".into(), document);
    state.select("README.md");
    assert!(!state.set_folder(Some("C:/work/one".into())));
    assert!(state.set_folder(Some("C:/work/two".into())));
    state.open_tab("README.md", None);
    let mut second = EditorDocument::from_bytes(b"there", "README.md").expect("text loads");
    second
        .editor
        .set_selections(dawsha_editor::Selections::at(5));
    second.editor.insert_text("!").expect("second edit enters");
    state.editors.insert("README.md".into(), second);
    assert_eq!(
        state.dirty_paths(),
        vec!["C:/work/one — README.md", "C:/work/two — README.md"]
    );
    assert!(state.listing.is_none());
    assert_eq!(state.active_path(), Some("README.md"));
    assert_eq!(state.editors["README.md"].editor.text(), "there!");
    assert!(state.open_folders.is_empty());
    assert_eq!(state.selected.as_deref(), Some("README.md"));
    assert!(state.set_folder(Some("C:/work/one".into())));
    assert_eq!(state.active_path(), Some("README.md"));
    let document = state
        .editors
        .get_mut("README.md")
        .expect("document restores");
    assert_eq!(document.editor.text(), "hello!");
    assert!(document.editor.is_dirty());
    document.editor.undo().expect("undo restores prior text");
    assert_eq!(document.editor.text(), "hello");
}

#[test]
fn equivalent_folder_spellings_keep_open_tabs_and_pending_open() {
    let (folder, again) = if cfg!(windows) {
        (r"C:\work\demo", "c:/work/demo/")
    } else {
        ("/work/demo", "/work/demo/")
    };
    let mut state = FilesState::default();
    assert!(state.set_folder(Some(folder.into())));
    state.open_tab("src/cart.ts", None);
    state.pending_open = Some(("src/other.ts".into(), None, None));

    assert!(!state.set_folder(Some(again.into())));
    assert_eq!(state.active_path(), Some("src/cart.ts"));
    assert_eq!(
        state
            .pending_open
            .as_ref()
            .map(|request| request.0.as_str()),
        Some("src/other.ts")
    );
}

#[test]
fn a_moved_file_keeps_its_tab_under_the_new_path() {
    let mut state = FilesState::default();
    state.open_tab("src/old.rs", Some(4));
    state.open_tab("README.md", None);
    state.follow_move("src", "lib");
    assert_eq!(state.tabs[0].path, "lib/old.rs");
    assert_eq!(state.tabs[1].path, "README.md");
    state.follow_move("lib/old.rs", "lib/new.rs");
    assert_eq!(state.tabs[0].path, "lib/new.rs");
    assert_eq!(state.tabs[0].line, Some(4));
}

#[test]
fn a_deleted_file_or_folder_loses_its_tabs() {
    let mut state = FilesState::default();
    state.open_tab("target/a.log", None);
    state.open_tab("target/deep/b.log", None);
    state.open_tab("src/main.rs", None);
    state.forget_path("target");
    assert_eq!(state.tabs.len(), 1);
    assert_eq!(state.active_path(), Some("src/main.rs"));
}
