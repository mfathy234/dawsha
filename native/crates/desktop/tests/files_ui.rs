use dawsha_desktop::app::files::editor::EditorDocument;
use dawsha_desktop::app::Layout;
use dawsha_desktop::files_load::ViewFile;
use dawsha_desktop::files_ui::{search_summary, FilesMode, FilesState, TabBody};
use dawsha_files::{ExplorerListing, SearchEngine, SearchFile, SearchMatch, SearchResult};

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

fn hit(path: &str, lines: &[usize]) -> SearchFile {
    SearchFile {
        path: path.into(),
        matches: lines
            .iter()
            .map(|line| SearchMatch {
                line: *line,
                text: format!("line {line}"),
            })
            .collect(),
    }
}

fn result(files: Vec<SearchFile>, total: usize, truncated: bool) -> SearchResult {
    SearchResult {
        files,
        total,
        truncated,
        engine: SearchEngine::Git,
    }
}

#[test]
fn the_files_layout_has_its_name() {
    assert_eq!(Layout::from_name("files"), Some(Layout::Files));
    assert_eq!(Layout::from_name("  FILES "), Some(Layout::Files));
}

#[test]
fn a_new_state_shows_nothing() {
    let state = FilesState::default();
    assert_eq!(state.folder, None);
    assert_eq!(state.mode, FilesMode::Explorer);
    assert!(state.tabs.is_empty());
    assert!(state.tree_rows().is_empty());
}

#[test]
fn expanding_and_collapsing_a_folder_toggles_its_rows() {
    let mut state = FilesState {
        listing: Some(listing()),
        ..FilesState::default()
    };
    assert!(state
        .tree_rows()
        .iter()
        .all(|row| row.path != "src/main.rs"));
    state.toggle_folder("src");
    assert!(state
        .tree_rows()
        .iter()
        .any(|row| row.path == "src/main.rs"));
    state.toggle_folder("src");
    assert!(state
        .tree_rows()
        .iter()
        .all(|row| row.path != "src/main.rs"));
}

#[test]
fn selecting_a_row_remembers_it() {
    let mut state = FilesState::default();
    state.select("README.md");
    assert_eq!(state.selected.as_deref(), Some("README.md"));
    state.select("src");
    assert_eq!(state.selected.as_deref(), Some("src"));
}

#[test]
fn ignored_files_appear_only_after_the_toggle() {
    let mut state = FilesState {
        listing: Some(listing()),
        ..FilesState::default()
    };
    state.toggle_folder("target");
    assert!(state
        .tree_rows()
        .iter()
        .all(|row| row.path != "target/debug.log"));
    assert!(state.toggle_ignored());
    assert!(state
        .tree_rows()
        .iter()
        .any(|row| row.path == "target/debug.log"));
    assert!(!state.toggle_ignored());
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
fn a_loaded_file_replaces_the_loading_body_of_its_tab() {
    let mut state = FilesState::default();
    state.open_tab("README.md", None);
    assert_eq!(state.tabs[0].body, TabBody::Loading);
    let file = ViewFile {
        path: "README.md".into(),
        lines: vec!["hello".into()],
        spans: Vec::new(),
        note: None,
    };
    state.set_tab_body("README.md", TabBody::Ready(file.clone()));
    assert_eq!(state.tabs[0].body, TabBody::Ready(file));
}

#[test]
fn closing_a_tab_moves_the_active_tab_to_a_neighbour() {
    let mut state = FilesState::default();
    state.open_tab("a.txt", None);
    state.open_tab("b.txt", None);
    state.open_tab("c.txt", None);
    state.close_tab(2);
    assert_eq!(state.active_path(), Some("b.txt"));
    state.close_tab(0);
    assert_eq!(state.active_path(), Some("b.txt"));
    state.close_tab(0);
    assert_eq!(state.active, None);
    assert!(state.tabs.is_empty());
}

#[test]
fn closing_a_tab_before_the_active_one_keeps_the_same_file_active() {
    let mut state = FilesState::default();
    state.open_tab("a.txt", None);
    state.open_tab("b.txt", None);
    state.open_tab("c.txt", None);
    state.close_tab(0);
    assert_eq!(state.active_path(), Some("c.txt"));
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
fn an_idle_folder_is_dropped_but_the_ignored_files_choice_is_shared() {
    let mut state = FilesState::default();
    state.set_folder(Some("C:/work/one".into()));
    state.toggle_ignored();
    state.listing = Some(listing());
    state.set_folder(Some("C:/work/two".into()));

    assert!(state.folder_states.is_empty());
    assert!(state.show_ignored);
    state.set_folder(Some("C:/work/one".into()));
    assert!(state.show_ignored);
}

#[test]
fn equivalent_windows_folder_spellings_keep_open_tabs_and_pending_open() {
    let mut state = FilesState::default();
    assert!(state.set_folder(Some(r"C:\work\demo".into())));
    state.open_tab("src/cart.ts", None);
    state.pending_open = Some(("src/other.ts".into(), None, None));

    assert!(!state.set_folder(Some("c:/work/demo/".into())));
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
fn the_search_summary_counts_results_and_files() {
    let found = result(vec![hit("a.rs", &[1, 4]), hit("b.rs", &[9])], 3, false);
    assert_eq!(search_summary(&found), "3 results in 2 files");
    let one = result(vec![hit("a.rs", &[2])], 1, false);
    assert_eq!(search_summary(&one), "1 result in 1 file");
}

#[test]
fn the_search_summary_says_when_results_were_cut() {
    let cut = result(vec![hit("a.rs", &[1, 2])], 2, true);
    assert_eq!(
        search_summary(&cut),
        "Showing the first 2 of 2 results in 1 file. Narrow the search to see the rest."
    );
}

#[test]
fn an_empty_search_says_there_are_no_results() {
    assert_eq!(search_summary(&result(Vec::new(), 0, false)), "No results.");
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

#[test]
fn a_search_form_sends_its_switches_and_a_trimmed_filter() {
    let form = dawsha_desktop::files_ui::SearchForm {
        query: "fn main".into(),
        match_case: true,
        whole_word: false,
        regex: true,
        include: "  *.rs  ".into(),
    };
    let request = form.request();
    assert_eq!(request.query, "fn main");
    assert!(request.match_case && request.regex && !request.whole_word);
    assert_eq!(request.include, "*.rs");
}
