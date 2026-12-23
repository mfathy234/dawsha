use dawsha_desktop::app::{self, App, Layout, Msg};
use dawsha_desktop::files_ui::TabBody;
use dawsha_desktop::settings::Settings;
use iced::keyboard::{self, key::Named, Key, Location, Modifiers};

fn press_tab() -> Msg {
    Msg::Key(keyboard::Event::KeyPressed {
        key: Key::Named(Named::Tab),
        modified_key: Key::Named(Named::Tab),
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: Location::Standard,
        modifiers: Modifiers::default(),
        text: None,
        repeat: false,
    })
}

#[test]
fn files_tab_uses_project_editorconfig_indent_rules_while_typing() {
    let root =
        std::env::temp_dir().join(format!("dawsha-editorconfig-window-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("temp folder should be available");
    std::fs::write(
        root.join(".editorconfig"),
        "root = true\n[*]\nindent_style = space\nindent_size = 2\n",
    )
    .expect("editorconfig should be writable");
    std::fs::write(root.join("note.txt"), "").expect("file should be writable");

    let mut app = App::new(None, String::new(), Settings::default());
    app.layout = Layout::Files;
    app.files.folder = Some(root.to_string_lossy().into_owned());
    let (index, _) = app.files.open_tab("note.txt", None);
    app.files.tabs[index].body = TabBody::Loading;
    let document = dawsha_desktop::files_load::read_editor(&root.to_string_lossy(), "note.txt")
        .expect("empty file should open");
    app.files.editors.insert("note.txt".into(), document);
    app.files.editor_focus = true;

    let _task = app::update(&mut app, press_tab());

    assert_eq!(
        app.files
            .editors
            .get("note.txt")
            .map(|document| document.editor.text()),
        Some("  ".into())
    );
}
