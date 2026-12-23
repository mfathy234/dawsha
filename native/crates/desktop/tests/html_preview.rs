//! What a previewed HTML file may read from disk.

use dawsha_desktop::app::html_view::asset;

#[test]
fn a_page_reads_only_pictures_and_styles_below_its_own_folder() {
    let base = std::env::temp_dir().join(format!("dawsha-html-{}", std::process::id()));
    let root = base.join("project");
    std::fs::create_dir_all(root.join("site/img")).expect("folders");
    for file in [
        "site/page.html",
        "site/img/a.png",
        "site/notes.txt",
        "secret.png",
    ] {
        std::fs::write(root.join(file), "x").expect("file");
    }
    std::fs::write(base.join("outside.png"), "x").expect("outside file");
    let root = root.to_string_lossy().into_owned();
    let read = |asked: &str| asset(&root, "site/page.html", asked).map(|(kind, _)| kind);
    assert_eq!(read("img/a.png"), Some("image/png"));
    for asked in [
        "notes.txt",
        "../secret.png",
        "../../outside.png",
        "c:/windows/win.ini",
        "\\\\server\\share\\a.png",
    ] {
        assert_eq!(read(asked), None, "{asked}");
    }
    let _ = std::fs::remove_dir_all(base);
}
