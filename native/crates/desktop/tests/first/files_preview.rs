//! A preview never reads outside the project, and only the released PlantUML file is ever written.

use dawsha_desktop::app::files::preview::resolve_inside;
use dawsha_desktop::plantuml::keep_jar;

#[test]
fn links_and_pictures_stay_inside_the_project() {
    let base = std::env::temp_dir().join(format!("dawsha-preview-{}", std::process::id()));
    let root = base.join("project");
    std::fs::create_dir_all(root.join("docs")).expect("folders");
    std::fs::write(root.join("docs/a b.md"), "x").expect("inside file");
    std::fs::write(base.join("secret.txt"), "x").expect("outside file");
    let root = root.to_string_lossy().into_owned();
    let found = resolve_inside(&root, "docs/readme.md", "a%20b.md#part");
    assert_eq!(found.as_deref(), Some("docs/a b.md"));
    for url in [
        "../../secret.txt",
        "%2e%2e/%2e%2e/secret.txt",
        "file:///c:/windows/win.ini",
        "c:\\windows\\win.ini",
        "\\\\server\\share\\a.png",
        "//server/share/a.png",
        "https://example.test/a.png",
    ] {
        assert_eq!(resolve_inside(&root, "docs/readme.md", url), None, "{url}");
    }
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn a_download_that_does_not_match_leaves_the_kept_file_alone() {
    let folder = std::env::temp_dir().join(format!("dawsha-jar-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("folder");
    let target = folder.join("plantuml.jar");
    std::fs::write(&target, b"kept").expect("kept file");
    assert!(keep_jar(&b"other"[..], &target).is_err());
    assert_eq!(std::fs::read(&target).expect("read"), b"kept");
    let _ = std::fs::remove_dir_all(folder);
}
